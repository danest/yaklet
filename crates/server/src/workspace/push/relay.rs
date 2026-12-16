//! Shared app delivery. A phone gives its workspace a sealed handle in place
//! of the APNs/FCM token. Only that workspace session has the matching proof.
use super::*;
use aes_gcm::{
    Aes256Gcm, Nonce,
    aead::{Aead, KeyInit, Payload},
};
use sha2::{Digest, Sha256};

const DAY: i64 = 86_400_000;
fn digest(s: &str) -> String {
    hex(&Sha256::digest(s.as_bytes()))
}
fn hash_string(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())
}
pub(super) fn handle(s: &str) -> bool {
    s.strip_prefix("relay:")
        .is_some_and(|v| (80..=6000).contains(&v.len()) && B64.decode(v).is_ok())
}
pub(super) struct Client {
    origin: String,
    proof: String,
}
impl Workspace {
    pub(super) fn push_relay(&self, session: &str) -> Option<Client> {
        let origin = self.env.var("PUSH_RELAY").ok()?.to_string();
        let url = Url::parse(&origin).ok()?;
        if url.scheme() != "https" || url.origin().ascii_serialization() != origin {
            return None;
        }
        let key = self.env.secret("VAULT_KEY").ok()?.to_string();
        if key.len() < 16 {
            return None;
        }
        let message = format!("yaklet relay v1:{}:{session}", self.state.id());
        let proof = hex(&crate::hmac_sha256(key.as_bytes(), message.as_bytes()));
        Some(Client { origin, proof })
    }
}
impl Client {
    pub(super) fn registration(&self) -> Api<Response> {
        json(&json!({"origin":self.origin,"binding":digest(&self.proof)}))
    }
    pub(super) async fn deliver(&self, endpoint: &str, mid: i64) -> u16 {
        let event = digest(&format!("{}:{mid}", self.proof));
        let body = json!({"endpoint":endpoint,"proof":self.proof,"event":event}).to_string();
        let Ok(response) =
            native::post(&format!("{}/v1/send", self.origin), Headers::new(), body).await
        else {
            return 503;
        };
        match response.status_code() {
            200..=299 => 204,
            410 => 410,
            429 => 429,
            _ => 503,
        }
    }
}

// Only the publisher's isolated Worker has the sealing key and provider credentials.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Registration {
    endpoint: String,
    binding: String,
}
#[derive(Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Delivery {
    endpoint: String,
    proof: String,
    event: String,
}

fn unavailable() -> Failure {
    Failure(503, "Relay unavailable".into())
}
fn invalid() -> Failure {
    Failure(403, "Invalid device handle".into())
}
pub(crate) async fn route(mut req: Request, env: Env) -> Api<Response> {
    if req.method() != Method::Post
        || req.url()?.query().is_some()
        || req.url()?.scheme() != "https"
    {
        return fail(404, "Unknown relay route");
    }
    let ip = req
        .headers()
        .get("CF-Connecting-IP")?
        .unwrap_or_else(|| "unknown".to_owned());
    if !env
        .rate_limiter("RELAY_LIMIT")?
        .limit(digest(&ip))
        .await?
        .success
    {
        return fail(429, "Too many relay requests");
    }
    let key = env
        .secret("RELAY_KEY")
        .map_err(|_| unavailable())?
        .to_string();
    if key.len() < 32 {
        return Err(unavailable());
    }
    let cipher = Aes256Gcm::new(&Sha256::digest(key.as_bytes()));
    let body = read_body_up_to(&mut req, 8192).await?;
    let malformed = || Failure(400, "Invalid relay request".into());
    match req.path().as_str() {
        "/v1/register" => {
            let r: Registration = serde_json::from_slice(&body).map_err(|_| malformed())?;
            if !hash_string(&r.binding) || native::for_device(&env, &r.endpoint).is_none() {
                return Err(malformed());
            }
            let mut nonce = [0u8; 12];
            getrandom::fill(&mut nonce).map_err(|_| unavailable())?;
            let msg = format!("{}:{}", now_ms() + 30 * DAY, r.endpoint);
            let sealed = cipher
                .encrypt(
                    &Nonce::from(nonce),
                    Payload {
                        msg: msg.as_bytes(),
                        aad: r.binding.as_bytes(),
                    },
                )
                .map_err(|_| unavailable())?;
            let handle = B64.encode([nonce.as_slice(), &sealed].concat());
            json(&json!({"endpoint":format!("relay:{handle}")}))
        }
        "/v1/send" => {
            let d: Delivery = serde_json::from_slice(&body).map_err(|_| malformed())?;
            if !hash_string(&d.proof) || !hash_string(&d.event) || !handle(&d.endpoint) {
                return Err(malformed());
            }
            let bytes = B64.decode(&d.endpoint[6..]).map_err(|_| invalid())?;
            let (nonce, data) = bytes.split_at(12);
            let msg = cipher
                .decrypt(
                    nonce.try_into().map_err(|_| invalid())?,
                    Payload {
                        msg: data,
                        aad: digest(&d.proof).as_bytes(),
                    },
                )
                .map_err(|_| invalid())?;
            let msg = std::str::from_utf8(&msg).map_err(|_| invalid())?;
            let (expiry, endpoint) = msg.split_once(':').ok_or_else(invalid)?;
            if expiry.parse::<i64>().unwrap_or(0) <= now_ms() {
                return fail(410, "Expired handle");
            }
            let mut init = RequestInit::new();
            init.with_method(Method::Post).with_body(Some(
                json!({"endpoint":endpoint,"event":d.event})
                    .to_string()
                    .into(),
            ));
            let stub = env
                .durable_object("PUSH_DEVICE")?
                .get_by_name(&digest(endpoint))?;
            Ok(stub
                .fetch_with_request(Request::new_with_init("https://device/send", &init)?)
                .await?)
        }
        _ => fail(404, "Unknown relay route"),
    }
}

#[derive(Deserialize)]
struct Notice {
    endpoint: String,
    event: String,
}

/// Per physical token, across all tenants. Keep only short-lived event hashes.
#[durable_object]
pub struct PushDevice {
    state: State,
    env: Env,
}
impl DurableObject for PushDevice {
    fn new(state: State, env: Env) -> Self {
        Self { state, env }
    }
    async fn fetch(&self, mut req: Request) -> Result<Response> {
        let notice: Notice = req.json().await?;
        let Some(provider) = native::for_device(&self.env, &notice.endpoint) else {
            return Response::error("Provider unavailable", 503);
        };
        let sql = self.state.storage().sql();
        let now = now_ms();
        sql.exec(
            "CREATE TABLE IF NOT EXISTS events(id TEXT PRIMARY KEY,at INTEGER,status INTEGER)",
            None,
        )?;
        sql.exec(
            "DELETE FROM events WHERE at<=?",
            vec![(now - 600_000).into()],
        )?;
        let id = || vec![notice.event.as_str().into()];
        let status = sql
            .exec("SELECT status AS n FROM events WHERE id=?", id())?
            .to_array::<Count>()?;
        if let Some(row) = status.first() {
            return Ok(Response::empty()?.with_status(row.n as u16));
        }
        if sql
            .exec(
                "SELECT count(*) AS n FROM events WHERE at>?",
                vec![(now - 60_000).into()],
            )?
            .to_array::<Count>()?[0]
            .n
            >= 10
        {
            return Response::error("Too many alerts", 429);
        }
        // Claim before crossing an await. A concurrent retry sees a retryable
        // result until the provider accepts the first attempt.
        sql.exec(
            "INSERT INTO events VALUES(?,?,503)",
            vec![notice.event.as_str().into(), now.into()],
        )?;
        self.state
            .storage()
            .set_alarm(std::time::Duration::from_secs(660))
            .await?;
        let status = match provider.deliver(&notice.endpoint).await {
            Ok(200..=299) => 204,
            Ok(410) => 410,
            Ok(429) => 429,
            _ => 503,
        };
        if status == 204 || status == 410 {
            sql.exec(
                "UPDATE events SET status=? WHERE id=?",
                vec![i64::from(status).into(), notice.event.as_str().into()],
            )?;
        } else {
            // Count failed attempts against the device limit, but let the
            // workspace retry this event after its normal delay.
            sql.exec(
                "UPDATE events SET id=lower(hex(randomblob(32))) WHERE id=?",
                id(),
            )?;
        }
        Ok(Response::empty()?.with_status(status))
    }
    async fn alarm(&self) -> Result<Response> {
        self.state.storage().sql().exec(
            "DELETE FROM events WHERE at<=?",
            vec![(now_ms() - 600_000).into()],
        )?;
        Response::empty()
    }
}

//! Native alerts contain no message, workspace, sender or customer data.
//! Provider URLs are fixed here, never supplied by a client or credential.
use super::*;
use base64::engine::general_purpose::STANDARD;
use serde_json::Value;
use sha2::{Digest, Sha256};

const OAUTH: &str = "https://oauth2.googleapis.com/token";
const SCOPE: &str = "https://www.googleapis.com/auth/firebase.messaging";
const NOTICE: &str = "You have a new mention or direct message.";

#[derive(Deserialize)]
pub(super) struct Apple {
    key_id: String,
    team_id: String,
    topic: String,
    private_key: String,
    #[serde(default)]
    sandbox: bool,
}
#[derive(Deserialize)]
pub(super) struct Google {
    project_id: String,
    client_email: String,
    private_key: String,
}

pub(super) enum Provider {
    Apple(Apple),
    Google(Google),
}

pub(super) fn for_device(env: &Env, endpoint: &str) -> Option<Provider> {
    let (kind, token) = endpoint.split_once(':')?;
    match kind {
        "apns"
            if (32..=200).contains(&token.len())
                && token.len() % 2 == 0
                && token.bytes().all(|b| b.is_ascii_hexdigit()) =>
        {
            let a: Apple =
                serde_json::from_str(&env.secret("APNS_CONFIG").ok()?.to_string()).ok()?;
            if a.topic.is_empty()
                || a.team_id.is_empty()
                || a.key_id.is_empty()
                || !a.private_key.contains("BEGIN PRIVATE KEY")
            {
                return None;
            }
            Some(Provider::Apple(a))
        }
        "fcm"
            if (20..=4096).contains(&token.len())
                && token
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b":-_".contains(&b)) =>
        {
            let g: Google =
                serde_json::from_str(&env.secret("FCM_SERVICE_ACCOUNT").ok()?.to_string()).ok()?;
            if g.project_id.is_empty()
                || !g
                    .project_id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                || g.client_email.is_empty()
                || !g.private_key.contains("BEGIN PRIVATE KEY")
            {
                return None;
            }
            Some(Provider::Google(g))
        }
        _ => None,
    }
}

async fn jwt(pem: &str, header: Value, claims: Value, apple: bool) -> Result<String> {
    let der = STANDARD
        .decode(
            pem.lines()
                .filter(|s| !s.starts_with("-----"))
                .collect::<String>(),
        )
        .map_err(|_| Error::RustError("Invalid provider key".into()))?;
    let algo = if apple {
        r#"{"name":"ECDSA","namedCurve":"P-256"}"#
    } else {
        r#"{"name":"RSASSA-PKCS1-v1_5","hash":"SHA-256"}"#
    };
    let args = Array::new();
    for v in [
        JsValue::from_str("pkcs8"),
        Uint8Array::from(der.as_slice()).into(),
        js_sys::JSON::parse(algo)?,
        JsValue::FALSE,
        Array::of1(&"sign".into()).into(),
    ] {
        args.push(&v);
    }
    let key = subtle("importKey", args).await?;
    let data = format!(
        "{}.{}",
        B64.encode(header.to_string()),
        B64.encode(claims.to_string())
    );
    let params = if apple {
        r#"{"name":"ECDSA","hash":"SHA-256"}"#
    } else {
        algo
    };
    let sig = subtle(
        "sign",
        Array::of3(
            &js_sys::JSON::parse(params)?,
            &key,
            &Uint8Array::from(data.as_bytes()),
        ),
    )
    .await?;
    Ok(format!(
        "{data}.{}",
        B64.encode(Uint8Array::new(&sig).to_vec())
    ))
}

pub(super) async fn post(url: &str, headers: Headers, body: String) -> Result<Response> {
    let mut init = RequestInit::new();
    init.with_method(Method::Post)
        .with_headers(headers)
        .with_redirect(RequestRedirect::Manual)
        .with_body(Some(body.into()));
    Fetch::Request(Request::new_with_init(url, &init)?)
        .send()
        .await
}

// One token per provider per isolate. Refresh on credential changes and before expiry.
thread_local! {
    static TOKENS: RefCell<HashMap<bool,([u8;32],i64,String)>> = RefCell::new(HashMap::new());
}

impl Provider {
    async fn auth(&self) -> Result<String> {
        let now = now_ms() / 1000;
        let apple = matches!(self, Self::Apple(_));
        let mut hash = Sha256::new();
        match self {
            Self::Apple(a) => {
                hash.update(&a.private_key);
                hash.update(&a.key_id);
                hash.update(&a.team_id);
            }
            Self::Google(g) => {
                hash.update(&g.private_key);
                hash.update(&g.client_email);
            }
        }
        let id: [u8; 32] = hash.finalize().into();
        if let Some(token) = TOKENS.with(|t| {
            t.borrow()
                .get(&apple)
                .filter(|(key, exp, _)| *key == id && *exp > now)
                .map(|x| x.2.clone())
        }) {
            return Ok(token);
        }
        let (token, lifetime) = match self {
            Self::Apple(a) => (
                jwt(
                    &a.private_key,
                    json!({"alg":"ES256","kid":a.key_id}),
                    json!({"iss":a.team_id,"iat":now}),
                    true,
                )
                .await?,
                3000,
            ),
            Self::Google(g) => {
                let assertion=jwt(&g.private_key,json!({"alg":"RS256","typ":"JWT"}),json!({"iss":g.client_email,"scope":SCOPE,"aud":OAUTH,"iat":now,"exp":now+3600}),false).await?;
                let h = Headers::new();
                h.set("Content-Type", "application/x-www-form-urlencoded")?;
                let mut response=post(OAUTH,h,format!("grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Ajwt-bearer&assertion={assertion}")).await?;
                if response.status_code() != 200 {
                    return Err(Error::RustError("FCM OAuth failed".into()));
                }
                let data: Value = response.json().await?;
                let token = data["access_token"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| Error::RustError("Missing access token".into()))?;
                (
                    token.to_owned(),
                    data["expires_in"].as_i64().unwrap_or(0).clamp(0, 3600) - 60,
                )
            }
        };
        TOKENS.with(|t| {
            t.borrow_mut()
                .insert(apple, (id, now + lifetime, token.clone()))
        });
        Ok(token)
    }

    pub(super) async fn deliver(&self, endpoint: &str) -> Result<u16> {
        let token = endpoint.split_once(':').unwrap().1;
        let auth = self.auth().await?;
        let h = Headers::new();
        h.set("Content-Type", "application/json")?;
        h.set("Authorization", &format!("Bearer {auth}"))?;
        let now = now_ms() / 1000;
        let mut response=match self {
            Self::Apple(a)=>{
                let host=if a.sandbox {"api.sandbox.push.apple.com"}else{"api.push.apple.com"};
                h.set("apns-topic",&a.topic)?;
                h.set("apns-push-type","alert")?;
                h.set("apns-expiration",&(now+600).to_string())?;
                h.set("apns-collapse-id","yaklet-inbox")?;
                post(&format!("https://{host}/3/device/{token}"),h,json!({"aps":{"alert":{"title":"Yaklet","body":NOTICE},"sound":"default"}}).to_string()).await?
            }
            Self::Google(g)=>{
                post(&format!("https://fcm.googleapis.com/v1/projects/{}/messages:send",g.project_id),h,json!({"message":{"token":token,"notification":{"title":"Yaklet","body":NOTICE},"android":{"ttl":"600s","notification":{"tag":"yaklet-inbox","channel_id":"messages"}}}}).to_string()).await?
            }
        };
        let status = response.status_code();
        if status == 401 || status == 403 {
            TOKENS.with(|t| t.borrow_mut().remove(&matches!(self, Self::Apple(_))));
            return Ok(503);
        }
        if matches!(status, 400 | 404 | 410) {
            let data = response.json::<Value>().await.unwrap_or_default();
            let gone = match self {
                Self::Apple(_) => status == 410 || data["reason"] == "BadDeviceToken",
                Self::Google(_) => data["error"]["details"]
                    .as_array()
                    .is_some_and(|rows| rows.iter().any(|v| v["errorCode"] == "UNREGISTERED")),
            };
            return Ok(if gone { 410 } else { 400 });
        }
        Ok(status)
    }
}

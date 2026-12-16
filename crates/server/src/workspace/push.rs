use super::*;
mod native;
pub(crate) mod relay;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use serde_json::json;
use worker::{
    js_sys::{self, Array, Function, Promise, Reflect, Uint8Array},
    wasm_bindgen::{JsCast, JsValue},
    wasm_bindgen_futures::JsFuture,
};
pub(super) fn init(sql: &SqlStorage) {
    sql.exec("CREATE TABLE IF NOT EXISTS devices(endpoint TEXT PRIMARY KEY,owner TEXT,session TEXT,expires INTEGER,quiet_start INTEGER,quiet_end INTEGER,offset INTEGER);
 CREATE TABLE IF NOT EXISTS push_queue(endpoint TEXT,session TEXT,mid INTEGER,due INTEGER,tries INTEGER, PRIMARY KEY(endpoint,mid));",None).expect("push");
}
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Device {
    action: String,
    endpoint: String,
    quiet_start: i64,
    quiet_end: i64,
    offset: i64,
}
#[derive(Deserialize)]
struct Pending {
    endpoint: String,
    session: String,
    owner: String,
    mid: i64,
    channel_id: String,
    tries: i64,
}
fn provider(s: &str) -> Option<String> {
    let u = Url::parse(s).ok()?;
    if s.len() > 2048
        || u.scheme() != "https"
        || u.port().is_some()
        || !u.username().is_empty()
        || u.password().is_some()
        || u.fragment().is_some()
    {
        return None;
    }
    match (u.host_str()?, u.path()) {
        ("fcm.googleapis.com", p) if p.starts_with("/fcm/send/") || p.starts_with("/wp/") => {}
        ("updates.push.services.mozilla.com", p) if p.starts_with("/wpush/") => {}
        ("web.push.apple.com", p) if p.len() > 1 => {}
        _ => return None,
    }
    Some(u.origin().ascii_serialization())
}
// Web Crypto produces the raw ECDSA signature that ES256 needs.
async fn subtle(method: &str, args: Array) -> Result<JsValue> {
    let crypto = Reflect::get(&js_sys::global(), &"crypto".into())?;
    let api = Reflect::get(&crypto, &"subtle".into())?;
    let f: Function = Reflect::get(&api, &method.into())?.unchecked_into();
    Ok(JsFuture::from(Promise::resolve(&f.apply(&api, &args)?)).await?)
}
async fn signed(key: &str, aud: &str, contact: &str) -> Result<String> {
    let alg = js_sys::JSON::parse(r#"{"name":"ECDSA","namedCurve":"P-256"}"#)?;
    let args = Array::new();
    for v in [
        JsValue::from_str("jwk"),
        js_sys::JSON::parse(key)?,
        alg,
        JsValue::FALSE,
        Array::of1(&"sign".into()).into(),
    ] {
        args.push(&v);
    }
    let private = subtle("importKey", args).await?;
    let head = B64.encode(r#"{"typ":"JWT","alg":"ES256"}"#);
    let claims = B64.encode(json!({"aud":aud,"exp":now_ms()/1000+3600,"sub":contact}).to_string());
    let data = format!("{head}.{claims}");
    let alg = js_sys::JSON::parse(r#"{"name":"ECDSA","hash":"SHA-256"}"#)?;
    let sig = subtle(
        "sign",
        Array::of3(&alg, &private, &Uint8Array::from(data.as_bytes())),
    )
    .await?;
    Ok(format!(
        "{data}.{}",
        B64.encode(Uint8Array::new(&sig).to_vec())
    ))
}
impl Workspace {
    fn push_config(&self) -> Option<(String, String, String)> {
        let key = self.env.secret("PUSH_JWK").ok()?.to_string();
        let contact = self.env.var("PUSH_CONTACT").ok()?.to_string();
        let jwk: serde_json::Value = serde_json::from_str(&key).ok()?;
        let mut bytes = vec![4u8];
        for k in ["x", "y"] {
            let b = B64.decode(jwk[k].as_str()?).ok()?;
            if b.len() != 32 {
                return None;
            }
            bytes.extend(b)
        }
        Some((B64.encode(bytes), key, contact))
    }
    pub(super) fn push_device(&self, c: &Identity, q: Device) -> Api<Response> {
        let Some(session) = c.session.as_deref() else {
            return fail(403, "Sign in to manage devices.");
        };
        if q.action == "relay" {
            return match self.push_relay(session) {
                Some(client) => client.registration(),
                None => fail(503, "Shared notifications are not configured."),
            };
        }
        if q.action == "remove-native" {
            self.sql.exec("DELETE FROM devices WHERE session=? AND (endpoint LIKE 'apns:%' OR endpoint LIKE 'fcm:%' OR endpoint LIKE 'relay:%')", vec![session.into()])?;
            return json(&true);
        }
        let owned = vec![q.endpoint.as_str().into(), session.into()];
        if q.action == "status" {
            let active = self.count(
                "SELECT COUNT(*) AS n FROM devices WHERE endpoint=? AND session=?",
                owned,
            )?;
            return json(&json!({"key":self.push_config().map(|k|k.0),"active":active>0}));
        }
        if q.action == "remove" {
            self.sql
                .exec("DELETE FROM devices WHERE endpoint=? AND session=?", owned)?;
            return json(&true);
        }
        let shared = relay::handle(&q.endpoint);
        if !shared && q.endpoint.starts_with("relay:") {
            return fail(400, "Malformed relay handle.");
        }
        let native = shared || q.endpoint.starts_with("apns:") || q.endpoint.starts_with("fcm:");
        if !native && self.push_config().is_none() {
            return fail(503, "Push is not configured.");
        }
        if (shared && self.push_relay(session).is_none())
            || (native && !shared && native::for_device(&self.env, &q.endpoint).is_none())
        {
            return fail(
                400,
                "Unsupported token or native alerts are not configured.",
            );
        }
        if q.action != "add"
            || (!native && provider(&q.endpoint).is_none())
            || !(0..1440).contains(&q.quiet_start)
            || !(0..1440).contains(&q.quiet_end)
            || q.offset.abs_diff(0) > 840
        {
            return fail(400, "Unsupported provider or quiet hours.");
        }
        if self.count(
            "SELECT COUNT(*) AS n FROM devices WHERE owner=? AND endpoint!=? AND expires>? AND NOT (?=1 AND session=? AND (endpoint LIKE 'apns:%' OR endpoint LIKE 'fcm:%' OR endpoint LIKE 'relay:%'))",
            vec![c.user_id.as_str().into(), q.endpoint.as_str().into(),now_ms().into(),i64::from(native).into(),session.into()],
        )? >= 10
        {
            return fail(400, "Remove an old device first.");
        }
        if shared {
            if self.count(
                "SELECT COUNT(*) AS n FROM devices WHERE endpoint=? AND session!=?",
                vec![q.endpoint.as_str().into(), session.into()],
            )? > 0
            {
                return fail(400, "Invalid relay handle.");
            }
            // A new sealed handle is issued on foreground refresh. Keep any
            // queued messages for the same authenticated installation.
            self.sql.exec("UPDATE OR IGNORE push_queue SET endpoint=? WHERE session=? AND endpoint LIKE 'relay:%'",vec![q.endpoint.as_str().into(), session.into()])?;
        }
        if native {
            // A native session represents one app installation. Token rotation
            // must not leave earlier tokens subscribed.
            self.sql.exec("DELETE FROM devices WHERE session=? AND (endpoint LIKE 'apns:%' OR endpoint LIKE 'fcm:%' OR endpoint LIKE 'relay:%')",vec![session.into()])?;
        }
        self.sql.exec(
            "INSERT OR REPLACE INTO devices VALUES(?,?,?,?,?,?,?)",
            vec![
                q.endpoint.into(),
                c.user_id.as_str().into(),
                session.into(),
                c.expires_at_ms.unwrap_or(now_ms() + 86400000).into(),
                q.quiet_start.into(),
                q.quiet_end.into(),
                q.offset.into(),
            ],
        )?;
        json(&true)
    }
    pub(super) async fn queue_push(&self, mid: i64) -> Api<()> {
        if self.env.var("PUSH_CONTACT").is_err()
            && self.env.secret("APNS_CONFIG").is_err()
            && self.env.secret("FCM_SERVICE_ACCOUNT").is_err()
            && self.env.var("PUSH_RELAY").is_err()
        {
            return Ok(());
        }
        let due = now_ms() + 5000;
        self.sql.exec("INSERT OR IGNORE INTO push_queue SELECT d.endpoint,d.session,e.message_id,?,0 FROM email_due e JOIN devices d ON d.owner=e.user_id WHERE e.message_id=? AND d.expires>?",vec![due.into(),mid.into(),due.into()])?;
        if self.count(
            "SELECT COUNT(*) AS n FROM push_queue WHERE mid=?",
            vec![mid.into()],
        )? > 0
        {
            self.wake_by(due).await?
        }
        Ok(())
    }
    pub(super) async fn push_due(&self) -> Api<()> {
        let web = self.push_config();
        let now = now_ms();
        self.sql
            .exec("DELETE FROM devices WHERE expires<=?", vec![now.into()])?;
        self.sql.exec("DELETE FROM push_queue WHERE NOT EXISTS(SELECT 1 FROM devices d WHERE d.endpoint=push_queue.endpoint AND d.session=push_queue.session) OR NOT EXISTS(SELECT 1 FROM messages m WHERE m.id=push_queue.mid)",None)?;
        let jobs=self.sql.exec("SELECT q.*,d.owner,m.channel_id FROM push_queue q JOIN devices d USING(endpoint,session) JOIN messages m ON m.id=q.mid WHERE due<=? ORDER BY due LIMIT 20",vec![now.into()])?.to_array::<Pending>()?;
        for j in jobs {
            let u = &j.owner;
            let c = &j.channel_id;
            let args = || {
                vec![
                    j.endpoint.as_str().into(),
                    j.session.as_str().into(),
                    j.mid.into(),
                ]
            };
            let enabled=self.count("SELECT COUNT(*) AS n FROM devices WHERE endpoint=? AND session=? AND NOT EXISTS(SELECT 1 FROM inbox_flags WHERE owner=devices.owner AND mid=? AND state='read') AND ((?-offset-quiet_start+2880)%1440)>=(quiet_end-quiet_start+1440)%1440",vec![j.endpoint.as_str().into(),j.session.as_str().into(),j.mid.into(),(now/60000).into()])?>0;
            if enabled
                && self.visible_channel(c, u).is_ok()
                && !self.left_channels(u)?.contains(c)
                && !self.muted_by(c)?.contains(u)
                && self.paused_until(u)?.unwrap_or(0) <= now
                && self.read_position(u, c)? < j.mid
            {
                let code = if relay::handle(&j.endpoint) {
                    if let Some(client) = self.push_relay(&j.session) {
                        client.deliver(&j.endpoint, j.mid).await
                    } else {
                        503
                    }
                } else if let Some(native) = native::for_device(&self.env, &j.endpoint) {
                    native.deliver(&j.endpoint).await.unwrap_or(503)
                } else if let (Some(aud), Some((public, key, contact))) =
                    (provider(&j.endpoint), web.as_ref())
                {
                    let token = signed(key, &aud, contact).await?;
                    let headers = Headers::new();
                    headers.set("TTL", "600")?;
                    headers.set("Authorization", &format!("vapid t={token}, k={public}"))?;
                    let mut init = RequestInit::new();
                    init.with_method(Method::Post)
                        .with_headers(headers)
                        .with_redirect(RequestRedirect::Manual);
                    let request = Request::new_with_init(&j.endpoint, &init)?;
                    Fetch::Request(request)
                        .send()
                        .await
                        .map_or(503, |r| r.status_code())
                } else {
                    400
                };
                if code == 410 || code == 404 {
                    self.sql.exec(
                        "DELETE FROM devices WHERE endpoint=? AND session=?",
                        vec![j.endpoint.as_str().into(), j.session.as_str().into()],
                    )?;
                } else if (code >= 500 || code == 429) && j.tries < 2 {
                    self.sql.exec("UPDATE push_queue SET tries=tries+1,due=due+60000 WHERE endpoint=? AND session=? AND mid=?",args())?;
                    continue;
                }
            }
            self.sql.exec(
                "DELETE FROM push_queue WHERE endpoint=? AND session=? AND mid=?",
                args(),
            )?;
        }
        let due = self.count("SELECT coalesce(min(due),0) AS n FROM push_queue", vec![])?;
        if due > 0 {
            self.wake_by(due).await?
        }
        Ok(())
    }
}

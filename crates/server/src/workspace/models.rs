//! Where a workspace's agents get AI models: a relay to a gateway, such as
//! OpenRouter, Vercel's AI Gateway or Cloudflare's, with a key that never
//! leaves the server.
//!
//! - **Whose key:** the workspace's own, kept sealed with the vault's key,
//!   or the one whoever runs the server provides ("use yaklet's" when we
//!   host it), from its `MODELS_GATEWAY`, `MODELS_KEY`, `MODELS_ACCOUNT` and
//!   `MODELS_GATEWAY_ID` settings.
//! - **Agents' calls:** an agent gets a model token from its owner's app,
//!   which works only for model calls here and runs out in a day. It calls
//!   `/workspaces/{id}/models/v1/chat/completions` and `/models`, an
//!   OpenAI-compatible API; this checks the token, adds the key, and passes
//!   the call on, streaming the answer back.
//! - **Use:** every answer's tokens, and cost where the gateway says, are
//!   kept per person, with a monthly limit owners and admins set; with
//!   models the server provides, its own limit applies too.

use std::cell::RefCell;
use std::rc::Rc;

use futures_util::StreamExt;
use serde_json::Value;
use sha2::{Digest, Sha256};
use yaklet_protocol::api::{
    MAX_GATEWAY_KEY_BYTES, ModelGateway, ModelSource, ModelToken, ModelUse, Models, NewModelToken,
    SetModels,
};

use super::*;

/// How long a model token works.
const MODEL_TOKEN_MS: i64 = 24 * 60 * 60 * 1000;

/// What a model token starts with, so it's known for what it is if it's
/// pasted somewhere.
const MODEL_TOKEN_PREFIX: &str = "ykm_";

/// The name the workspace's own key is sealed under, apart from the vault's
/// secrets.
const SEALED_KEY_NAME: &str = "models:gateway-key";

/// With models this server provides, the most tokens a workspace uses a
/// month unless `MODELS_MONTHLY_TOKENS` says otherwise.
const PROVIDED_MONTHLY_TOKENS: u64 = 2_000_000;

#[derive(Deserialize)]
struct ModelsRow {
    source: Option<String>,
    gateway: Option<String>,
    account: Option<String>,
    gateway_id: Option<String>,
    key_sealed: Option<String>,
    key_set_at_ms: Option<i64>,
    key_set_by: Option<String>,
    monthly_tokens: Option<i64>,
}

#[derive(Deserialize)]
struct TokenRow {
    user_id: String,
    agent_id: Option<String>,
    expires_at_ms: i64,
}

#[derive(Deserialize)]
struct UseRow {
    user_id: String,
    tokens: i64,
    cost: f64,
    calls: i64,
}

/// Where a call goes, and with what.
struct Upstream {
    gateway: ModelGateway,
    /// The OpenAI-compatible API's address, without a trailing `/`.
    base: String,
    key: String,
}

/// What a model answer said it used, gathered as it streams by.
#[derive(Default)]
struct Meter {
    /// What's come of a line not yet ended.
    partial: String,
    prompt: u64,
    completion: u64,
    cost: f64,
    model: Option<String>,
}

impl Meter {
    /// Reads what an answer streamed: lines of `data: {json}`, the last of
    /// which carries its usage.
    fn feed(&mut self, bytes: &[u8]) {
        self.partial.push_str(&String::from_utf8_lossy(bytes));
        while let Some(end) = self.partial.find('\n') {
            let line: String = self.partial.drain(..=end).collect();
            if let Some(data) = line.trim().strip_prefix("data:")
                && let Ok(value) = serde_json::from_str::<Value>(data.trim())
            {
                self.read(&value);
            }
        }
    }

    /// Reads one answer, or one part of a streamed one.
    fn read(&mut self, value: &Value) {
        if let Some(model) = value["model"].as_str() {
            self.model = Some(model.to_string());
        }
        let usage = &value["usage"];
        if usage.is_object() {
            self.prompt = usage["prompt_tokens"].as_u64().unwrap_or(self.prompt);
            self.completion = usage["completion_tokens"]
                .as_u64()
                .unwrap_or(self.completion);
            if let Some(cost) = usage["cost"].as_f64() {
                self.cost = cost;
            }
        }
    }
}

impl Workspace {
    /// The workspace's models, as `caller` may see them.
    pub(super) fn models(&self, caller: &Identity) -> Api<Models> {
        let row = self.models_row()?;
        let provided = self.provided_gateway();
        let source = row.as_ref().map(source_of).unwrap_or_default();
        let gateway = match source {
            ModelSource::Off => None,
            ModelSource::Provided => provided,
            ModelSource::Own => row
                .as_ref()
                .and_then(|row| gateway_of(row.gateway.as_deref())),
        };
        let usage = self.month_use()?;
        let manages = caller.role.unwrap_or_default().manages_people();
        Ok(Models {
            source,
            gateway,
            provided,
            account: row.as_ref().and_then(|row| row.account.clone()),
            gateway_id: row.as_ref().and_then(|row| row.gateway_id.clone()),
            key_set_at_ms: row.as_ref().and_then(|row| row.key_set_at_ms),
            key_set_by: row.as_ref().and_then(|row| row.key_set_by.clone()),
            monthly_tokens: self.monthly_limit(row.as_ref(), source),
            used_tokens: usage.iter().map(|one| one.tokens).sum(),
            used_cost: usage.iter().map(|one| one.cost).sum(),
            usage: if manages { usage } else { Vec::new() },
        })
    }

    /// Changes where the workspace's agents get models. Owners and admins.
    pub(super) fn set_models(&self, caller: &Identity, body: SetModels) -> Api<Models> {
        if !caller.role.unwrap_or_default().manages_people() {
            return fail(
                403,
                "Only owners and admins can choose the workspace’s models.",
            );
        }
        let row = self.models_row()?;
        let mut sealed = row.as_ref().and_then(|row| row.key_sealed.clone());
        let mut set_at = row.as_ref().and_then(|row| row.key_set_at_ms);
        let mut set_by = row.as_ref().and_then(|row| row.key_set_by.clone());
        let before = row
            .as_ref()
            .and_then(|row| gateway_of(row.gateway.as_deref()));
        let (gateway, account, gateway_id) = match body.source {
            ModelSource::Off => (before, None, None),
            ModelSource::Provided => {
                if self.provided_gateway().is_none() {
                    return fail(400, "This server doesn’t provide models.");
                }
                (before, None, None)
            }
            ModelSource::Own => {
                let Some(gateway) = body.gateway else {
                    return fail(400, "Choose a gateway.");
                };
                match body.key.as_deref().map(str::trim) {
                    Some(key) if !key.is_empty() => {
                        if key.len() > MAX_GATEWAY_KEY_BYTES || key.chars().any(char::is_control) {
                            return fail(400, "That isn’t a gateway key.");
                        }
                        sealed = Some(self.seal(SEALED_KEY_NAME, key)?);
                        set_at = Some(now_ms());
                        set_by = Some(caller.user_id.clone());
                    }
                    // A key for another gateway won't do for this one.
                    _ if sealed.is_none() || before != Some(gateway) => {
                        return fail(400, &format!("Paste the {} key.", gateway.name()));
                    }
                    _ => {}
                }
                let id = |value: Option<String>, what: &str| -> Api<Option<String>> {
                    match value.map(|value| value.trim().to_string()) {
                        Some(value) if plain_id(&value) => Ok(Some(value)),
                        Some(_) => fail(400, &format!("That isn’t a Cloudflare {what}.")),
                        None => Ok(None),
                    }
                };
                let (account, gateway_id) = if gateway == ModelGateway::Cloudflare {
                    let account = id(body.account, "account id")?;
                    let gateway_id = id(body.gateway_id, "gateway id")?;
                    if account.is_none() || gateway_id.is_none() {
                        return fail(400, "Cloudflare needs the account id and the gateway’s id.");
                    }
                    (account, gateway_id)
                } else {
                    (None, None)
                };
                (Some(gateway), account, gateway_id)
            }
        };
        let monthly = body
            .monthly_tokens
            .map(|tokens| tokens.min(i64::MAX as u64) as i64);
        self.sql.exec(
            "INSERT INTO models (id, source, gateway, account, gateway_id, key_sealed,
                 key_set_at_ms, key_set_by, monthly_tokens)
             VALUES (1, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET source = excluded.source,
                 gateway = excluded.gateway, account = excluded.account,
                 gateway_id = excluded.gateway_id, key_sealed = excluded.key_sealed,
                 key_set_at_ms = excluded.key_set_at_ms, key_set_by = excluded.key_set_by,
                 monthly_tokens = excluded.monthly_tokens",
            vec![
                source_name(body.source).into(),
                gateway.map(gateway_name).into(),
                account.into(),
                gateway_id.into(),
                sealed.into(),
                set_at.into(),
                set_by.into(),
                monthly.into(),
            ],
        )?;
        self.models(caller)
    }

    /// A token for `caller`'s, or their agent's, model calls.
    pub(super) fn model_token(&self, caller: &Identity, body: NewModelToken) -> Api<ModelToken> {
        if let Some(agent) = &body.agent_id {
            self.own_agent(caller, agent)?;
        }
        if self.upstream()?.is_none() {
            return fail(409, "This workspace hasn’t set up models yet.");
        }
        let token = format!("{MODEL_TOKEN_PREFIX}{}", random_hex(32)?);
        let expires_at_ms = now_ms() + MODEL_TOKEN_MS;
        // Those run out are let go as new ones are made.
        self.sql.exec(
            "DELETE FROM model_tokens WHERE expires_at_ms <= ?",
            vec![now_ms().into()],
        )?;
        self.sql.exec(
            "INSERT INTO model_tokens (hash, user_id, agent_id, expires_at_ms) VALUES (?, ?, ?, ?)",
            vec![
                token_hash(&token).into(),
                caller.user_id.clone().into(),
                body.agent_id.into(),
                expires_at_ms.into(),
            ],
        )?;
        let Some(workspace) = self.workspace_name()?.filter(|name| !name.is_empty()) else {
            return fail(500, "This workspace can't tell its own id.");
        };
        Ok(ModelToken {
            token,
            base_path: format!("/workspaces/{workspace}/models/v1"),
            expires_at_ms,
        })
    }

    /// An agent's model call, `/models/v1/{rest}`, made with a model token:
    /// passed to the gateway with the workspace's key, and its answer
    /// streamed back, counting what it used.
    pub(super) async fn model_call(&self, mut req: Request, rest: &[&str]) -> Api<Response> {
        let (user_id, agent_id) = self.model_caller(&req)?;
        let Some(upstream) = self.upstream()? else {
            return fail(409, "This workspace hasn’t set up models yet.");
        };
        match (req.method(), rest) {
            (Method::Get, ["models"]) => self.list_models(&upstream).await,
            (Method::Post, ["chat", "completions"]) => {
                let row = self.models_row()?;
                let source = row.as_ref().map(source_of).unwrap_or_default();
                if let Some(limit) = self.monthly_limit(row.as_ref(), source) {
                    let used: u64 = self.month_use()?.iter().map(|one| one.tokens).sum();
                    if used >= limit {
                        return fail(
                            429,
                            &format!("This workspace has used its {limit} tokens this month."),
                        );
                    }
                }
                let bytes = read_body_up_to(&mut req, usize::MAX).await?;
                let mut body: Value = serde_json::from_slice(&bytes).map_err(|_| {
                    Failure(400, "That isn’t a chat completions request.".to_string())
                })?;
                if !body["model"].is_string() {
                    return fail(400, "Say which model.");
                }
                let streaming = body["stream"].as_bool() == Some(true);
                // Asked for what it used, to count it, and who's asking, as
                // a hash, so the gateway can tell people apart.
                if streaming {
                    body["stream_options"]["include_usage"] = Value::Bool(true);
                }
                if upstream.gateway == ModelGateway::OpenRouter {
                    body["usage"]["include"] = Value::Bool(true);
                }
                body["user"] = Value::String(token_hash(&user_id)[..16].to_string());
                self.chat(&upstream, body, streaming, user_id, agent_id)
                    .await
            }
            _ => fail(404, "Not a model call this relays."),
        }
    }

    /// Who a model call's token is for: a person, and their agent if it's
    /// one's. Refused if it's run out, or they're no longer here, or the
    /// agent's no longer theirs.
    fn model_caller(&self, req: &Request) -> Api<(String, Option<String>)> {
        let token = req
            .headers()
            .get("Authorization")?
            .and_then(|auth| auth.strip_prefix("Bearer ").map(str::to_string))
            .filter(|token| token.starts_with(MODEL_TOKEN_PREFIX));
        let refused = || fail(401, "That model token doesn’t work here.");
        let Some(token) = token else {
            return refused();
        };
        let Some(row) = self
            .sql
            .exec(
                "SELECT user_id, agent_id, expires_at_ms FROM model_tokens WHERE hash = ?",
                vec![token_hash(&token).into()],
            )?
            .to_array::<TokenRow>()?
            .pop()
        else {
            return refused();
        };
        if row.expires_at_ms <= now_ms() {
            return fail(401, "That model token has run out. Ask for another.");
        }
        if self
            .person_row(&row.user_id)?
            .is_none_or(|person| person.removed())
        {
            return refused();
        }
        if let Some(agent) = &row.agent_id
            && self.owner_of(agent)?.as_deref() != Some(row.user_id.as_str())
        {
            return refused();
        }
        Ok((row.user_id, row.agent_id))
    }

    /// Passes a chat completions request on, and its answer back: as it
    /// streams, if it's asked for that way, counting what it used once
    /// it's done.
    async fn chat(
        &self,
        upstream: &Upstream,
        body: Value,
        streaming: bool,
        user_id: String,
        agent_id: Option<String>,
    ) -> Api<Response> {
        let asked_for = body["model"].as_str().unwrap_or_default().to_string();
        let mut answer = send_upstream(upstream, "/chat/completions", Some(&body)).await?;
        let status = answer.status_code();
        let content_type = answer
            .headers()
            .get("Content-Type")?
            .unwrap_or_else(|| "application/json".to_string());
        let headers = Headers::new();
        headers.set("Content-Type", &content_type)?;
        headers.set("Cache-Control", "no-store")?;
        if status != 200 {
            // What the gateway said went wrong, as it said it.
            let text = answer.text().await.unwrap_or_default();
            return Ok(Response::ok(text)?
                .with_status(status)
                .with_headers(headers));
        }
        if !streaming {
            let text = answer.text().await?;
            let mut meter = Meter::default();
            if let Ok(value) = serde_json::from_str::<Value>(&text) {
                meter.read(&value);
            }
            record_use(&self.sql, &meter, &user_id, agent_id.as_deref(), &asked_for);
            return Ok(Response::ok(text)?.with_headers(headers));
        }
        let meter = Rc::new(RefCell::new(Meter::default()));
        let fed = meter.clone();
        let passing = answer.stream()?.map(move |chunk| {
            if let Ok(bytes) = &chunk {
                fed.borrow_mut().feed(bytes);
            }
            chunk
        });
        // Counted once it's all gone by.
        let sql = self.sql.clone();
        let counted = futures_util::stream::once(async move {
            record_use(
                &sql,
                &meter.borrow(),
                &user_id,
                agent_id.as_deref(),
                &asked_for,
            );
        })
        .filter_map(|_| async { None::<Result<Vec<u8>>> });
        Ok(Response::from_stream(passing.chain(counted))?.with_headers(headers))
    }

    /// The models the gateway offers, as it lists them.
    async fn list_models(&self, upstream: &Upstream) -> Api<Response> {
        let mut answer = send_upstream(upstream, "/models", None).await?;
        let status = answer.status_code();
        let text = answer.text().await.unwrap_or_default();
        let headers = Headers::new();
        headers.set("Content-Type", "application/json")?;
        Ok(Response::ok(text)?
            .with_status(status)
            .with_headers(headers))
    }

    /// Where calls go now, if anywhere.
    fn upstream(&self) -> Api<Option<Upstream>> {
        let row = self.models_row()?;
        let source = row.as_ref().map(source_of).unwrap_or_default();
        let found = match source {
            ModelSource::Off => None,
            ModelSource::Provided => match (self.provided_gateway(), self.env.secret("MODELS_KEY"))
            {
                (Some(gateway), Ok(key)) => {
                    let account = self.env.var("MODELS_ACCOUNT").ok().map(|v| v.to_string());
                    let gateway_id = self
                        .env
                        .var("MODELS_GATEWAY_ID")
                        .ok()
                        .map(|v| v.to_string());
                    Some((gateway, key.to_string(), account, gateway_id))
                }
                _ => None,
            },
            ModelSource::Own => {
                let row = row.as_ref();
                match (
                    row.and_then(|row| gateway_of(row.gateway.as_deref())),
                    row.and_then(|row| row.key_sealed.as_deref()),
                ) {
                    (Some(gateway), Some(sealed)) => Some((
                        gateway,
                        vault::open(&self.vault_cipher()?, SEALED_KEY_NAME, sealed)?,
                        row.and_then(|row| row.account.clone()),
                        row.and_then(|row| row.gateway_id.clone()),
                    )),
                    _ => None,
                }
            }
        };
        let Some((gateway, key, account, gateway_id)) = found else {
            return Ok(None);
        };
        let (origin, path) = match gateway {
            ModelGateway::OpenRouter => ("https://openrouter.ai", "/api/v1".to_string()),
            ModelGateway::Vercel => ("https://ai-gateway.vercel.sh", "/v1".to_string()),
            ModelGateway::Cloudflare => match (account, gateway_id) {
                (Some(account), Some(gateway_id)) => (
                    "https://gateway.ai.cloudflare.com",
                    format!("/v1/{account}/{gateway_id}/compat"),
                ),
                _ => return Ok(None),
            },
        };
        // On a development server, the pretend gateway's address, with the
        // real one's path, so it can tell which it is.
        let base = match self.models_base() {
            Some(pretend) => format!("{pretend}{path}"),
            None => format!("{origin}{path}"),
        };
        Ok(Some(Upstream { gateway, base, key }))
    }

    /// On a development server, a pretend gateway on this computer to call
    /// instead, such as `script/fake-gateway`: its `MODELS_BASE` setting, an
    /// address without a path.
    fn models_base(&self) -> Option<String> {
        let base = self.env.var("MODELS_BASE").ok()?.to_string();
        (self.trace && sites::on_this_computer(&base))
            .then(|| base.trim_end_matches('/').to_string())
    }

    /// The gateway this server provides, if it does: its `MODELS_GATEWAY`,
    /// with a `MODELS_KEY`.
    fn provided_gateway(&self) -> Option<ModelGateway> {
        self.env.secret("MODELS_KEY").ok()?;
        gateway_of(Some(&self.env.var("MODELS_GATEWAY").ok()?.to_string()))
    }

    /// The most tokens a month: the workspace's own limit, and with models
    /// this server provides, its limit too, whichever's less.
    fn monthly_limit(&self, row: Option<&ModelsRow>, source: ModelSource) -> Option<u64> {
        let own = row
            .and_then(|row| row.monthly_tokens)
            .map(|tokens| tokens.max(0) as u64);
        let server = (source == ModelSource::Provided).then(|| {
            self.env
                .var("MODELS_MONTHLY_TOKENS")
                .ok()
                .and_then(|value| value.to_string().parse().ok())
                .unwrap_or(PROVIDED_MONTHLY_TOKENS)
        });
        match (own, server) {
            (Some(own), Some(server)) => Some(own.min(server)),
            (own, server) => own.or(server),
        }
    }

    fn models_row(&self) -> Api<Option<ModelsRow>> {
        Ok(self
            .sql
            .exec(
                "SELECT source, gateway, account, gateway_id, key_sealed, key_set_at_ms,
                     key_set_by, monthly_tokens FROM models WHERE id = 1",
                None,
            )?
            .to_array::<ModelsRow>()?
            .pop())
    }

    /// Each person's use this month, most first.
    fn month_use(&self) -> Api<Vec<ModelUse>> {
        let rows: Vec<UseRow> = self
            .sql
            .exec(
                "SELECT user_id, SUM(prompt_tokens + completion_tokens) AS tokens,
                     SUM(cost) AS cost, COUNT(*) AS calls
                 FROM model_use WHERE at_ms >= ? GROUP BY user_id ORDER BY tokens DESC",
                vec![month_start(now_ms()).into()],
            )?
            .to_array()?;
        Ok(rows
            .into_iter()
            .map(|row| ModelUse {
                user_id: row.user_id,
                tokens: row.tokens.max(0) as u64,
                cost: row.cost,
                calls: row.calls.max(0) as u64,
            })
            .collect())
    }
}

/// Calls the gateway's `path`: a POST with `body`, or a GET without one.
async fn send_upstream(upstream: &Upstream, path: &str, body: Option<&Value>) -> Api<Response> {
    let headers = Headers::new();
    match upstream.gateway {
        // Its own token, not the providers' keys it keeps for you.
        ModelGateway::Cloudflare => {
            headers.set("cf-aig-authorization", &format!("Bearer {}", upstream.key))?
        }
        _ => headers.set("Authorization", &format!("Bearer {}", upstream.key))?,
    }
    if upstream.gateway == ModelGateway::OpenRouter {
        headers.set("HTTP-Referer", "https://yaklet.app")?;
        headers.set("X-Title", "yaklet")?;
    }
    let mut init = RequestInit::new();
    match body {
        Some(body) => {
            headers.set("Content-Type", "application/json")?;
            init.with_method(Method::Post);
            init.with_body(Some(wasm_bindgen::JsValue::from_str(&body.to_string())));
        }
        None => {
            init.with_method(Method::Get);
        }
    }
    init.with_headers(headers);
    let request = Request::new_with_init(&format!("{}{path}", upstream.base), &init)?;
    Fetch::Request(request)
        .send()
        .await
        .map_err(|error| Failure(502, format!("The gateway couldn’t be reached: {error}")))
}

/// Keeps what an answer used. A failure is logged, not passed on: the
/// answer's gone by already.
fn record_use(
    sql: &SqlStorage,
    meter: &Meter,
    user_id: &str,
    agent_id: Option<&str>,
    asked_for: &str,
) {
    let model = meter.model.clone().unwrap_or_else(|| asked_for.to_string());
    let kept = sql.exec(
        "INSERT INTO model_use (user_id, agent_id, model, prompt_tokens, completion_tokens, cost,
             at_ms)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
        vec![
            user_id.into(),
            agent_id.into(),
            model.into(),
            (meter.prompt.min(i64::MAX as u64) as i64).into(),
            (meter.completion.min(i64::MAX as u64) as i64).into(),
            meter.cost.into(),
            now_ms().into(),
        ],
    );
    if let Err(error) = kept {
        console_error!("keeping a model call's use: {error}");
    }
}

/// A token as it's kept: a hash, never the token.
fn token_hash(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

/// The start of the month `at_ms` is in, UTC, in milliseconds.
fn month_start(at_ms: i64) -> i64 {
    let date = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(at_ms as f64));
    js_sys::Date::utc(date.get_utc_full_year() as f64, date.get_utc_month() as f64) as i64
}

/// Whether `id` could be a Cloudflare account or gateway id.
fn plain_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn source_of(row: &ModelsRow) -> ModelSource {
    match row.source.as_deref() {
        Some("provided") => ModelSource::Provided,
        Some("own") => ModelSource::Own,
        _ => ModelSource::Off,
    }
}

fn source_name(source: ModelSource) -> &'static str {
    match source {
        ModelSource::Off => "off",
        ModelSource::Provided => "provided",
        ModelSource::Own => "own",
    }
}

fn gateway_of(name: Option<&str>) -> Option<ModelGateway> {
    match name? {
        "openrouter" => Some(ModelGateway::OpenRouter),
        "vercel" => Some(ModelGateway::Vercel),
        "cloudflare" => Some(ModelGateway::Cloudflare),
        _ => None,
    }
}

fn gateway_name(gateway: ModelGateway) -> &'static str {
    match gateway {
        ModelGateway::OpenRouter => "openrouter",
        ModelGateway::Vercel => "vercel",
        ModelGateway::Cloudflare => "cloudflare",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_streamed_answer_says_what_it_used_at_the_end() {
        let mut meter = Meter::default();
        // Split mid-line, as a stream may be.
        meter.feed(b"data: {\"model\":\"openai/gpt-5\",\"choices\":[]}\n\ndata: {\"cho");
        meter.feed(b"ices\":[],\"usage\":{\"prompt_tokens\":120,\"completion_tokens\":30,\"cost\":0.0012}}\n\ndata: [DONE]\n\n");
        assert_eq!((meter.prompt, meter.completion), (120, 30));
        assert!((meter.cost - 0.0012).abs() < 1e-9);
        assert_eq!(meter.model.as_deref(), Some("openai/gpt-5"));
    }

    #[test]
    fn ids_are_plain() {
        assert!(plain_id("abc123-def_4"));
        assert!(!plain_id("abc/../x") && !plain_id(""));
    }
}

//! Where a workspace's agents get AI models: a relay to a gateway, such as
//! OpenRouter, Vercel's AI Gateway or Cloudflare's, with a key that never
//! leaves the server.
//!
//! - **Whose key:** the workspace's own, kept sealed with the vault's key,
//!   or the one whoever runs the server provides ("use yaklet's" when we
//!   host it), from its `MODELS_GATEWAY`, `MODELS_KEY`, `MODELS_ACCOUNT` and
//!   `MODELS_GATEWAY_ID` settings, limited by `MODELS_MONTHLY_TOKENS`,
//!   `MODELS_MONTHLY_DOLLARS` and `MODELS_ALLOWED`.
//! - **Agents' calls:** an agent gets a model token from its owner's app,
//!   which works only for model calls here and runs out in a day. It's
//!   signed for this workspace, so the Worker turns away anything else
//!   before it reaches this object. The agent calls
//!   `/workspaces/{id}/models/v1/chat/completions` and `/models`, an
//!   OpenAI-compatible API; this checks the token, adds the key, and passes
//!   the call on, streaming the answer back.
//! - **Use:** each call is counted before it's passed on, at most what it
//!   could use, then settled at what the gateway says it used; a call cut
//!   off is settled at an estimate. So the monthly limit holds, however
//!   many calls come at once and whether or not anyone reads the answers.

use std::pin::Pin;
use std::task::{Context as TaskContext, Poll};

use futures_util::Stream;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use yaklet_protocol::api::{
    Balance, MAX_GATEWAY_KEY_BYTES, ModelGateway, ModelSource, ModelToken, ModelUse, Models,
    NewModelToken, SetModels,
};

use super::*;

/// How long a model token works.
const MODEL_TOKEN_MS: i64 = 24 * 60 * 60 * 1000;

/// The most model tokens a person has working at once: making another lets
/// the oldest go.
const MODEL_TOKENS_EACH: i64 = 20;

/// The name the workspace's own key is sealed under, apart from the vault's
/// secrets.
const SEALED_KEY_NAME: &str = "models:gateway-key";

/// With models this server provides, the most tokens a workspace uses a
/// month unless `MODELS_MONTHLY_TOKENS` says otherwise.
const PROVIDED_MONTHLY_TOKENS: u64 = 2_000_000;

/// What a call is counted at before its answer, for the answer, when it
/// doesn't say the most it may be.
const ANSWER_RESERVE: u64 = 8_192;

/// Below this many tokens left in the month, a call that doesn't say the
/// most its answer may be is told it may be only what's left.
const CAP_BELOW: u64 = 32_768;

/// How long the gateway's list of models is kept.
const MODELS_LIST_MS: i64 = 10 * 60 * 1000;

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

#[derive(Deserialize)]
struct IdRow {
    id: i64,
}

/// Where a call goes, and with what.
struct Upstream {
    gateway: ModelGateway,
    /// The OpenAI-compatible API's address, without a trailing `/`.
    base: String,
    /// Where its models are listed: `{base}/models`, or for Cloudflare,
    /// its model search, in its own shape.
    models_url: String,
    key: String,
    /// For Cloudflare, the gateway calls go through.
    gateway_id: Option<String>,
    /// Whose key: the server's, whose account and its limits aren't the
    /// workspace's business, or the workspace's own.
    source: ModelSource,
}

/// What Workers AI charges for a neuron, in US dollars: $0.011 per 1,000.
const DOLLARS_PER_NEURON: f64 = 0.011 / 1000.0;

/// What a model answer said it used, gathered as it streams by.
#[derive(Default)]
struct Meter {
    /// What's come of a line not yet ended.
    partial: String,
    /// The most the gateway said it used, in any part: the whole, once it
    /// says the whole.
    usage: Option<(u64, u64)>,
    cost: f64,
    /// What each part said it used, added up: Workers AI says what each
    /// part used, the whole only at the end, so for an answer cut off this
    /// is what it used so far.
    parts: (u64, u64),
    parts_cost: f64,
    /// Whether the answer said it was done (`data: [DONE]`).
    done: bool,
    model: Option<String>,
    /// Characters of answer seen, to estimate it by if the gateway never
    /// says.
    answered: u64,
}

impl Meter {
    /// Reads what an answer streamed: lines of `data: {json}`, the last of
    /// which carries its usage.
    fn feed(&mut self, bytes: &[u8]) {
        self.partial.push_str(&String::from_utf8_lossy(bytes));
        while let Some(end) = self.partial.find('\n') {
            let line: String = self.partial.drain(..=end).collect();
            let Some(data) = line.trim().strip_prefix("data:").map(str::trim) else {
                continue;
            };
            if data == "[DONE]" {
                self.done = true;
            } else if let Ok(value) = serde_json::from_str::<Value>(data) {
                self.read(&value);
            }
        }
        // A line that never ends is no answer: don't keep it all.
        if self.partial.len() > 1024 * 1024 {
            self.answered += self.partial.len() as u64;
            self.partial.clear();
        }
    }

    /// Reads one answer, or one part of a streamed one.
    fn read(&mut self, value: &Value) {
        if let Some(model) = value["model"].as_str() {
            self.model = Some(model.to_string());
        }
        if let Some(choices) = value["choices"].as_array() {
            for choice in choices {
                for part in [&choice["delta"], &choice["message"]] {
                    let text = part["content"].as_str().map_or(0, str::len)
                        + part["reasoning"].as_str().map_or(0, str::len)
                        + part["tool_calls"].as_array().map_or(0, |calls| {
                            calls.iter().map(|call| call.to_string().len()).sum()
                        });
                    self.answered += text as u64;
                }
            }
        }
        // Most gateways say what an answer used once, at the end; Workers AI
        // says so in every part, the last with the whole: the most said is
        // the whole.
        let usage = &value["usage"];
        if usage.is_object() {
            let prompt = usage["prompt_tokens"].as_u64().unwrap_or(0);
            let completion = usage["completion_tokens"].as_u64().unwrap_or(0);
            let (seen_prompt, seen_completion) = self.usage.unwrap_or((0, 0));
            self.usage = Some((seen_prompt.max(prompt), seen_completion.max(completion)));
            self.parts = (self.parts.0 + prompt, self.parts.1 + completion);
            let cost = usage["cost"]
                .as_f64()
                .or_else(|| usage["neurons"].as_f64().map(|n| n * DOLLARS_PER_NEURON));
            if let Some(cost) = cost {
                self.cost = self.cost.max(cost);
                self.parts_cost += cost;
            }
        }
    }

    /// What the call used, and what it cost: what the gateway said, once
    /// it's said the whole; for an answer cut off, what its parts said so
    /// far added up, or the estimate (a token for each four characters
    /// answered), whichever is more. Without a word from the gateway, the
    /// estimate, a token for each four characters asked too.
    fn used(&self, asked_bytes: u64, whole: bool) -> ((u64, u64), f64) {
        let answered = self.answered.div_ceil(4);
        match self.usage {
            Some(said) if whole => (said, self.cost),
            Some((prompt, completion)) => {
                // The prompt as the gateway counted it, if it did.
                let prompt = if prompt > 0 { prompt } else { asked_bytes / 4 };
                let completion = completion.max(self.parts.1).max(answered);
                ((prompt, completion), self.cost.max(self.parts_cost))
            }
            None => ((asked_bytes / 4, answered), self.cost),
        }
    }

    /// Whether the gateway said the answer was done, or what it used in
    /// full, as one that isn't streamed does.
    fn whole(&self) -> bool {
        self.done
    }
}

/// A call counted before it's passed on, to settle at what it used.
struct Settle {
    sql: SqlStorage,
    row: i64,
    asked_bytes: u64,
}

impl Settle {
    /// Settles the call at what it used; `whole` if its answer came to its
    /// end.
    fn finish(self, meter: &Meter, whole: bool) {
        let ((prompt, completion), cost) = meter.used(self.asked_bytes, whole);
        let settled = self.sql.exec(
            "UPDATE model_use SET prompt_tokens = ?, completion_tokens = ?, cost = ?,
                 model = COALESCE(?, model), settled = 1
             WHERE id = ?",
            vec![
                (prompt.min(i64::MAX as u64) as i64).into(),
                (completion.min(i64::MAX as u64) as i64).into(),
                cost.into(),
                meter.model.clone().into(),
                self.row.into(),
            ],
        );
        if let Err(error) = settled {
            console_error!("settling a model call's use: {error}");
        }
    }

    /// Keeps a call counted at the most it could have used: one the gateway
    /// turned down after it may have answered, such as a guardrail blocking
    /// what it said.
    fn keep(self) {
        if let Err(error) = self.sql.exec(
            "UPDATE model_use SET settled = 1 WHERE id = ?",
            vec![self.row.into()],
        ) {
            console_error!("keeping a model call's use: {error}");
        }
    }

    /// Forgets a call the gateway never answered, or turned down before
    /// any model ran: it used nothing.
    fn void(self) {
        if let Err(error) = self
            .sql
            .exec("DELETE FROM model_use WHERE id = ?", vec![self.row.into()])
        {
            console_error!("forgetting a model call: {error}");
        }
    }
}

/// A streamed answer on its way back, read as it goes by and settled when
/// it ends: when it's all gone by, when the gateway fails partway, or when
/// whoever asked stops reading, as a "stop" button does.
struct Metered {
    inner: Pin<Box<ByteStream>>,
    meter: Meter,
    settle: Option<Settle>,
}

impl Stream for Metered {
    type Item = Result<Vec<u8>>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<Option<Self::Item>> {
        let polled = self.inner.as_mut().poll_next(cx);
        match &polled {
            Poll::Ready(Some(Ok(bytes))) => {
                let bytes = bytes.clone();
                self.meter.feed(&bytes);
            }
            Poll::Ready(None) => {
                // Ended, but whole only if the gateway said it was done.
                let whole = self.meter.whole();
                if let Some(settle) = self.settle.take() {
                    settle.finish(&self.meter, whole);
                }
            }
            Poll::Ready(Some(Err(_))) => {
                if let Some(settle) = self.settle.take() {
                    settle.finish(&self.meter, false);
                }
            }
            Poll::Pending => {}
        }
        polled
    }
}

impl Drop for Metered {
    fn drop(&mut self) {
        if let Some(settle) = self.settle.take() {
            settle.finish(&self.meter, false);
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
            monthly_tokens: own_limit(row.as_ref()),
            server_monthly_tokens: provided.map(|_| self.server_limit()),
            used_tokens: usage.iter().map(|one| one.tokens).sum(),
            used_cost: usage.iter().map(|one| one.cost).sum(),
            usage: if manages { usage } else { Vec::new() },
        })
    }

    /// Changes where the workspace's agents get models. Owners and admins.
    /// Choosing anything but its own key forgets the key.
    pub(super) fn set_models(&self, caller: &Identity, body: SetModels) -> Api<Models> {
        if !caller.role.unwrap_or_default().manages_people() {
            return fail(
                403,
                "Only owners and admins can choose the workspace’s models.",
            );
        }
        if body.source != ModelSource::Off {
            self.agents_on()?;
        }
        let row = self.models_row()?;
        let mut sealed = row.as_ref().and_then(|row| row.key_sealed.clone());
        let mut set_at = row.as_ref().and_then(|row| row.key_set_at_ms);
        let mut set_by = row.as_ref().and_then(|row| row.key_set_by.clone());
        let before = row
            .as_ref()
            .and_then(|row| gateway_of(row.gateway.as_deref()));
        let (gateway, account, gateway_id) = match body.source {
            ModelSource::Off | ModelSource::Provided => {
                if body.source == ModelSource::Provided && self.provided_gateway().is_none() {
                    return fail(400, "This server doesn’t provide models.");
                }
                (sealed, set_at, set_by) = (None, None, None);
                (None, None, None)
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
        self.models_list.replace(None);
        self.models(caller)
    }

    /// A token for `caller`'s, or their agent's, model calls.
    pub(super) fn model_token(&self, caller: &Identity, body: NewModelToken) -> Api<ModelToken> {
        self.agents_on()?;
        if let Some(agent) = &body.agent_id {
            self.own_agent(caller, agent)?;
        }
        if self.upstream()?.is_none() {
            return fail(409, "This workspace hasn’t set up models yet.");
        }
        let Some(workspace) = self.workspace_name()?.filter(|name| !name.is_empty()) else {
            return fail(500, "This workspace can't tell its own id.");
        };
        let random = random_hex(32)?;
        let Some(signature) = crate::model_token_signature(&self.env, &workspace, &random) else {
            return fail(
                503,
                "This server has no vault key, which model tokens are signed with.",
            );
        };
        let token = format!("{}{random}_{signature}", crate::MODEL_TOKEN_PREFIX);
        let expires_at_ms = now_ms() + MODEL_TOKEN_MS;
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
        // At most so many each: the oldest go.
        self.sql.exec(
            "DELETE FROM model_tokens WHERE user_id = ?1 AND hash NOT IN
                 (SELECT hash FROM model_tokens WHERE user_id = ?1
                  ORDER BY expires_at_ms DESC LIMIT ?2)",
            vec![caller.user_id.clone().into(), MODEL_TOKENS_EACH.into()],
        )?;
        Ok(ModelToken {
            token,
            base_path: format!("/workspaces/{workspace}/models/v1"),
            expires_at_ms,
        })
    }

    /// An agent's model call, `/models/v1/{rest}`, made with a model token:
    /// passed to the gateway with the workspace's key, and its answer
    /// streamed back, counting what it used. Refusals are in the shape
    /// OpenAI's clients read.
    pub(super) async fn model_call(&self, req: Request, rest: &[&str]) -> Api<Response> {
        match self.relay(req, rest).await {
            Ok(response) => Ok(response),
            Err(Failure(status, message)) => openai_error(status, &message),
        }
    }

    async fn relay(&self, mut req: Request, rest: &[&str]) -> Api<Response> {
        let (user_id, agent_id) = self.model_caller(&req)?;
        self.agents_on()?;
        let Some(upstream) = self.upstream()? else {
            return fail(409, "This workspace hasn’t set up models yet.");
        };
        match (req.method(), rest) {
            (Method::Get, ["models"]) => self.list_models(&upstream).await,
            (Method::Post, ["chat", "completions"]) => {
                let bytes = read_body_up_to(&mut req, crate::MAX_MODEL_CALL_BYTES).await?;
                let asked_bytes = bytes.len() as u64;
                let not_chat =
                    || Failure(400, "That isn’t a chat completions request.".to_string());
                let mut body: Map<String, Value> = match serde_json::from_slice(&bytes) {
                    Ok(Value::Object(body)) => body,
                    _ => return Err(not_chat()),
                };
                drop(bytes);
                let Some(model) = body
                    .get("model")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                else {
                    return fail(400, "Say which model.");
                };
                if !self.allowed(&upstream, &model) {
                    return fail(403, &format!("{model} isn’t offered here."));
                }
                if body.get("n").and_then(Value::as_u64).is_some_and(|n| n > 1) {
                    return fail(400, "One answer at a time: n can only be 1.");
                }
                let streaming = body.get("stream").and_then(Value::as_bool) == Some(true);
                // Asked for what it used, to count it, and who's asking, as
                // a hash, so the gateway can tell people apart; whatever
                // the call said about either is replaced.
                let who = Value::String(token_hash(&user_id)[..16].to_string());
                if streaming {
                    object_at(&mut body, "stream_options")?
                        .insert("include_usage".to_string(), Value::Bool(true));
                }
                body.insert("user".to_string(), who.clone());
                match upstream.gateway {
                    ModelGateway::OpenRouter => {
                        object_at(&mut body, "usage")?
                            .insert("include".to_string(), Value::Bool(true));
                    }
                    ModelGateway::Vercel => {
                        object_at(object_at(&mut body, "providerOptions")?, "gateway")?
                            .insert("user".to_string(), who);
                    }
                    ModelGateway::Cloudflare => {}
                }
                // Older Workers AI models refuse an assistant message whose
                // content is null, as agents send with tool calls: empty
                // instead.
                if upstream.gateway == ModelGateway::Cloudflare
                    && model.starts_with("@cf/")
                    && let Some(messages) = body.get_mut("messages").and_then(Value::as_array_mut)
                {
                    for message in messages {
                        if message["role"] == "assistant" && message["content"].is_null() {
                            message["content"] = Value::String(String::new());
                        }
                    }
                }
                // With the server's account: nothing it pays for beyond the
                // model asked for, such as fallbacks to others or web search.
                if upstream.source == ModelSource::Provided {
                    body.remove("models");
                    body.remove("plugins");
                }
                let settle = self.count_ahead(
                    &mut body,
                    &upstream,
                    asked_bytes,
                    &user_id,
                    agent_id.as_deref(),
                    &model,
                )?;
                self.chat(&upstream, Value::Object(body), streaming, settle)
                    .await
            }
            _ => fail(404, "Not a model call this relays."),
        }
    }

    /// Counts a call before it's passed on, at the most it could use, so
    /// calls at once can't go past the month's limit together; and if it's
    /// near the limit, tells the gateway the answer may be only what's
    /// left. Refused if the month's tokens, or the server's dollars, are
    /// used up.
    fn count_ahead(
        &self,
        body: &mut Map<String, Value>,
        upstream: &Upstream,
        asked_bytes: u64,
        user_id: &str,
        agent_id: Option<&str>,
        model: &str,
    ) -> Api<Settle> {
        let row = self.models_row()?;
        let usage = self.month_use()?;
        let used: u64 = usage.iter().map(|one| one.tokens).sum();
        let asked = asked_bytes / 4;
        let most = ["max_completion_tokens", "max_tokens"]
            .iter()
            .find_map(|key| body.get(*key).and_then(Value::as_u64));
        let mut reserve = most.unwrap_or(ANSWER_RESERVE);
        if upstream.source == ModelSource::Provided
            && let Some(dollars) = self.server_dollars()
        {
            let spent: f64 = usage.iter().map(|one| one.cost).sum();
            if spent >= dollars {
                return fail(
                    429,
                    "This workspace has used its share of this server’s models this month.",
                );
            }
        }
        if let Some(limit) = self.effective_limit(row.as_ref(), upstream.source) {
            let left = limit.saturating_sub(used);
            if left == 0 {
                return fail(
                    429,
                    &format!("This workspace has used its {limit} tokens this month."),
                );
            }
            if asked >= left {
                return fail(429, "That’s more than this workspace has left this month.");
            }
            let room = left - asked;
            if most.is_some_and(|most| most > room) || (most.is_none() && room < CAP_BELOW) {
                body.insert("max_tokens".to_string(), Value::from(room));
                body.remove("max_completion_tokens");
                reserve = room;
            }
        }
        let row: IdRow = self
            .sql
            .exec(
                "INSERT INTO model_use (user_id, agent_id, model, prompt_tokens, completion_tokens,
                     cost, at_ms, settled)
                 VALUES (?, ?, ?, ?, ?, 0, ?, 0) RETURNING id",
                vec![
                    user_id.into(),
                    agent_id.into(),
                    model.into(),
                    (asked.min(i64::MAX as u64) as i64).into(),
                    (reserve.min(i64::MAX as u64) as i64).into(),
                    now_ms().into(),
                ],
            )?
            .one()?;
        Ok(Settle {
            sql: self.sql.clone(),
            row: row.id,
            asked_bytes,
        })
    }

    /// Who a model call's token is for: a person, and their agent if it's
    /// one's. Refused if it's run out, or they're no longer here, or the
    /// agent's been removed or is no longer theirs.
    fn model_caller(&self, req: &Request) -> Api<(String, Option<String>)> {
        let token = req
            .headers()
            .get("Authorization")?
            .and_then(|auth| auth.strip_prefix("Bearer ").map(str::to_string))
            .filter(|token| token.starts_with(crate::MODEL_TOKEN_PREFIX));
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
        // Gone, or a guest since, who has no part in the workspace's models.
        if self
            .person_row(&row.user_id)?
            .is_none_or(|person| person.removed())
            || self.is_guest(&row.user_id)?
        {
            return refused();
        }
        if let Some(agent) = &row.agent_id {
            let theirs = self.person_row(agent)?.is_some_and(|agent| {
                !agent.removed() && agent.agent_owner.as_deref() == Some(row.user_id.as_str())
            });
            if !theirs {
                return refused();
            }
        }
        Ok((row.user_id, row.agent_id))
    }

    /// Passes a chat completions request on, and its answer back: as it
    /// streams, if it's asked for that way, settling what it used once it's
    /// done or cut off.
    async fn chat(
        &self,
        upstream: &Upstream,
        body: Value,
        streaming: bool,
        settle: Settle,
    ) -> Api<Response> {
        let sent = send_upstream(upstream, "/chat/completions", Some(&body)).await;
        drop(body);
        let mut answer = match sent {
            Ok(answer) => answer,
            Err(failure) => {
                settle.void();
                return Err(failure);
            }
        };
        let status = answer.status_code();
        let headers = Headers::new();
        headers.set("Cache-Control", "no-store")?;
        if status != 200 {
            let text = answer.text().await.unwrap_or_default();
            // Turned down before any model ran: nothing used. Otherwise it may
            // have answered first, as when a guardrail blocks what it said, so
            // it stays counted at the most it could have used.
            if refused_before_answering(status, &text) {
                settle.void();
            } else {
                settle.keep();
            }
            return gateway_refused(upstream, status, &text);
        }
        if !streaming {
            let text = answer.text().await?;
            let mut meter = Meter::default();
            if let Ok(value) = serde_json::from_str::<Value>(&text) {
                meter.read(&value);
            }
            // An answer that isn't streamed says what it used in full.
            let whole = meter.usage.is_some();
            settle.finish(&meter, whole);
            headers.set("Content-Type", "application/json")?;
            return Ok(Response::ok(text)?.with_headers(headers));
        }
        headers.set("Content-Type", "text/event-stream")?;
        let metered = Metered {
            inner: Box::pin(answer.stream()?),
            meter: Meter::default(),
            settle: Some(settle),
        };
        Ok(Response::from_stream(metered)?.with_headers(headers))
    }

    /// The models the gateway offers, kept a while, and with the server's
    /// account, only those it allows.
    async fn list_models(&self, upstream: &Upstream) -> Api<Response> {
        let fresh = self
            .models_list
            .borrow()
            .as_ref()
            .filter(|(at, base, _)| now_ms() - at < MODELS_LIST_MS && *base == upstream.base)
            .map(|(_, _, text)| text.clone());
        let text = match fresh {
            Some(text) => text,
            None => {
                let mut answer = send_to(upstream, &upstream.models_url, None).await?;
                let status = answer.status_code();
                let text = answer.text().await.unwrap_or_default();
                if status != 200 {
                    return gateway_refused(upstream, status, &text);
                }
                let read = serde_json::from_str::<Value>(&text).map(|list| {
                    // Cloudflare's model search, in OpenAI's shape.
                    if upstream.gateway == ModelGateway::Cloudflare {
                        let models: Vec<Value> = list["result"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|model| {
                                let id = model["name"].as_str()?;
                                Some(serde_json::json!({
                                    "id": id,
                                    "object": "model",
                                    "description": model["description"],
                                }))
                            })
                            .collect();
                        serde_json::json!({ "object": "list", "data": models })
                    } else {
                        list
                    }
                });
                let text = match read {
                    Ok(mut list) => {
                        if let Some(models) = list["data"].as_array_mut() {
                            models.retain(|model| {
                                model["id"]
                                    .as_str()
                                    .is_some_and(|id| self.allowed(upstream, id))
                            });
                        }
                        list.to_string()
                    }
                    Err(_) => return fail(502, "The gateway’s list of models couldn’t be read."),
                };
                self.models_list
                    .replace(Some((now_ms(), upstream.base.clone(), text.clone())));
                text
            }
        };
        let headers = Headers::new();
        headers.set("Content-Type", "application/json")?;
        Ok(Response::ok(text)?.with_headers(headers))
    }

    /// Whether `model` may be asked for: any, with the workspace's own key;
    /// with the server's, those `MODELS_ALLOWED` lists, if it does. Each
    /// is a model's name, or ends with `*` for every name starting so.
    fn allowed(&self, upstream: &Upstream, model: &str) -> bool {
        if upstream.source != ModelSource::Provided {
            return true;
        }
        let Ok(allowed) = self.env.var("MODELS_ALLOWED") else {
            return true;
        };
        allowed
            .to_string()
            .split(',')
            .map(str::trim)
            .any(|one| match one.strip_suffix('*') {
                Some(start) => model.starts_with(start),
                None => !one.is_empty() && model == one,
            })
    }

    /// Where calls go now, if anywhere.
    fn upstream(&self) -> Api<Option<Upstream>> {
        let row = self.models_row()?;
        let source = row.as_ref().map(source_of).unwrap_or_default();
        let found = match source {
            ModelSource::Off => None,
            ModelSource::Provided => {
                match (self.provided_gateway(), self.env.secret("MODELS_KEY")) {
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
                }
            }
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
        // Cloudflare's REST API, with the gateway named in a header; its
        // models are found by its model search.
        let (origin, path, models_path) = match gateway {
            ModelGateway::OpenRouter => (
                "https://openrouter.ai",
                "/api/v1".to_string(),
                "/api/v1/models".to_string(),
            ),
            ModelGateway::Vercel => (
                "https://ai-gateway.vercel.sh",
                "/v1".to_string(),
                "/v1/models".to_string(),
            ),
            ModelGateway::Cloudflare => match (&account, &gateway_id) {
                (Some(account), Some(gateway_id)) if plain_id(account) && plain_id(gateway_id) => (
                    "https://api.cloudflare.com",
                    format!("/client/v4/accounts/{account}/ai/v1"),
                    format!(
                        "/client/v4/accounts/{account}/ai/models/search\
                             ?task=Text%20Generation&per_page=100"
                    ),
                ),
                _ => return Ok(None),
            },
        };
        // On a development server, the pretend gateway's address, with the
        // real one's path, so it can tell which it is.
        let origin = self.models_base().unwrap_or_else(|| origin.to_string());
        Ok(Some(Upstream {
            gateway,
            base: format!("{origin}{path}"),
            models_url: format!("{origin}{models_path}"),
            key,
            gateway_id: (gateway == ModelGateway::Cloudflare)
                .then_some(gateway_id)
                .flatten(),
            source,
        }))
    }

    /// What's left to spend with the workspace's own gateway key, as the
    /// gateway says: OpenRouter, the key's limit; Vercel, the team's AI
    /// Gateway Credits. `None` without a key of its own, or with
    /// Cloudflare's, which bills the account and doesn't say.
    pub(super) async fn gateway_balance(&self) -> Api<Option<Balance>> {
        let Some(upstream) = self.upstream()? else {
            return Ok(None);
        };
        if upstream.source != ModelSource::Own {
            return Ok(None);
        }
        let url = match upstream.gateway {
            ModelGateway::OpenRouter => format!("{}/key", upstream.base),
            ModelGateway::Vercel => format!("{}/credits", upstream.base),
            ModelGateway::Cloudflare => return Ok(None),
        };
        let name = upstream.gateway.name();
        let asked = async {
            let mut answer = send_to(&upstream, &url, None).await?;
            let status = answer.status_code();
            let text = answer.text().await.unwrap_or_default();
            Ok::<_, Failure>((status, text))
        };
        let (said, low) = match balances::within(asked).await {
            Some(Ok((200, text))) => match upstream.gateway {
                ModelGateway::OpenRouter => open_router_left(&text),
                _ => vercel_left(&text),
            },
            Some(Ok((401 | 403, _))) => (
                format!("{name} turned down the workspace’s key. Paste a new one."),
                true,
            ),
            Some(Ok(_)) => (format!("{name} couldn’t say what’s left just now."), false),
            Some(Err(_)) => (
                format!("{name} couldn’t be reached to say what’s left."),
                false,
            ),
            None => (format!("{name} took too long to say what’s left."), false),
        };
        Ok(Some(Balance {
            integration: "models".to_string(),
            said,
            low,
        }))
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

    /// With models this server provides, the most tokens a workspace uses a
    /// month: its `MODELS_MONTHLY_TOKENS`.
    fn server_limit(&self) -> u64 {
        self.env
            .var("MODELS_MONTHLY_TOKENS")
            .ok()
            .and_then(|value| value.to_string().parse().ok())
            .unwrap_or(PROVIDED_MONTHLY_TOKENS)
    }

    /// With models this server provides, the most a workspace's calls cost
    /// a month, where the gateway says what they cost: its
    /// `MODELS_MONTHLY_DOLLARS`, if set.
    fn server_dollars(&self) -> Option<f64> {
        self.env
            .var("MODELS_MONTHLY_DOLLARS")
            .ok()
            .and_then(|value| value.to_string().parse().ok())
    }

    /// The most tokens a month: the workspace's own limit, and with models
    /// this server provides, its limit too, whichever's less.
    fn effective_limit(&self, row: Option<&ModelsRow>, source: ModelSource) -> Option<u64> {
        let own = own_limit(row);
        let server = (source == ModelSource::Provided).then(|| self.server_limit());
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

    /// Each person's use this month, most first, with calls still under
    /// way counted at the most they could use.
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

/// The object at `key` in `body`, made if it's missing; refused if it's
/// something else, rather than replacing what the call said.
fn object_at<'a>(body: &'a mut Map<String, Value>, key: &str) -> Api<&'a mut Map<String, Value>> {
    let value = body
        .entry(key.to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    if value.is_null() {
        *value = Value::Object(Map::new());
    }
    value
        .as_object_mut()
        .ok_or_else(|| Failure(400, format!("{key} should be an object.")))
}

/// Whether the gateway turned a call down before any model ran: the key,
/// the rate, or the request itself refused. Not Cloudflare's guardrails or
/// data loss prevention blocking what the model said (2017, 2030), which
/// come after it's answered.
fn refused_before_answering(status: u16, text: &str) -> bool {
    let code = serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|value| value["errors"][0]["code"].as_u64());
    let after_answering = matches!(code, Some(2017 | 2030));
    matches!(status, 400 | 401 | 403 | 404 | 413 | 422 | 429) && !after_answering
}

/// A refusal, as OpenAI's API words them, so agents' clients can read it.
fn openai_error(status: u16, message: &str) -> Api<Response> {
    let body = serde_json::json!({
        "error": { "message": message, "type": "yaklet", "code": status }
    });
    Ok(Response::from_json(&body)?.with_status(status))
}

/// What to say when the gateway turns a call down. Its saying the key's no
/// good, or out of money, isn't the agent's token failing: that's a 502.
/// With the server's account, what the gateway said about the account
/// isn't passed on; with the workspace's own, it is.
fn gateway_refused(upstream: &Upstream, status: u16, text: &str) -> Api<Response> {
    let said = serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|value| {
            // OpenAI's shape, a plain message, or Cloudflare's list.
            value["error"]["message"]
                .as_str()
                .or(value["error"].as_str())
                .or(value["errors"][0]["message"].as_str())
                .or(value["message"].as_str())
                .map(str::to_string)
        })
        // Something else, such as a page of HTML, only with the workspace's
        // own account: with the server's, it might say things about it.
        .unwrap_or_else(|| match upstream.source {
            ModelSource::Provided => "it didn’t say why.".to_string(),
            _ => text.chars().take(200).collect(),
        });
    let said: String = said.chars().take(300).collect();
    let account_trouble = matches!(status, 401..=403);
    let (status, message) = match (upstream.source, account_trouble) {
        (ModelSource::Provided, true) => (
            502,
            "This server’s models aren’t available just now.".to_string(),
        ),
        (_, true) => (
            502,
            format!("The gateway turned down the workspace’s key ({status}): {said}"),
        ),
        (_, false) if status == 429 => (
            429,
            "The gateway is busy. Try again in a moment.".to_string(),
        ),
        (_, false) if (400..500).contains(&status) => (status, format!("The gateway said: {said}")),
        _ => (502, format!("The gateway failed ({status}).")),
    };
    openai_error(status, &message)
}

/// Calls the gateway's `path`: a POST with `body`, or a GET without one.
async fn send_upstream(upstream: &Upstream, path: &str, body: Option<&Value>) -> Api<Response> {
    send_to(upstream, &format!("{}{path}", upstream.base), body).await
}

/// Calls `url` at the gateway, with its key.
async fn send_to(upstream: &Upstream, url: &str, body: Option<&Value>) -> Api<Response> {
    let headers = Headers::new();
    headers.set("Authorization", &format!("Bearer {}", upstream.key))?;
    if let Some(gateway_id) = &upstream.gateway_id {
        headers.set("cf-aig-gateway-id", gateway_id)?;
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
    let request = Request::new_with_init(url, &init)?;
    Fetch::Request(request)
        .send()
        .await
        .map_err(|_| Failure(502, "The gateway couldn’t be reached.".to_string()))
}

/// A token as it's kept: a hash, never the token.
fn token_hash(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

/// The workspace's own monthly limit, if it set one.
fn own_limit(row: Option<&ModelsRow>) -> Option<u64> {
    row.and_then(|row| row.monthly_tokens)
        .map(|tokens| tokens.max(0) as u64)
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

/// What's left with an OpenRouter key, from its `/key` answer: of the
/// key's limit, if it has one, and whether it needs seeing to. The
/// account's own credits are shown only to a management key.
fn open_router_left(text: &str) -> (String, bool) {
    let answer: Value = serde_json::from_str(text).unwrap_or_default();
    let key = &answer["data"];
    if !key.is_object() {
        return (
            "OpenRouter’s answer about the key couldn’t be read.".to_string(),
            false,
        );
    }
    let again = match key["limit_reset"].as_str() {
        Some("daily") => ", which starts again each day",
        Some("weekly") => ", which starts again each week",
        Some("monthly") => ", which starts again each month",
        _ => "",
    };
    match (key["limit"].as_f64(), key["limit_remaining"].as_f64()) {
        (Some(limit), Some(left)) => (
            format!(
                "{} left of this key’s {} limit{again}.",
                balances::dollars(left.max(0.0)),
                balances::dollars(limit)
            ),
            left <= 0.0,
        ),
        _ if key["is_free_tier"].as_bool() == Some(true) => (
            "This key is on OpenRouter’s free tier: only free models, until the account buys \
             credits at openrouter.ai/settings/credits."
                .to_string(),
            false,
        ),
        _ => (
            format!(
                "No spending limit on this key; {} spent with it this month. The account’s \
                 credits are at openrouter.ai/settings/credits.",
                balances::dollars(key["usage_monthly"].as_f64().unwrap_or(0.0))
            ),
            false,
        ),
    }
}

/// What's left of a Vercel team's AI Gateway Credits, from its `/credits`
/// answer, and whether it needs seeing to.
fn vercel_left(text: &str) -> (String, bool) {
    let answer: Value = serde_json::from_str(text).unwrap_or_default();
    let number = |value: &Value| {
        value
            .as_f64()
            .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
    };
    match number(&answer["balance"]) {
        Some(left) if left > 0.0 => (
            format!(
                "{} of AI Gateway Credits left{}.",
                balances::dollars(left),
                number(&answer["total_used"])
                    .map(|used| format!("; {} used in all", balances::dollars(used)))
                    .unwrap_or_default()
            ),
            false,
        ),
        Some(_) => (
            "No AI Gateway Credits left. Add some in the AI Gateway tab of Vercel’s dashboard."
                .to_string(),
            true,
        ),
        None => (
            "Vercel’s answer about its credits couldn’t be read.".to_string(),
            false,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whats_left_at_a_gateway_is_said_plainly() {
        let (said, low) = open_router_left(
            r#"{"data":{"limit":100,"limit_remaining":74.5,"limit_reset":"monthly","usage_monthly":25.5}}"#,
        );
        assert_eq!(
            said,
            "$74.50 left of this key’s $100.00 limit, which starts again each month."
        );
        assert!(!low);
        let (said, low) =
            open_router_left(r#"{"data":{"limit":10,"limit_remaining":-0.5,"limit_reset":null}}"#);
        assert_eq!(said, "$0.00 left of this key’s $10.00 limit.");
        assert!(low);
        let (said, _) = open_router_left(
            r#"{"data":{"limit":null,"limit_remaining":null,"usage_monthly":3.25}}"#,
        );
        assert!(said.starts_with("No spending limit on this key; $3.25 spent"));
        let (said, _) = open_router_left(r#"{"data":{"limit":null,"is_free_tier":true}}"#);
        assert!(said.contains("free tier"));
        assert!(open_router_left("nope").0.contains("couldn’t be read"));
        let (said, low) = vercel_left(r#"{"balance":"95.50","total_used":"4.50"}"#);
        assert_eq!(
            said,
            "$95.50 of AI Gateway Credits left; $4.50 used in all."
        );
        assert!(!low);
        let (said, low) = vercel_left(r#"{"balance":"0.00","total_used":"10"}"#);
        assert!(said.starts_with("No AI Gateway Credits left"));
        assert!(low);
        assert!(vercel_left("{}").0.contains("couldn’t be read"));
    }

    #[test]
    fn a_streamed_answer_says_what_it_used_at_the_end() {
        let mut meter = Meter::default();
        // Split mid-line, as a stream may be.
        meter.feed(b"data: {\"model\":\"openai/gpt-5\",\"choices\":[{\"delta\":{\"content\":\"Hello there\"}}]}\r\n\r\ndata: {\"cho");
        meter.feed(b"ices\":[],\"usage\":{\"prompt_tokens\":120,\"completion_tokens\":30,\"cost\":0.0012}}\n\ndata: [DONE]\n\n");
        assert!(meter.whole());
        assert_eq!(meter.used(0, true).0, (120, 30));
        assert!((meter.cost - 0.0012).abs() < 1e-9);
        assert_eq!(meter.model.as_deref(), Some("openai/gpt-5"));
    }

    #[test]
    fn an_answer_cut_off_is_counted_by_its_length() {
        let mut meter = Meter::default();
        meter.feed(b"data: {\"choices\":[{\"delta\":{\"content\":\"twelve chars\"}}]}\n\n");
        // No usage came: 400 bytes asked is 100 tokens, 12 characters 3.
        assert_eq!(meter.used(400, false).0, (100, 3));
    }

    #[test]
    fn workers_ai_says_what_each_part_used_and_the_whole_at_the_end() {
        let mut meter = Meter::default();
        meter.feed(b"data: {\"choices\":[{\"delta\":{\"content\":\"\"}}],\"usage\":{\"prompt_tokens\":39,\"completion_tokens\":0,\"neurons\":1.04}}\n\n");
        meter.feed(b"data: {\"choices\":[{\"delta\":{\"content\":\" 2,\"}}],\"usage\":{\"prompt_tokens\":0,\"completion_tokens\":3,\"neurons\":0.61}}\n\n");
        meter.feed(b"data: {\"choices\":[{\"delta\":{\"content\":\" 3,\"}}],\"usage\":{\"prompt_tokens\":0,\"completion_tokens\":3,\"neurons\":0.61}}\n\n");
        // Cut off here: the prompt as Workers AI counted it, the parts so far
        // added up, and their neurons added up too.
        assert!(!meter.whole());
        let (tokens, cost) = meter.used(400, false);
        assert_eq!(tokens, (39, 6));
        assert!((cost - (1.04 + 0.61 + 0.61) * DOLLARS_PER_NEURON).abs() < 1e-12);
        meter.feed(b"data: {\"choices\":[],\"usage\":{\"prompt_tokens\":39,\"completion_tokens\":9,\"neurons\":2.88}}\n\ndata: [DONE]\n\n");
        assert!(meter.whole());
        let (tokens, cost) = meter.used(400, true);
        assert_eq!(tokens, (39, 9));
        assert!((cost - 2.88 * DOLLARS_PER_NEURON).abs() < 1e-12);
    }

    #[test]
    fn what_the_server_adds_never_panics_on_odd_requests() {
        let mut body: Map<String, Value> =
            serde_json::from_str(r#"{"stream_options":5,"usage":null}"#).unwrap();
        assert!(object_at(&mut body, "stream_options").is_err());
        assert!(object_at(&mut body, "usage").is_ok());
        assert!(object_at(&mut body, "providerOptions").is_ok());
    }

    #[test]
    fn only_refusals_before_any_model_ran_count_as_nothing() {
        assert!(refused_before_answering(401, ""));
        assert!(refused_before_answering(429, "{}"));
        assert!(refused_before_answering(
            400,
            r#"{"errors":[{"code":5006}]}"#
        ));
        // A guardrail or data loss prevention blocking what it said.
        assert!(!refused_before_answering(
            424,
            r#"{"errors":[{"code":2017}]}"#
        ));
        assert!(!refused_before_answering(
            400,
            r#"{"errors":[{"code":2030}]}"#
        ));
        assert!(!refused_before_answering(500, ""));
        assert!(!refused_before_answering(504, ""));
    }

    #[test]
    fn ids_are_plain() {
        assert!(plain_id("abc123-def_4"));
        assert!(!plain_id("abc/../x") && !plain_id(""));
    }
}

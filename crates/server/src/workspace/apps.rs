//! Apps: bots that post through yaklet's API and incoming webhooks, as
//! Slack's do (see docs/research/slack-platform.md).
//!
//! - **An app is a member:** its bot is a person, `app-…`, whose row says
//!   who added it. It belongs to the workspace, so it keeps working when
//!   they leave, and it's shown with an App badge. Like anyone, it can see
//!   the public channels, and private ones it's added to.
//! - **Owners and admins** add, change and remove apps, on the Integrations
//!   page.
//! - **Its bot token,** `ykb_<workspace>_<random>_<signature>`, is shown
//!   once; only its hash is kept. The Worker checks the signature before
//!   this object wakes. Calls are Slack's Web API: `POST /api/chat.postMessage`
//!   and so on, a few of its methods, with its answers (`{ok, error}`) and
//!   its scopes.
//! - **An incoming webhook** is a secret address that posts to one channel,
//!   taking Slack's incoming-webhook messages, so tools with a "Slack webhook
//!   URL" box work as they are. Its bot is added to the channel if it's
//!   private.
//! - **Text** is yaklet's, which is Slack's mrkdwn: Slack's `<@U…>`, `<#C…>`,
//!   `<url|label>` and `&lt;` are turned into yaklet's. An app can mention
//!   people, but never everyone: `@here`, `@channel` and `@everyone` from an
//!   app reach nobody.
//! - **Message ids** are Slack's `ts`: when it was sent, in seconds with six
//!   decimals, the last three of which tell messages sent in the same
//!   millisecond apart.

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use yaklet_protocol::api::{
    App, AppMade, AppToken, MAX_APP_ABOUT_CHARS, MAX_APPS, MAX_WEBHOOKS_PER_APP, NewApp,
    NewWebhook, UpdateApp, Webhook, is_app_scope,
};

use super::*;

/// Most messages an app posts to one channel: a burst, then one a second.
const POSTS_BURST: f64 = 5.0;
const POSTS_PER_SECOND: f64 = 1.0;
/// Most other calls an app makes: a burst, then this many a second.
const CALLS_BURST: f64 = 50.0;
const CALLS_PER_SECOND: f64 = 50.0 / 60.0;
/// Most messages and calls an app gets in a page.
const MOST_PER_PAGE: usize = 200;
/// How often an app's last use is written down.
const USE_WRITTEN_EVERY_MS: i64 = 60_000;

#[derive(Deserialize)]
struct AppRow {
    user_id: String,
    about: String,
    scopes: String,
    added_by: String,
    added_at_ms: i64,
    token_set_at_ms: Option<i64>,
    used_at_ms: Option<i64>,
}

impl AppRow {
    fn scopes(&self) -> Vec<String> {
        serde_json::from_str(&self.scopes).unwrap_or_default()
    }

    fn may(&self, scope: &str) -> bool {
        self.scopes().iter().any(|have| have == scope)
    }
}

#[derive(Deserialize)]
struct WebhookRow {
    id: String,
    app_id: String,
    channel_id: String,
    secret_hash: String,
    created_by: String,
    created_at_ms: i64,
    used_at_ms: Option<i64>,
}

impl From<WebhookRow> for Webhook {
    fn from(row: WebhookRow) -> Self {
        Webhook {
            id: row.id,
            channel_id: row.channel_id,
            created_by: row.created_by,
            created_at_ms: row.created_at_ms,
            used_at_ms: row.used_at_ms,
            path: None,
        }
    }
}

/// What a call to the API answers when it can't: Slack's error code, and
/// for a missing scope, which; past a limit, how many seconds to wait.
struct Refused(&'static str, Option<String>);

type Answer = std::result::Result<Value, Refused>;

fn refused(code: &'static str) -> Refused {
    Refused(code, None)
}

fn missing(scope: &str) -> Refused {
    Refused("missing_scope", Some(scope.to_string()))
}

impl Workspace {
    // --- Managing apps ---

    /// The workspace's apps. Owners and admins see their webhooks too.
    pub(super) fn apps(&self, caller: &Identity) -> Api<Vec<App>> {
        if caller.guest {
            return fail(403, "Guests can’t see the workspace’s apps.");
        }
        let manages = caller.role.unwrap_or_default().manages_people();
        let rows: Vec<AppRow> = self
            .sql
            .exec(
                "SELECT a.user_id, a.about, a.scopes, a.added_by, a.added_at_ms,
                        a.token_set_at_ms, a.used_at_ms
                 FROM apps a JOIN people p ON p.user_id = a.user_id
                 ORDER BY p.name COLLATE NOCASE",
                None,
            )?
            .to_array()?;
        rows.into_iter()
            .map(|row| self.app_of(row, manages))
            .collect()
    }

    /// Adds an app, with its bot, and makes its token, shown this once.
    pub(super) fn create_app(&self, caller: &Identity, new: NewApp) -> Api<AppMade> {
        managing(caller)?;
        if self.count("SELECT COUNT(*) AS n FROM apps", Vec::new())? >= MAX_APPS as i64 {
            return fail(
                400,
                &format!("A workspace can have up to {MAX_APPS} apps. Remove one to add another."),
            );
        }
        let name = self.member_name(&new.name, None, &caller.user_id, "app")?;
        let about = tidy_about(&new.about)?;
        let scopes = tidy_scopes(&new.scopes)?;
        let id = format!("app-{}", random_hex(8)?);
        let now = now_ms();
        // As someone joining, it starts with everything said till now read.
        self.sql.exec(
            "INSERT INTO people (user_id, name, role, joined_at_ms, read_since, app_by)
             VALUES (?, ?, 'member', ?, (SELECT COALESCE(MAX(id), 0) FROM messages), ?)",
            vec![
                id.clone().into(),
                name.into(),
                now.into(),
                caller.user_id.clone().into(),
            ],
        )?;
        self.sql.exec(
            "INSERT INTO apps (user_id, about, scopes, added_by, added_at_ms) VALUES (?, ?, ?, ?, ?)",
            vec![
                id.clone().into(),
                about.into(),
                scopes.into(),
                caller.user_id.clone().into(),
                now.into(),
            ],
        )?;
        let token = self.make_token(&id)?;
        self.tell_about(&id)?;
        Ok(AppMade {
            app: self.app(&id, true)?,
            token,
        })
    }

    /// Changes an app's name, what it's for, or what its token may do.
    pub(super) fn update_app(
        &self,
        caller: &Identity,
        app_id: &str,
        update: UpdateApp,
    ) -> Api<App> {
        managing(caller)?;
        self.app_row(app_id)?;
        // All checked before any's changed.
        let name = match &update.name {
            Some(typed) => Some(self.member_name(typed, Some(app_id), &caller.user_id, "app")?),
            None => None,
        };
        let about = update.about.as_deref().map(tidy_about).transpose()?;
        let scopes = update.scopes.as_deref().map(tidy_scopes).transpose()?;
        if let Some(name) = name {
            self.sql.exec(
                "UPDATE people SET name = ? WHERE user_id = ?",
                vec![name.into(), app_id.into()],
            )?;
            self.tell_about(app_id)?;
        }
        if let Some(about) = about {
            self.sql.exec(
                "UPDATE apps SET about = ? WHERE user_id = ?",
                vec![about.into(), app_id.into()],
            )?;
        }
        if let Some(scopes) = scopes {
            self.sql.exec(
                "UPDATE apps SET scopes = ? WHERE user_id = ?",
                vec![scopes.into(), app_id.into()],
            )?;
        }
        self.app(app_id, true)
    }

    /// Removes an app: its token and webhooks stop working, and its bot is
    /// removed as a person is, kept for what it said.
    pub(super) fn remove_app(&self, caller: &Identity, app_id: &str) -> Api<()> {
        managing(caller)?;
        self.app_row(app_id)?;
        let Some(person) = self.person_row(app_id)? else {
            return fail(404, "No such app.");
        };
        self.sql
            .exec("DELETE FROM webhooks WHERE app_id = ?", vec![app_id.into()])?;
        self.sql
            .exec("DELETE FROM apps WHERE user_id = ?", vec![app_id.into()])?;
        self.remove_person(&Removal {
            user_id: person.user_id.clone(),
            name: person.name.clone(),
            removed_at_ms: now_ms().max(person.joined_at_ms.unwrap_or(0) + 1),
        })?;
        self.forget_if_silent(app_id)
    }

    /// A new bot token for an app, shown this once: the old one stops
    /// working.
    pub(super) fn new_app_token(&self, caller: &Identity, app_id: &str) -> Api<AppToken> {
        managing(caller)?;
        self.app_row(app_id)?;
        Ok(AppToken {
            token: self.make_token(app_id)?,
        })
    }

    /// Adds an incoming webhook to an app, for a channel its bot can post
    /// in: a private one it's added to, if whoever adds it is in it. Its
    /// address is shown this once.
    pub(super) fn add_webhook(
        &self,
        caller: &Identity,
        app_id: &str,
        new: NewWebhook,
    ) -> Api<Webhook> {
        managing(caller)?;
        self.app_row(app_id)?;
        let hooks = self.count(
            "SELECT COUNT(*) AS n FROM webhooks WHERE app_id = ?",
            vec![app_id.into()],
        )?;
        if hooks >= MAX_WEBHOOKS_PER_APP as i64 {
            return fail(
                400,
                &format!("An app can have up to {MAX_WEBHOOKS_PER_APP} webhooks."),
            );
        }
        let channel = self.visible_channel(&new.channel_id, &caller.user_id)?;
        if channel.kind == ChannelKind::Direct {
            return fail(400, "A webhook posts to a channel, not a direct message.");
        }
        if channel.archived {
            return fail(400, "That channel is archived.");
        }
        if !channel.visible_to(app_id) {
            self.add_to_private(&channel, app_id)?;
        }
        let id = random_hex(8)?;
        let (path, hash) = self.make_hook_secret(&id)?;
        let now = now_ms();
        self.sql.exec(
            "INSERT INTO webhooks (id, app_id, channel_id, secret_hash, created_by, created_at_ms)
             VALUES (?, ?, ?, ?, ?, ?)",
            vec![
                id.clone().into(),
                app_id.into(),
                channel.id.clone().into(),
                hash.into(),
                caller.user_id.clone().into(),
                now.into(),
            ],
        )?;
        Ok(Webhook {
            id,
            channel_id: channel.id,
            created_by: caller.user_id.clone(),
            created_at_ms: now,
            used_at_ms: None,
            path: Some(path),
        })
    }

    /// A new address for a webhook, shown this once: the old one stops
    /// working.
    pub(super) fn new_webhook_secret(
        &self,
        caller: &Identity,
        app_id: &str,
        hook: &str,
    ) -> Api<Webhook> {
        managing(caller)?;
        let row = self.webhook_row(hook)?.filter(|row| row.app_id == app_id);
        let Some(row) = row else {
            return fail(404, "No such webhook.");
        };
        let (path, hash) = self.make_hook_secret(hook)?;
        self.sql.exec(
            "UPDATE webhooks SET secret_hash = ? WHERE id = ?",
            vec![hash.into(), hook.into()],
        )?;
        let mut webhook = Webhook::from(row);
        webhook.path = Some(path);
        Ok(webhook)
    }

    pub(super) fn remove_webhook(&self, caller: &Identity, app_id: &str, hook: &str) -> Api<()> {
        managing(caller)?;
        self.sql.exec(
            "DELETE FROM webhooks WHERE id = ? AND app_id = ?",
            vec![hook.into(), app_id.into()],
        )?;
        Ok(())
    }

    fn app(&self, app_id: &str, manages: bool) -> Api<App> {
        let row = self.app_row(app_id)?;
        self.app_of(row, manages)
    }

    fn app_of(&self, row: AppRow, manages: bool) -> Api<App> {
        let name = self.name_of(&row.user_id)?.unwrap_or_default();
        let webhooks = if manages {
            self.sql
                .exec(
                    "SELECT id, app_id, channel_id, secret_hash, created_by, created_at_ms,
                            used_at_ms
                     FROM webhooks WHERE app_id = ? ORDER BY created_at_ms",
                    vec![row.user_id.clone().into()],
                )?
                .to_array::<WebhookRow>()?
                .into_iter()
                .map(Webhook::from)
                .collect()
        } else {
            Vec::new()
        };
        Ok(App {
            scopes: row.scopes(),
            user_id: row.user_id,
            name,
            about: row.about,
            added_by: row.added_by,
            added_at_ms: row.added_at_ms,
            token_set_at_ms: row.token_set_at_ms,
            used_at_ms: row.used_at_ms,
            webhooks,
        })
    }

    fn app_row(&self, app_id: &str) -> Api<AppRow> {
        self.sql
            .exec(
                "SELECT user_id, about, scopes, added_by, added_at_ms, token_set_at_ms, used_at_ms
                 FROM apps WHERE user_id = ?",
                vec![app_id.into()],
            )?
            .to_array::<AppRow>()?
            .pop()
            .map_or_else(|| fail(404, "No such app."), Ok)
    }

    fn webhook_row(&self, hook: &str) -> Api<Option<WebhookRow>> {
        Ok(self
            .sql
            .exec(
                "SELECT id, app_id, channel_id, secret_hash, created_by, created_at_ms, used_at_ms
                 FROM webhooks WHERE id = ?",
                vec![hook.into()],
            )?
            .to_array::<WebhookRow>()?
            .pop())
    }

    /// Makes an app a new token, keeping only its hash: the token.
    fn make_token(&self, app_id: &str) -> Api<String> {
        let workspace = self.own_id()?;
        let random = random_hex(32)?;
        let Some(signature) =
            crate::token_signature(&self.env, crate::BOT_TOKENS, &workspace, &random)
        else {
            return fail(
                503,
                "This server has no vault key, which app tokens are signed with.",
            );
        };
        let token = format!(
            "{}{workspace}_{random}_{signature}",
            crate::BOT_TOKEN_PREFIX
        );
        self.sql.exec(
            "UPDATE apps SET token_hash = ?, token_set_at_ms = ? WHERE user_id = ?",
            vec![hash(&token).into(), now_ms().into(), app_id.into()],
        )?;
        Ok(token)
    }

    /// A webhook's new secret: its address's path, and the secret's hash.
    fn make_hook_secret(&self, hook: &str) -> Api<(String, String)> {
        let workspace = self.own_id()?;
        let random = random_hex(24)?;
        let Some(signature) = crate::token_signature(
            &self.env,
            crate::WEBHOOKS,
            &format!("{workspace}.{hook}"),
            &random,
        ) else {
            return fail(
                503,
                "This server has no vault key, which webhooks are signed with.",
            );
        };
        let secret = format!("{random}_{signature}");
        Ok((format!("/hooks/{workspace}/{hook}/{secret}"), hash(&secret)))
    }

    fn own_id(&self) -> Api<String> {
        self.workspace_name()?
            .filter(|name| !name.is_empty())
            .map_or_else(|| fail(500, "This workspace can't tell its own id."), Ok)
    }

    // --- Webhooks ---

    /// Posts what an incoming webhook was sent, as Slack takes them: JSON,
    /// or a form with `payload`. Slack's answers: `ok`, or its error, as
    /// text; with `?wait=true`, JSON with the message's `ts`.
    pub(super) async fn hook_post(&self, mut req: Request, hook: &str) -> Api<Response> {
        let plain = |status: u16, said: &str| -> Api<Response> {
            Ok(Response::ok(said)?.with_status(status))
        };
        let secret = req.headers().get("X-Hook-Secret")?.unwrap_or_default();
        let Some(row) = self.webhook_row(hook)? else {
            return plain(404, "no_service");
        };
        if !crate::same(&hash(&secret), &row.secret_hash) {
            return plain(403, "invalid_token");
        }
        if self.app_row(&row.app_id).is_err() {
            return plain(410, "no_service");
        }
        if let Some(wait) = self.limited(&format!("hook:{hook}"), POSTS_BURST, POSTS_PER_SECOND) {
            return Ok(Response::ok("rate_limited")?
                .with_status(429)
                .with_headers(retry_after(wait)?));
        }
        let wait = req
            .url()?
            .query_pairs()
            .any(|(key, value)| key == "wait" && value == "true");
        let Some(params) = read_params(&mut req).await else {
            return plain(400, "invalid_payload");
        };
        let text = self.message_text(&params, &row.app_id);
        if text.is_empty() {
            return plain(400, "no_text");
        }
        let channel = match self.channel(&row.channel_id) {
            Ok(channel) if channel.archived => return plain(410, "channel_is_archived"),
            Ok(channel) => channel,
            Err(_) => return plain(404, "channel_not_found"),
        };
        let parent = match string(&params, "thread_ts") {
            Some(ts) => match self.thread_at(&channel.id, &ts)? {
                Some(id) => Some(id),
                None => return plain(404, "thread_not_found"),
            },
            None => None,
        };
        let posted = match self
            .post_as_app(&row.app_id, &channel.id, &text, parent)
            .await
        {
            Ok(message) => message,
            Err(Failure(403, _)) => return plain(403, "action_prohibited"),
            Err(Failure(404, _)) => return plain(404, "channel_not_found"),
            Err(failure) => return Err(failure),
        };
        self.sql.exec(
            "UPDATE webhooks SET used_at_ms = ? WHERE id = ?",
            vec![now_ms().into(), hook.into()],
        )?;
        self.used(&row.app_id);
        if !wait {
            return plain(200, "ok");
        }
        json(&json!({
            "ok": true,
            "channel": channel.id,
            "ts": posted.as_ref().map(ts_of),
        }))
    }

    // --- The API ---

    /// Answers an app's call to Slack's `method`, as Slack would: always
    /// `{ok, …}`, with 200, but 429 and `Retry-After` past its limits.
    pub(super) async fn app_call(&self, mut req: Request, method: &str) -> Api<Response> {
        let answer = |answer: Answer| -> Api<Response> {
            match answer {
                Ok(mut value) => {
                    value["ok"] = json!(true);
                    json(&value)
                }
                Err(Refused(error, needed)) => {
                    let mut value = json!({ "ok": false, "error": error });
                    if let Some(needed) = needed {
                        value["needed"] = json!(needed);
                    }
                    json(&value)
                }
            }
        };
        let token = req
            .headers()
            .get("Authorization")?
            .and_then(|auth| {
                auth.strip_prefix("Bearer ")
                    .map(str::trim)
                    .map(str::to_string)
            })
            .unwrap_or_default();
        let app: Option<AppRow> = self
            .sql
            .exec(
                "SELECT user_id, about, scopes, added_by, added_at_ms, token_set_at_ms, used_at_ms
                 FROM apps WHERE token_hash = ?",
                vec![hash(&token).into()],
            )?
            .to_array()?
            .pop();
        let Some(app) = app else {
            return answer(Err(refused("invalid_auth")));
        };
        if !METHODS.contains(&method) {
            return answer(Err(refused("unknown_method")));
        }
        // One allowance for all of an app's calls, posts too; posting has a
        // tighter one per channel as well.
        if let Some(wait) = self.limited(
            &format!("api:{}", app.user_id),
            CALLS_BURST,
            CALLS_PER_SECOND,
        ) {
            return Ok(
                Response::from_json(&json!({ "ok": false, "error": "ratelimited" }))?
                    .with_status(429)
                    .with_headers(retry_after(wait)?),
            );
        }
        let Some(params) = read_params(&mut req).await else {
            return answer(Err(refused("invalid_arguments")));
        };
        self.used(&app.user_id);
        let result = match method {
            "auth.test" => self.auth_test(&app),
            "chat.postMessage" => match self.post_message(&app, &params).await? {
                Err(Refused("ratelimited", wait)) => {
                    let wait = wait.and_then(|wait| wait.parse().ok()).unwrap_or(1);
                    return Ok(Response::from_json(
                        &json!({ "ok": false, "error": "ratelimited" }),
                    )?
                    .with_status(429)
                    .with_headers(retry_after(wait)?));
                }
                result => result,
            },
            "chat.update" => self.update_message(&app, &params).await?,
            "chat.delete" => self.delete_message(&app, &params).await?,
            "reactions.add" => self.app_react(&app, &params, true)?,
            "reactions.remove" => self.app_react(&app, &params, false)?,
            "conversations.list" => self.conversations_list(&app, &params)?,
            "conversations.info" => self.conversations_info(&app, &params)?,
            "conversations.members" => self.conversations_members(&app, &params)?,
            "conversations.history" => self.conversations_history(&app, &params)?,
            "conversations.replies" => self.conversations_replies(&app, &params)?,
            "users.list" => self.users_list(&app, &params)?,
            "users.info" => self.users_info(&app, &params)?,
            _ => Err(refused("unknown_method")),
        };
        answer(result)
    }

    fn auth_test(&self, app: &AppRow) -> Answer {
        let workspace = self.own_id().map_err(|_| refused("internal_error"))?;
        let name = self
            .name_of(&app.user_id)
            .ok()
            .flatten()
            .unwrap_or_default();
        Ok(json!({
            "team_id": workspace,
            "user": name,
            "user_id": app.user_id,
            "bot_id": app.user_id,
            "app_id": app.user_id,
        }))
    }

    async fn post_message(&self, app: &AppRow, params: &Map<String, Value>) -> Api<Answer> {
        if !app.may("chat:write") {
            return Ok(Err(missing("chat:write")));
        }
        let channel = match self.app_channel(app, params) {
            Ok(channel) => channel,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if channel.archived {
            return Ok(Err(refused("is_archived")));
        }
        if let Some(wait) = self.limited(
            &format!("post:{}:{}", app.user_id, channel.id),
            POSTS_BURST,
            POSTS_PER_SECOND,
        ) {
            return Ok(Err(Refused("ratelimited", Some(wait.to_string()))));
        }
        let text = self.message_text(params, &app.user_id);
        if text.is_empty() {
            return Ok(Err(refused("no_text")));
        }
        let parent = match string(params, "thread_ts") {
            Some(ts) => match self.thread_at(&channel.id, &ts)? {
                Some(id) => Some(id),
                None => return Ok(Err(refused("thread_not_found"))),
            },
            None => None,
        };
        let message = match self
            .post_as_app(&app.user_id, &channel.id, &text, parent)
            .await
        {
            Ok(Some(message)) => message,
            Ok(None) => return Ok(Err(refused("no_text"))),
            Err(Failure(403, _)) => return Ok(Err(refused("not_in_channel"))),
            Err(Failure(404, _)) => return Ok(Err(refused("channel_not_found"))),
            Err(failure) => return Err(failure),
        };
        Ok(Ok(json!({
            "channel": channel.id,
            "ts": ts_of(&message),
            "message": self.slack_message(&message, &app.user_id),
        })))
    }

    async fn update_message(&self, app: &AppRow, params: &Map<String, Value>) -> Api<Answer> {
        if !app.may("chat:write") {
            return Ok(Err(missing("chat:write")));
        }
        let (channel, id) = match self.app_message(app, params, "ts") {
            Ok(found) => found,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if channel.archived {
            return Ok(Err(refused("is_archived")));
        }
        let text = self.message_text(params, &app.user_id);
        if text.is_empty() {
            return Ok(Err(refused("no_text")));
        }
        match self.edit(&app.user_id, &channel.id, id, &text).await {
            Ok(edited) => {
                if let Some((channel, message)) = edited
                    && let Err(Failure(_, error)) = self.add_previews(&channel, &message).await
                {
                    console_error!("previewing an app's links: {error}");
                }
                // As it is now, whether or not its links changed.
                let message = self.message_in(&channel, id)?;
                Ok(Ok(json!({
                    "channel": channel.id,
                    "ts": ts_of(&message),
                    "text": message.body,
                })))
            }
            Err(Failure(403, _)) => Ok(Err(refused("cant_update_message"))),
            Err(Failure(404, _)) => Ok(Err(refused("message_not_found"))),
            Err(failure) => Err(failure),
        }
    }

    async fn delete_message(&self, app: &AppRow, params: &Map<String, Value>) -> Api<Answer> {
        if !app.may("chat:write") {
            return Ok(Err(missing("chat:write")));
        }
        let (channel, id) = match self.app_message(app, params, "ts") {
            Ok(found) => found,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if channel.archived {
            return Ok(Err(refused("is_archived")));
        }
        let ts = string(params, "ts").unwrap_or_default();
        match self.delete(&app.user_id, &channel.id, id).await {
            Ok(()) => Ok(Ok(json!({ "channel": channel.id, "ts": ts }))),
            Err(Failure(403, _)) => Ok(Err(refused("cant_delete_message"))),
            Err(Failure(404, _)) => Ok(Err(refused("message_not_found"))),
            Err(failure) => Err(failure),
        }
    }

    fn app_react(&self, app: &AppRow, params: &Map<String, Value>, on: bool) -> Api<Answer> {
        if !app.may("reactions:write") {
            return Ok(Err(missing("reactions:write")));
        }
        let (channel, id) = match self.app_message(app, params, "timestamp") {
            Ok(found) => found,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if channel.archived {
            return Ok(Err(refused("is_archived")));
        }
        let Some(emoji) = string(params, "name").and_then(|name| emoji_named(&name)) else {
            return Ok(Err(refused("invalid_name")));
        };
        let mine = self.count(
            "SELECT COUNT(*) AS n FROM reactions WHERE message_id = ? AND emoji = ? AND user_id = ?",
            vec![id.into(), emoji.clone().into(), app.user_id.clone().into()],
        )?;
        if on && mine > 0 {
            return Ok(Err(refused("already_reacted")));
        }
        if !on && mine == 0 {
            return Ok(Err(refused("no_reaction")));
        }
        if on {
            let kinds = self.count(
                "SELECT COUNT(DISTINCT emoji) AS n FROM reactions WHERE message_id = ?",
                vec![id.into()],
            )?;
            let used = self.count(
                "SELECT COUNT(*) AS n FROM reactions WHERE message_id = ? AND emoji = ?",
                vec![id.into(), emoji.clone().into()],
            )?;
            if used == 0 && kinds >= MAX_REACTIONS as i64 {
                return Ok(Err(refused("too_many_reactions")));
            }
        }
        match self.react(&app.user_id, &channel.id, id, &emoji, on) {
            Ok(()) => Ok(Ok(json!({}))),
            Err(Failure(404, _)) => Ok(Err(refused("message_not_found"))),
            Err(Failure(403, _)) => Ok(Err(refused("not_in_channel"))),
            Err(failure) => Err(failure),
        }
    }

    fn conversations_list(&self, app: &AppRow, params: &Map<String, Value>) -> Api<Answer> {
        if !app.may("channels:read") {
            return Ok(Err(missing("channels:read")));
        }
        let types = string(params, "types").unwrap_or_else(|| "public_channel".to_string());
        let public = types.split(',').any(|kind| kind.trim() == "public_channel");
        let private = types
            .split(',')
            .any(|kind| kind.trim() == "private_channel");
        let skip_archived = flag(params, "exclude_archived");
        let mut channels: Vec<Channel> = self
            .visible_channels(&app.user_id)?
            .into_iter()
            .filter(|channel| match channel.kind {
                ChannelKind::Public => public,
                ChannelKind::Private => private,
                ChannelKind::Direct => false,
            })
            .filter(|channel| !(skip_archived && channel.archived))
            .collect();
        channels.sort_by(|a, b| a.name.cmp(&b.name));
        let (page, next) = page_of(channels, params);
        Ok(Ok(json!({
            "channels": page.iter().map(|channel| conversation(channel, &app.user_id)).collect::<Vec<_>>(),
            "response_metadata": { "next_cursor": next },
        })))
    }

    fn conversations_info(&self, app: &AppRow, params: &Map<String, Value>) -> Api<Answer> {
        if !app.may("channels:read") {
            return Ok(Err(missing("channels:read")));
        }
        Ok(self
            .app_channel(app, params)
            .map(|channel| json!({ "channel": conversation(&channel, &app.user_id) })))
    }

    fn conversations_members(&self, app: &AppRow, params: &Map<String, Value>) -> Api<Answer> {
        if !app.may("channels:read") {
            return Ok(Err(missing("channels:read")));
        }
        let channel = match self.app_channel(app, params) {
            Ok(channel) => channel,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let mut members: Vec<String> = match channel.kind {
            ChannelKind::Public => self
                .people()?
                .into_iter()
                .filter(|person| !person.removed && person.guest.is_none())
                .map(|person| person.user_id)
                .chain(channel.member_ids.iter().cloned())
                .collect(),
            _ => channel.member_ids.clone(),
        };
        members.sort();
        members.dedup();
        let (page, next) = page_of(members, params);
        Ok(Ok(json!({
            "members": page,
            "response_metadata": { "next_cursor": next },
        })))
    }

    fn conversations_history(&self, app: &AppRow, params: &Map<String, Value>) -> Api<Answer> {
        if !app.may("channels:history") {
            return Ok(Err(missing("channels:history")));
        }
        let channel = match self.app_channel(app, params) {
            Ok(channel) => channel,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let inclusive = flag(params, "inclusive");
        let latest = string(params, "latest").and_then(|ts| micros_of_ts(&ts));
        let oldest = string(params, "oldest").and_then(|ts| micros_of_ts(&ts));
        let limit = page_size(params);
        let before = string(params, "cursor")
            .and_then(|cursor| cursor.strip_prefix("before:")?.parse::<i64>().ok())
            .unwrap_or(i64::MAX);
        let (newest_ok, oldest_ok) = if inclusive { ("<=", ">=") } else { ("<", ">") };
        let mut messages: Vec<Message> = self
            .sql
            .exec(
                &format!(
                    "SELECT {MESSAGE_COLUMNS} FROM messages
                     WHERE channel_id = ? AND parent_id IS NULL AND id < ?
                       AND sent_at_ms * 1000 + id % 1000 {newest_ok} ?
                       AND sent_at_ms * 1000 + id % 1000 {oldest_ok} ?
                     ORDER BY id DESC LIMIT ?"
                ),
                vec![
                    channel.id.clone().into(),
                    before.into(),
                    latest.unwrap_or(i64::MAX / 4).into(),
                    oldest.unwrap_or(-1).into(),
                    (limit as i64 + 1).into(),
                ],
            )?
            .to_array()?;
        let more = messages.len() > limit;
        messages.truncate(limit);
        self.attach_extras(&mut messages)?;
        let next = if more {
            messages
                .last()
                .map(|message| format!("before:{}", message.id))
                .unwrap_or_default()
        } else {
            String::new()
        };
        Ok(Ok(json!({
            "messages": messages.iter().map(|message| self.slack_message(message, &app.user_id)).collect::<Vec<_>>(),
            "has_more": more,
            "response_metadata": { "next_cursor": next },
        })))
    }

    fn conversations_replies(&self, app: &AppRow, params: &Map<String, Value>) -> Api<Answer> {
        if !app.may("channels:history") {
            return Ok(Err(missing("channels:history")));
        }
        let (channel, id) = match self.app_message(app, params, "ts") {
            Ok(found) => found,
            Err(refusal) => return Ok(Err(refusal)),
        };
        // A reply's thread is its parent's.
        let parent: i64 = self
            .sql
            .exec(
                "SELECT COALESCE(parent_id, id) AS n FROM messages WHERE id = ?",
                vec![id.into()],
            )?
            .one::<Count>()?
            .n;
        let limit = page_size(params);
        let after = string(params, "cursor")
            .and_then(|cursor| cursor.strip_prefix("after:")?.parse::<i64>().ok())
            .unwrap_or(0);
        let mut messages: Vec<Message> = self
            .sql
            .exec(
                &format!(
                    "SELECT {MESSAGE_COLUMNS} FROM messages
                     WHERE channel_id = ? AND (id = ? OR parent_id = ?) AND id > ?
                     ORDER BY id LIMIT ?"
                ),
                vec![
                    channel.id.clone().into(),
                    parent.into(),
                    parent.into(),
                    after.into(),
                    (limit as i64 + 1).into(),
                ],
            )?
            .to_array()?;
        let more = messages.len() > limit;
        messages.truncate(limit);
        self.attach_extras(&mut messages)?;
        let next = match (more, messages.last()) {
            (true, Some(last)) => format!("after:{}", last.id),
            _ => String::new(),
        };
        Ok(Ok(json!({
            "messages": messages.iter().map(|message| self.slack_message(message, &app.user_id)).collect::<Vec<_>>(),
            "has_more": more,
            "response_metadata": { "next_cursor": next },
        })))
    }

    fn users_list(&self, app: &AppRow, params: &Map<String, Value>) -> Api<Answer> {
        if !app.may("users:read") {
            return Ok(Err(missing("users:read")));
        }
        let mut people = self.people_for(&app.user_id)?;
        people.sort_by(|a, b| a.user_id.cmp(&b.user_id));
        let (page, next) = page_of(people, params);
        Ok(Ok(json!({
            "members": page.iter().map(slack_user).collect::<Vec<_>>(),
            "response_metadata": { "next_cursor": next },
        })))
    }

    fn users_info(&self, app: &AppRow, params: &Map<String, Value>) -> Api<Answer> {
        if !app.may("users:read") {
            return Ok(Err(missing("users:read")));
        }
        let Some(user) = string(params, "user") else {
            return Ok(Err(refused("user_not_found")));
        };
        let hidden = self.externals_hidden_from(&app.user_id)?;
        Ok(match self.person(&user)? {
            Some(person) if !hidden.contains(&person.user_id) => {
                Ok(json!({ "user": slack_user(&person) }))
            }
            _ => Err(refused("user_not_found")),
        })
    }

    // --- Shared by calls and webhooks ---

    /// Posts `text` as `app_id`'s bot in a channel, and previews its links.
    async fn post_as_app(
        &self,
        app_id: &str,
        channel_id: &str,
        text: &str,
        parent_id: Option<i64>,
    ) -> Api<Option<Message>> {
        let posted = self.post(
            None,
            app_id,
            Posting {
                channel_id,
                body: text,
                image_ids: &[],
                file_ids: &[],
                client_id: None,
                parent_id,
                agent: None,
                sent_at_ms: None,
            },
        )?;
        let Some((channel, message)) = posted else {
            return Ok(None);
        };
        if let Err(Failure(_, error)) = self.add_previews(&channel, &message).await {
            console_error!("previewing an app's links: {error}");
        }
        Ok(Some(message))
    }

    /// The channel a call names, by id or `#name`, if the app's bot can see
    /// it.
    fn app_channel(&self, app: &AppRow, params: &Map<String, Value>) -> Answer2<Channel> {
        let Some(named) = string(params, "channel") else {
            return Err(refused("channel_not_found"));
        };
        let named = named.trim_start_matches('#');
        let id = match self.channel(named) {
            Ok(channel) => channel.id,
            Err(_) => self
                .visible_channels(&app.user_id)
                .ok()
                .and_then(|channels| {
                    channels.into_iter().find(|channel| {
                        channel.kind != ChannelKind::Direct && channel.name == named
                    })
                })
                .map(|channel| channel.id)
                .ok_or(refused("channel_not_found"))?,
        };
        self.visible_channel(&id, &app.user_id)
            .map_err(|_| refused("channel_not_found"))
    }

    /// The channel and message a call names by its `ts` (in `field`).
    fn app_message(
        &self,
        app: &AppRow,
        params: &Map<String, Value>,
        field: &str,
    ) -> Answer2<(Channel, i64)> {
        let channel = self.app_channel(app, params)?;
        let ts = string(params, field).ok_or(refused("message_not_found"))?;
        match self.message_at(&channel.id, &ts) {
            Ok(Some(id)) => Ok((channel, id)),
            _ => Err(refused("message_not_found")),
        }
    }

    /// The thread a `thread_ts` names: the message's own, or for a reply,
    /// its parent's, as Slack threads them.
    fn thread_at(&self, channel_id: &str, ts: &str) -> Api<Option<i64>> {
        let Some(id) = self.message_at(channel_id, ts)? else {
            return Ok(None);
        };
        Ok(Some(
            self.sql
                .exec(
                    "SELECT COALESCE(parent_id, id) AS n FROM messages WHERE id = ?",
                    vec![id.into()],
                )?
                .one::<Count>()?
                .n,
        ))
    }

    /// The message in a channel at Slack's `ts`, as [`ts_of`] makes them.
    fn message_at(&self, channel_id: &str, ts: &str) -> Api<Option<i64>> {
        if !ts
            .split_once('.')
            .is_some_and(|(_, fraction)| fraction.len() == 6)
        {
            return Ok(None);
        }
        let Some(micros) = micros_of_ts(ts) else {
            return Ok(None);
        };
        let sent_at_ms = micros.div_euclid(1000);
        #[derive(Deserialize)]
        struct IdOf {
            id: i64,
        }
        Ok(self
            .sql
            .exec(
                "SELECT id FROM messages
                 WHERE channel_id = ? AND sent_at_ms = ? AND id % 1000 = ?",
                vec![
                    channel_id.into(),
                    sent_at_ms.into(),
                    micros.rem_euclid(1000).into(),
                ],
            )?
            .to_array::<IdOf>()?
            .pop()
            .map(|row| row.id))
    }

    /// What a call or webhook from `author_id` says to post, as yaklet's
    /// text: `markdown_text` as it is, else what its blocks say (`text`
    /// being only their fallback, as in Slack), else `text`, then its
    /// attachments, with Slack's own markup turned into yaklet's.
    fn message_text(&self, params: &Map<String, Value>, author_id: &str) -> String {
        if let Some(markdown) =
            string(params, "markdown_text").filter(|text| !text.trim().is_empty())
        {
            return from_markdown(&cut(&markdown));
        }
        let mut parts: Vec<String> = blocks_text(params.get("blocks"));
        if parts.is_empty()
            && let Some(text) = string(params, "text").filter(|text| !text.trim().is_empty())
        {
            parts.push(text);
        }
        parts.extend(attachments_text(params.get("attachments")));
        // No more than could be posted, so a huge message costs no more.
        let text = cut(&parts.join("\n\n"));
        let people: HashMap<String, String> = self
            .people()
            .unwrap_or_default()
            .into_iter()
            .map(|person| (person.user_id, person.name))
            .collect();
        // Only channels it can see go by their names.
        let channels: HashMap<String, String> = self
            .visible_channels(author_id)
            .unwrap_or_default()
            .into_iter()
            .filter(|channel| channel.kind != ChannelKind::Direct)
            .map(|channel| (channel.id, channel.name))
            .collect();
        from_mrkdwn(&text, &people, &channels)
    }

    /// A message as Slack's API gives them.
    fn slack_message(&self, message: &Message, _reader: &str) -> Value {
        let mut value = json!({
            "type": "message",
            "user": message.author_id,
            "text": message.body,
            "ts": ts_of(message),
        });
        if self
            .person_row(&message.author_id)
            .ok()
            .flatten()
            .is_some_and(|row| row.app_by.is_some())
        {
            value["bot_id"] = json!(message.author_id);
            value["app_id"] = json!(message.author_id);
        }
        if let Some(parent_id) = message.parent_id {
            value["thread_ts"] = json!(self.ts_of_id(parent_id));
        }
        if let Some(replies) = &message.replies {
            value["thread_ts"] = json!(ts_of(message));
            value["reply_count"] = json!(replies.count);
            value["reply_users"] = json!(replies.user_ids);
        }
        if let Some(edited) = message.edited_at_ms {
            value["edited"] = json!({
                "user": message.author_id,
                "ts": format!("{}.{:06}", edited / 1000, (edited % 1000) * 1000),
            });
        }
        if !message.reactions.is_empty() {
            value["reactions"] = json!(
                message
                    .reactions
                    .iter()
                    .map(|reaction| json!({
                        "name": slack_name(&reaction.emoji),
                        "users": reaction.user_ids,
                        "count": reaction.user_ids.len(),
                    }))
                    .collect::<Vec<_>>()
            );
        }
        if !message.files.is_empty() {
            value["files"] = json!(
                message
                    .files
                    .iter()
                    .map(|file| json!({
                        "id": file.id,
                        "name": file.name,
                        "mimetype": file.content_type,
                        "size": file.size,
                    }))
                    .collect::<Vec<_>>()
            );
        }
        value
    }

    /// A message's `ts`, by its id.
    fn ts_of_id(&self, id: i64) -> Option<String> {
        #[derive(Deserialize)]
        struct Sent {
            sent_at_ms: i64,
        }
        self.sql
            .exec(
                "SELECT sent_at_ms FROM messages WHERE id = ?",
                vec![id.into()],
            )
            .ok()?
            .to_array::<Sent>()
            .ok()?
            .pop()
            .map(|row| ts_from(row.sent_at_ms, id))
    }

    /// Notes an app's use, now and then.
    fn used(&self, app_id: &str) {
        let now = now_ms();
        let _ = self.sql.exec(
            "UPDATE apps SET used_at_ms = ? WHERE user_id = ? AND COALESCE(used_at_ms, 0) < ?",
            vec![
                now.into(),
                app_id.into(),
                (now - USE_WRITTEN_EVERY_MS).into(),
            ],
        );
    }

    /// Whether `key` is past its limit: `burst` at once, then `per_second`.
    /// If it is, how many seconds to wait.
    fn limited(&self, key: &str, burst: f64, per_second: f64) -> Option<u32> {
        let now = now_ms() as f64 / 1000.0;
        let mut allowances = self.app_limits.borrow_mut();
        // Forgotten once full again, each by its own limits, so the map
        // stays small and nothing's forgotten early.
        allowances.retain(|_, allowance| !allowance.full(now));
        let allowance = allowances.entry(key.to_string()).or_insert(Allowance {
            left: burst,
            at: now,
            burst,
            per_second,
        });
        allowance.left =
            (allowance.left + (now - allowance.at) * allowance.per_second).min(allowance.burst);
        allowance.at = now;
        if allowance.left >= 1.0 {
            allowance.left -= 1.0;
            None
        } else {
            Some(
                ((1.0 - allowance.left) / allowance.per_second)
                    .ceil()
                    .max(1.0) as u32,
            )
        }
    }
}

type Answer2<T> = std::result::Result<T, Refused>;

/// What's left of an app's or webhook's allowance, and when it was
/// counted: `burst` at once, then `per_second`.
pub(super) struct Allowance {
    left: f64,
    at: f64,
    burst: f64,
    per_second: f64,
}

impl Allowance {
    /// Whether it would be full by `now`, as if it had never been used.
    fn full(&self, now: f64) -> bool {
        self.left + (now - self.at) * self.per_second >= self.burst
    }
}

/// The methods an app can call.
const METHODS: [&str; 13] = [
    "auth.test",
    "chat.postMessage",
    "chat.update",
    "chat.delete",
    "reactions.add",
    "reactions.remove",
    "conversations.list",
    "conversations.info",
    "conversations.members",
    "conversations.history",
    "conversations.replies",
    "users.list",
    "users.info",
];

/// Most characters of what an app sends that are read: more than a message
/// can hold, so nothing that could be posted is lost.
const MOST_READ_CHARS: usize = 2 * MAX_BODY_CHARS;

fn cut(text: &str) -> String {
    text.chars().take(MOST_READ_CHARS).collect()
}

/// Fails unless `caller` is an owner or admin, and not a guest.
fn managing(caller: &Identity) -> Api<()> {
    if caller.guest || !caller.role.unwrap_or_default().manages_people() {
        return fail(403, "Only owners and admins can add and change apps.");
    }
    Ok(())
}

fn tidy_about(about: &str) -> Api<String> {
    let about = visible(about).trim().to_string();
    if about.chars().count() > MAX_APP_ABOUT_CHARS {
        return fail(
            400,
            &format!("What it's for can be up to {MAX_APP_ABOUT_CHARS} characters."),
        );
    }
    Ok(about)
}

/// Scopes, each known and once, as JSON.
fn tidy_scopes(scopes: &[String]) -> Api<String> {
    let mut kept: Vec<&str> = Vec::new();
    for scope in scopes {
        if !is_app_scope(scope) {
            return fail(
                400,
                &format!("“{scope}” isn’t something an app can be allowed."),
            );
        }
        if !kept.contains(&scope.as_str()) {
            kept.push(scope);
        }
    }
    serde_json::to_string(&kept).map_err(|error| Failure(500, error.to_string()))
}

fn hash(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes()))
}

fn retry_after(seconds: u32) -> Result<Headers> {
    let headers = Headers::new();
    headers.set("Retry-After", &seconds.to_string())?;
    Ok(headers)
}

/// A message's Slack `ts`: when it was sent, in seconds with six decimals,
/// the last three of which are its id's, so two in one millisecond differ.
pub(super) fn ts_of(message: &Message) -> String {
    ts_from(message.sent_at_ms, message.id)
}

fn ts_from(sent_at_ms: i64, id: i64) -> String {
    format!(
        "{}.{:06}",
        sent_at_ms.div_euclid(1000),
        sent_at_ms.rem_euclid(1000) * 1000 + id.rem_euclid(1000)
    )
}

/// A `ts` as microseconds, as [`ts_from`] writes them: compared with
/// `sent_at_ms * 1000 + id % 1000`.
fn micros_of_ts(ts: &str) -> Option<i64> {
    let (seconds, fraction) = ts.split_once('.').unwrap_or((ts, "0"));
    let seconds: i64 = seconds.parse().ok()?;
    if !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut micros = 0;
    for digit in fraction.bytes().chain(std::iter::repeat(b'0')).take(6) {
        micros = micros * 10 + i64::from(digit - b'0');
    }
    (i128::from(seconds) * 1_000_000 + i128::from(micros))
        .try_into()
        .ok()
}

/// A call's or webhook's parameters: the query, then a JSON body, a form,
/// or a form's `payload` (as webhooks take it). `None` if the body can't
/// be read.
async fn read_params(req: &mut Request) -> Option<Map<String, Value>> {
    let mut params = Map::new();
    if let Ok(url) = req.url() {
        for (key, value) in url.query_pairs() {
            params.insert(key.into_owned(), Value::String(value.into_owned()));
        }
    }
    if req.method() != Method::Post {
        return Some(params);
    }
    let kind = req
        .headers()
        .get("Content-Type")
        .ok()
        .flatten()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let body = req.text().await.ok()?;
    if body.trim().is_empty() {
        return Some(params);
    }
    // JSON sent as a form, as curl's -d does without a Content-Type.
    if kind.starts_with("application/x-www-form-urlencoded") && !body.trim_start().starts_with('{')
    {
        // Read as a query, which a form is written as.
        let form = Url::parse(&format!("http://form/?{}", body.trim())).ok()?;
        let pairs: Vec<(String, String)> = form
            .query_pairs()
            .map(|(key, value)| (key.into_owned(), value.into_owned()))
            .collect();
        for (key, value) in pairs {
            if key == "payload" {
                let Ok(Value::Object(payload)) = serde_json::from_str::<Value>(&value) else {
                    return None;
                };
                params.extend(payload);
            } else if matches!(key.as_str(), "blocks" | "attachments") {
                params.insert(key, serde_json::from_str(&value).unwrap_or(Value::Null));
            } else {
                params.insert(key, Value::String(value));
            }
        }
        return Some(params);
    }
    match serde_json::from_str::<Value>(&body) {
        Ok(Value::Object(object)) => {
            params.extend(object);
            Some(params)
        }
        _ => None,
    }
}

/// A parameter as text: a string, or a number written out.
fn string(params: &Map<String, Value>, key: &str) -> Option<String> {
    match params.get(key)? {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn flag(params: &Map<String, Value>, key: &str) -> bool {
    match params.get(key) {
        Some(Value::Bool(on)) => *on,
        Some(Value::String(text)) => matches!(text.as_str(), "true" | "1"),
        Some(Value::Number(number)) => number.as_i64() == Some(1),
        _ => false,
    }
}

/// How many to give at once: `limit`, up to [`MOST_PER_PAGE`], 100 unless
/// said.
fn page_size(params: &Map<String, Value>) -> usize {
    string(params, "limit")
        .and_then(|limit| limit.parse::<usize>().ok())
        .filter(|limit| *limit > 0)
        .unwrap_or(100)
        .min(MOST_PER_PAGE)
}

/// A page of `items`, from the `cursor` (`at:<n>`), and the next cursor,
/// empty at the end.
fn page_of<T>(items: Vec<T>, params: &Map<String, Value>) -> (Vec<T>, String) {
    let from = string(params, "cursor")
        .and_then(|cursor| cursor.strip_prefix("at:")?.parse::<usize>().ok())
        .unwrap_or(0);
    let size = page_size(params);
    let total = items.len();
    let page: Vec<T> = items.into_iter().skip(from).take(size).collect();
    let end = from.saturating_add(size);
    let next = if end < total {
        format!("at:{end}")
    } else {
        String::new()
    };
    (page, next)
}

/// A channel as Slack's API gives them.
fn conversation(channel: &Channel, reader: &str) -> Value {
    json!({
        "id": channel.id,
        "name": channel.name,
        "is_channel": channel.kind == ChannelKind::Public,
        "is_group": channel.kind == ChannelKind::Private,
        "is_im": channel.kind == ChannelKind::Direct,
        "is_private": channel.kind != ChannelKind::Public,
        "is_archived": channel.archived,
        "is_general": channel.is_general(),
        "is_member": channel.visible_to(reader),
        "topic": { "value": channel.topic },
        "purpose": { "value": "" },
    })
}

/// A person as Slack's API gives them.
fn slack_user(person: &Person) -> Value {
    json!({
        "id": person.user_id,
        "name": person.name,
        "real_name": person.name,
        "deleted": person.removed,
        "is_bot": person.app.is_some() || person.agent.is_some(),
        "is_app_user": person.app.is_some(),
        "is_admin": person.role.manages_people(),
        "is_owner": person.role == Role::Owner,
        "is_restricted": person.guest.is_some(),
        "is_stranger": person.external.is_some(),
        "profile": {
            "real_name": person.name,
            "display_name": person.name,
            "title": person.bio,
        },
    })
}

/// What Slack's blocks say, as text: sections, headers, context and rich
/// text, each a paragraph.
fn blocks_text(blocks: Option<&Value>) -> Vec<String> {
    let Some(blocks) = blocks.and_then(Value::as_array) else {
        return Vec::new();
    };
    let text_of = |value: &Value| value["text"].as_str().map(str::to_string);
    blocks
        .iter()
        .take(50)
        .filter_map(|block| match block["type"].as_str() {
            Some("header") => text_of(&block["text"]).map(|text| format!("*{text}*")),
            Some("section") => {
                let mut lines: Vec<String> = text_of(&block["text"]).into_iter().collect();
                if let Some(fields) = block["fields"].as_array() {
                    lines.extend(fields.iter().filter_map(text_of));
                }
                (!lines.is_empty()).then(|| lines.join("\n"))
            }
            Some("context") => {
                let parts: Vec<String> = block["elements"]
                    .as_array()?
                    .iter()
                    .filter_map(text_of)
                    .collect();
                (!parts.is_empty()).then(|| parts.join(" · "))
            }
            Some("divider") => Some("———".to_string()),
            Some("image") => block["image_url"]
                .as_str()
                .map(|url| format!("<{url}|{}>", block["alt_text"].as_str().unwrap_or("image"))),
            Some("rich_text") => Some(rich_text(&block["elements"])),
            _ => None,
        })
        .filter(|text| !text.trim().is_empty())
        .collect()
}

/// Slack's rich text, as plain text.
fn rich_text(elements: &Value) -> String {
    let mut out = String::new();
    for element in elements.as_array().into_iter().flatten() {
        if let Some(text) = element["text"].as_str() {
            out.push_str(text);
        } else if let Some(url) = element["url"].as_str() {
            out.push_str(url);
        } else if element["elements"].is_array() {
            out.push_str(&rich_text(&element["elements"]));
            if element["type"].as_str() != Some("rich_text_section") {
                out.push('\n');
            }
        }
    }
    out
}

/// What Slack's older attachments say, as text: each its pretext, title,
/// text and fields.
fn attachments_text(attachments: Option<&Value>) -> Vec<String> {
    let Some(attachments) = attachments.and_then(Value::as_array) else {
        return Vec::new();
    };
    attachments
        .iter()
        .take(20)
        .filter_map(|attachment| {
            let mut lines: Vec<String> = Vec::new();
            if let Some(pretext) = attachment["pretext"].as_str() {
                lines.push(pretext.to_string());
            }
            match (
                attachment["title"].as_str(),
                attachment["title_link"].as_str(),
            ) {
                (Some(title), Some(link)) => lines.push(format!("*{title}* <{link}>")),
                (Some(title), None) => lines.push(format!("*{title}*")),
                _ => {}
            }
            if let Some(text) = attachment["text"].as_str() {
                lines.push(text.to_string());
            }
            for field in attachment["fields"].as_array().into_iter().flatten() {
                match (field["title"].as_str(), field["value"].as_str()) {
                    (Some(title), Some(value)) => lines.push(format!("*{title}:* {value}")),
                    (None, Some(value)) => lines.push(value.to_string()),
                    _ => {}
                }
            }
            if lines.is_empty() {
                attachment["fallback"].as_str().map(str::to_string)
            } else {
                Some(lines.join("\n"))
            }
        })
        .collect()
}

/// Slack's mrkdwn as yaklet's text, which is mrkdwn's own markup: its
/// `<…>` links, mentions and channels, and its `&amp;`, `&lt;` and `&gt;`.
/// A link with a label reads "label (address)", as yaklet shows links as
/// they're written.
fn from_mrkdwn(
    text: &str,
    people: &HashMap<String, String>,
    channels: &HashMap<String, String>,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        out.push_str(&unescape(&rest[..open]));
        let after = &rest[open + 1..];
        let Some(close) = after.find('>') else {
            out.push_str(&unescape(&rest[open..]));
            rest = "";
            break;
        };
        let inside = &after[..close];
        let (target, label) = match inside.split_once('|') {
            Some((target, label)) => (target, Some(unescape(label))),
            None => (inside, None),
        };
        let shown = if let Some(user) = target.strip_prefix('@') {
            match people.get(user) {
                Some(name) => format!("@{name}"),
                None => format!("@{}", label.unwrap_or_else(|| user.to_string())),
            }
        } else if let Some(channel) = target.strip_prefix('#') {
            match channels.get(channel) {
                Some(name) => format!("#{name}"),
                // Not one it can see: its label, or nothing of it.
                None => label.map(|label| format!("#{label}")).unwrap_or_default(),
            }
        } else if let Some(special) = target.strip_prefix('!') {
            // `<!here>` and the like: written as words, reaching nobody, as
            // nothing an app writes does.
            let word = special.split('^').next().unwrap_or(special);
            match word {
                "here" | "channel" | "everyone" => format!("@{word}"),
                _ => label.unwrap_or_default(),
            }
        } else {
            let target = unescape(target);
            match label {
                Some(label) if !label.is_empty() && label != target => {
                    format!("{label} ({target})")
                }
                _ => target,
            }
        };
        out.push_str(&shown);
        rest = &after[close + 1..];
    }
    out.push_str(&unescape(rest));
    out
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// Standard markdown as yaklet's text: `**bold**` and `~~struck~~` as
/// mrkdwn writes them.
fn from_markdown(text: &str) -> String {
    text.replace("**", "*").replace("~~", "~")
}

/// The emoji Slack's `name` stands for: an emoji itself, or one of the
/// names apps use most, with or without colons.
fn emoji_named(name: &str) -> Option<String> {
    let name = name.trim().trim_matches(':');
    if is_reaction(name) {
        return Some(name.to_string());
    }
    SLACK_EMOJI
        .iter()
        .find(|(slack, _)| *slack == name)
        .map(|(_, emoji)| emoji.to_string())
}

/// The name Slack would give `emoji`, if it's one of those, else the emoji.
fn slack_name(emoji: &str) -> String {
    SLACK_EMOJI
        .iter()
        .find(|(_, known)| *known == emoji)
        .map_or_else(|| emoji.to_string(), |(name, _)| name.to_string())
}

/// The reactions apps use most, by Slack's names.
const SLACK_EMOJI: [(&str, &str); 40] = [
    ("+1", "👍"),
    ("thumbsup", "👍"),
    ("-1", "👎"),
    ("thumbsdown", "👎"),
    ("white_check_mark", "✅"),
    ("heavy_check_mark", "✔️"),
    ("x", "❌"),
    ("warning", "⚠️"),
    ("rotating_light", "🚨"),
    ("eyes", "👀"),
    ("tada", "🎉"),
    ("rocket", "🚀"),
    ("fire", "🔥"),
    ("heart", "❤️"),
    ("smile", "😄"),
    ("joy", "😂"),
    ("thinking_face", "🤔"),
    ("pray", "🙏"),
    ("clap", "👏"),
    ("wave", "👋"),
    ("ok_hand", "👌"),
    ("100", "💯"),
    ("star", "⭐"),
    ("bulb", "💡"),
    ("bug", "🐛"),
    ("hourglass", "⌛"),
    ("hourglass_flowing_sand", "⏳"),
    ("construction", "🚧"),
    ("lock", "🔒"),
    ("bell", "🔔"),
    ("memo", "📝"),
    ("calendar", "📅"),
    ("chart_with_upwards_trend", "📈"),
    ("chart_with_downwards_trend", "📉"),
    ("red_circle", "🔴"),
    ("large_green_circle", "🟢"),
    ("large_yellow_circle", "🟡"),
    ("sparkles", "✨"),
    ("raised_hands", "🙌"),
    ("muscle", "💪"),
];

#[cfg(test)]
mod tests {
    use super::*;

    proptest::proptest! {
        #[test]
        fn fuzzed_timestamps_use_checked_microseconds(seconds: i64, part in 0i64..1_000_000, value: i64) {
            let expected = i64::try_from(i128::from(seconds) * 1_000_000 + i128::from(part)).ok();
            let ts = format!("{seconds}.{part:06}");
            proptest::prop_assert_eq!(micros_of_ts(&ts), expected);
            let rendered = ts_from(value.div_euclid(1000), value.rem_euclid(1000));
            proptest::prop_assert_eq!(micros_of_ts(&rendered), Some(value));
        }

        #[test]
        fn fuzzed_cursors_finish_or_advance(
            offset in proptest::prop_oneof![0usize..500, 0usize..=usize::MAX, proptest::strategy::Just(usize::MAX)],
            limit in 1usize..500,
            total in 0usize..400,
        ) {
            let params = json!({"cursor": format!("at:{offset}"), "limit": limit});
            let (page, next) = page_of((0..total).collect(), params.as_object().unwrap());
            let count = limit.min(MOST_PER_PAGE).min(total.saturating_sub(offset));
            proptest::prop_assert_eq!(page.len(), count);
            let end = offset + count;
            let expected = if end < total { format!("at:{end}") } else { String::new() };
            proptest::prop_assert_eq!(next, expected);
        }
    }

    #[test]
    fn slacks_markup_becomes_yaklets() {
        let people = HashMap::from([("u1".to_string(), "Ana Lopez".to_string())]);
        let channels = HashMap::from([("c1".to_string(), "deploys".to_string())]);
        assert_eq!(
            from_mrkdwn(
                "Hi <@u1>, see <#c1|old-name> and <https://a.example/x?a=1&amp;b=2|the build> &lt;3",
                &people,
                &channels
            ),
            "Hi @Ana Lopez, see #deploys and the build (https://a.example/x?a=1&b=2) <3"
        );
        assert_eq!(
            from_mrkdwn(
                "<https://a.example|https://a.example> <mailto:a@b.example|mail> <@u9|Bo>",
                &people,
                &channels
            ),
            "https://a.example mail (mailto:a@b.example) @Bo"
        );
        // A channel it can't see isn't named.
        assert_eq!(
            from_mrkdwn("<#secret> <#secret|guess>", &people, &channels),
            " #guess"
        );
        assert_eq!(from_mrkdwn("<!here> now", &people, &channels), "@here now");
        assert_eq!(from_mrkdwn("a < b", &people, &channels), "a < b");
        // Text that once crashed a rewrite of it, as it is.
        assert_eq!(
            from_mrkdwn("＠here Ω@hereȺ İ @Here", &people, &channels),
            "＠here Ω@hereȺ İ @Here"
        );
    }

    #[test]
    fn ts_finds_its_message_again() {
        assert_eq!(ts_from(1_700_000_000_123, 42), "1700000000.123042");
        assert_eq!(ts_from(1_700_000_000_123, 1042), "1700000000.123042");
        assert_eq!(
            micros_of_ts("1700000000.123042"),
            Some(1_700_000_000_123_042)
        );
        assert_eq!(micros_of_ts("1700000000"), Some(1_700_000_000_000_000));
        assert_eq!(micros_of_ts("nope"), None);
        assert_eq!(micros_of_ts("1.2"), Some(1_200_000));
        assert_eq!(micros_of_ts("1.1234567"), Some(1_123_456));
        assert_eq!(micros_of_ts("1.123456x"), None);
        assert_eq!(micros_of_ts("1.-00001"), None);
    }

    #[test]
    fn each_allowance_keeps_its_own_limits() {
        let tight = Allowance {
            left: 0.0,
            at: 0.0,
            burst: 5.0,
            per_second: 1.0,
        };
        let loose = Allowance {
            left: 20.0,
            at: 0.0,
            burst: 50.0,
            per_second: 50.0 / 60.0,
        };
        // A second on, neither is full: neither may be forgotten.
        assert!(!tight.full(1.0) && !loose.full(1.0));
        assert!(tight.full(5.0) && loose.full(36.0));
    }

    #[test]
    fn blocks_and_attachments_become_text() {
        let blocks: Value = serde_json::from_str(
            r#"[{"type":"header","text":{"type":"plain_text","text":"Deploy"}},
                {"type":"section","text":{"type":"mrkdwn","text":"Done"},"fields":[{"type":"mrkdwn","text":"*Env:* prod"}]},
                {"type":"divider"},
                {"type":"context","elements":[{"type":"mrkdwn","text":"by CI"}]}]"#,
        )
        .unwrap();
        assert_eq!(
            blocks_text(Some(&blocks)),
            ["*Deploy*", "Done\n*Env:* prod", "———", "by CI"]
        );
        let attachments: Value = serde_json::from_str(
            r#"[{"color":"danger","title":"Alert","title_link":"https://a.example","text":"CPU high","fields":[{"title":"Host","value":"web-1"}]}]"#,
        )
        .unwrap();
        assert_eq!(
            attachments_text(Some(&attachments)),
            ["*Alert* <https://a.example>\nCPU high\n*Host:* web-1"]
        );
    }

    #[test]
    fn reactions_by_slacks_names() {
        assert_eq!(emoji_named(":thumbsup:").as_deref(), Some("👍"));
        assert_eq!(emoji_named("rocket").as_deref(), Some("🚀"));
        assert_eq!(emoji_named("🎉").as_deref(), Some("🎉"));
        assert_eq!(emoji_named("not_an_emoji"), None);
        assert_eq!(slack_name("👍"), "+1");
    }

    #[test]
    fn scopes_are_known_and_kept_once() {
        assert_eq!(
            tidy_scopes(&["chat:write".into(), "chat:write".into()])
                .ok()
                .unwrap(),
            r#"["chat:write"]"#
        );
        assert!(tidy_scopes(&["admin".into()]).is_err());
    }
}

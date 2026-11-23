//! The yaklet server: one Cloudflare Worker and two kinds of Durable Object.
//!
//! - [`directory::Directory`]: a single object holding accounts, sessions,
//!   workspaces, members and invites. It serves most of the HTTP API.
//! - [`workspace::Workspace`]: one object per workspace, holding its channels,
//!   direct messages, messages and every open WebSocket.
//!
//! The Worker itself mostly routes. Before anything reaches a workspace it
//! asks the directory who is calling and whether they belong there. It also
//! moves shared images and other files in and out of R2 (see [`images`]).

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use worker::wasm_bindgen::JsValue;
use worker::*;
use yaklet_protocol::api::Role;
use yaklet_protocol::{FileInfo, ImageInfo, Person};

mod directory;
mod http;
mod hub;
mod images;
mod mail;
mod previews;
mod workspace;

/// Who is calling a workspace. The Worker gets this from the directory and
/// passes it on; the workspace trusts it because only the Worker and the
/// directory can reach a Durable Object.
#[derive(Clone, Serialize, Deserialize)]
struct Identity {
    user_id: String,
    name: String,
    /// Which of their sessions is calling: the start of a hash of its
    /// token, never the token. A workspace closes that session's sockets
    /// when it's signed out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    session: Option<String>,
    /// When that session runs out, in milliseconds since the Unix epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    expires_at_ms: Option<i64>,
    /// Their role in the workspace, which it keeps up to date with this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    role: Option<Role>,
    /// When they joined the workspace, as the directory has it: someone
    /// removed before then has been invited back since.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    joined_at_ms: Option<i64>,
    /// On a socket: the agents of theirs its app runs (see
    /// `ClientMsg::Host`), which are online while it's open.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    hosting: Vec<String>,
    /// A guest, who sees only the channels they're in.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    guest: bool,
}

/// What the directory tells a workspace about someone in it: who they are
/// and their role, and when they joined, if they've just joined.
#[derive(Serialize, Deserialize)]
struct PersonNews {
    #[serde(flatten)]
    person: Person,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    joined_at_ms: Option<i64>,
    /// For a guest just joined: the channels they were invited into.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    guest_channels: Vec<String>,
    /// And who invited them, whose channels those must be.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    guest_invited_by: Option<String>,
}

/// Someone the directory removed from a workspace, and when. A workspace
/// may hear of it late, even after they've been invited back, so it goes by
/// the times rather than the order it hears things in.
#[derive(Serialize, Deserialize)]
struct Removal {
    user_id: String,
    name: String,
    removed_at_ms: i64,
}

/// Direct messages and mentions someone hasn't read, which a workspace asks
/// the directory to email them about.
#[derive(Serialize, Deserialize)]
struct MissedNews {
    /// The workspace's id.
    workspace: String,
    user_id: String,
    missed: Vec<mail::Missed>,
    /// How many more there are, besides.
    more: usize,
}

/// Channels the directory asks a development workspace to start with.
#[derive(Serialize, Deserialize)]
struct DevSeed {
    private_channels: Vec<SeedChannel>,
}

#[derive(Serialize, Deserialize)]
struct SeedChannel {
    name: String,
    member_ids: Vec<String>,
}

/// An image the Worker has just stored in R2, for its workspace to record.
#[derive(Serialize, Deserialize)]
struct NewImage {
    channel_id: String,
    image: ImageInfo,
}

/// Any other file the Worker has just stored in R2, likewise, with the
/// image to show as a picture of it, if the uploader sent one.
#[derive(Serialize, Deserialize)]
struct NewFile {
    channel_id: String,
    file: FileInfo,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    preview_id: Option<String>,
}

/// An upload the Worker is about to store, for its workspace to allow
/// first: the channel it's for and its size in bytes.
#[derive(Serialize, Deserialize)]
struct UploadCheck {
    channel_id: String,
    size: u64,
}

/// Whether this server runs under `wrangler dev` with `DEV_TOOLS=true`, as
/// `script/dev` starts it. Turns on signing in without a code and logging
/// every socket message.
fn dev_tools(env: &Env) -> bool {
    env.var("DEV_TOOLS")
        .is_ok_and(|value| value.to_string() == "true")
}

#[event(fetch, respond_with_errors)]
async fn fetch(req: Request, env: Env, _ctx: Context) -> Result<Response> {
    let path = req.path();
    let segments: Vec<&str> = path.trim_matches('/').split('/').collect();
    let directory = env.durable_object("DIRECTORY")?.get_by_name("directory")?;

    match segments.as_slice() {
        [""] => Response::ok("yaklet server is running"),
        // Reserved for calls between the Worker and its Durable Objects.
        ["internal", ..] => Response::error("not found", 404),
        // An app's incoming webhook, as Slack's are: a secret address that
        // posts to one channel.
        ["hooks", workspace, hook, secret] if plain(workspace) && plain(hook) => {
            hook_call(req, &env, workspace, hook, secret).await
        }
        // yaklet's API for apps, shaped as Slack's Web API: a method, and a
        // bot token that says which workspace.
        ["api", method] => bot_call(req, &env, method).await,
        // A Connect hub, where this server is one (docs/connect.md): a new
        // share, or one share's calls, each share its own object.
        ["connect", "shares"] if req.method() == Method::Post && hub_on(&env) => {
            new_share(req, &env).await
        }
        ["connect", "shares", share, rest @ ..]
            if hub_on(&env) && plain(share) && rest.first() != Some(&"create") =>
        {
            env.durable_object("HUB")?
                .get_by_name(share)?
                .fetch_with_request(req)
                .await
        }
        ["workspaces", workspace, rest @ ..]
            if !plain(workspace) || !rest.iter().all(|s| plain(s)) =>
        {
            Response::error("not found", 404)
        }
        ["workspaces", workspace, "images", rest @ ..] => {
            images::handle(req, &env, &directory, workspace, rest, images::Kind::Image).await
        }
        ["workspaces", workspace, "files", rest @ ..] => {
            images::handle(req, &env, &directory, workspace, rest, images::Kind::File).await
        }
        ["workspaces", workspace, "pictures", rest @ ..] => {
            images::handle(
                req,
                &env,
                &directory,
                workspace,
                rest,
                images::Kind::Picture,
            )
            .await
        }
        // An agent's model calls, with a model token rather than a session:
        // the workspace's object checks the token itself.
        ["workspaces", workspace, "models", "v1", rest @ ..] => {
            models_call(req, &env, workspace, rest).await
        }
        ["workspaces", workspace, rest @ ..]
            if matches!(
                rest.first(),
                Some(
                    &"apps"
                        | &"ws"
                        | &"channels"
                        | &"dms"
                        | &"agents"
                        | &"vault"
                        | &"sites"
                        | &"models"
                        | &"web"
                        | &"balances"
                        | &"ai"
                        | &"shares"
                        | &"profile"
                        | &"status"
                        | &"export"
                )
            ) =>
        {
            to_workspace(req, &env, &directory, workspace, rest).await
        }
        _ => directory.fetch_with_request(req).await,
    }
}

/// Only ids and route names in a workspace path; anything else could steer
/// the request.
fn plain(segment: &str) -> bool {
    !segment.is_empty()
        && segment
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Checks with the directory that the caller belongs to `workspace`, then
/// hands the request to that workspace's object with the caller's identity.
async fn to_workspace(
    mut req: Request,
    env: &Env,
    directory: &Stub,
    workspace: &str,
    rest: &[&str],
) -> Result<Response> {
    let caller = match authorize(&req, directory, workspace).await? {
        Ok(caller) => caller,
        Err(refusal) => return Ok(refusal),
    };
    let path = rest.join("/");
    let body = if req.headers().get("Upgrade")?.as_deref() == Some("websocket") {
        Body::WebSocket
    } else if req.method() == Method::Get {
        Body::Empty
    } else {
        // Capped here too, so the Worker never holds a huge body either.
        match http::read_body(&mut req).await {
            Ok(bytes) => Body::Json(String::from_utf8_lossy(&bytes).into_owned()),
            Err(failure) => return http::failure_response(failure),
        }
    };
    call_workspace(env, workspace, &caller, req.method(), &path, body).await
}

/// The most a model call's body can be: a long conversation, with what its
/// tools said.
pub(crate) const MAX_MODEL_CALL_BYTES: usize = 4 * 1024 * 1024;

/// What a model token starts with, so it's known for what it is if it's
/// pasted somewhere.
pub(crate) const MODEL_TOKEN_PREFIX: &str = "ykm_";

/// The key a development server without a `VAULT_KEY` seals and signs
/// with.
pub(crate) const DEVELOPMENT_VAULT_KEY: &str = "yaklet development vault";

/// A model token's signature, for `workspace` and its random part: the
/// start of an HMAC-SHA256 with a key made from the server's `VAULT_KEY`.
/// So the Worker can turn away a token that isn't one of this workspace's
/// without bothering its object. `None` without a key.
pub(crate) fn model_token_signature(env: &Env, workspace: &str, random: &str) -> Option<String> {
    token_signature(env, "yaklet model tokens", workspace, random)
}

/// A token's signature: the start of an HMAC-SHA256 of `about.random`, with
/// a key made from the server's `VAULT_KEY` and `label`, so each kind of
/// token is signed apart. `None` without a key.
pub(crate) fn token_signature(env: &Env, label: &str, about: &str, random: &str) -> Option<String> {
    let secret = match env.secret("VAULT_KEY") {
        Ok(secret) => secret.to_string(),
        Err(_) if dev_tools(env) => DEVELOPMENT_VAULT_KEY.to_string(),
        Err(_) => return None,
    };
    let key = Sha256::new()
        .chain_update(label.as_bytes())
        .chain_update(b"\0")
        .chain_update(secret.as_bytes())
        .finalize();
    let mac = hmac_sha256(&key, format!("{about}.{random}").as_bytes());
    Some(http::hex(&mac[..16]))
}

/// HMAC-SHA256 (RFC 2104), for a key of at most 64 bytes.
pub(crate) fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut block = [0u8; 64];
    block[..key.len().min(64)].copy_from_slice(&key[..key.len().min(64)]);
    let inner = Sha256::new()
        .chain_update(block.map(|byte| byte ^ 0x36))
        .chain_update(message)
        .finalize();
    Sha256::new()
        .chain_update(block.map(|byte| byte ^ 0x5c))
        .chain_update(inner)
        .finalize()
        .into()
}

/// Whether two strings are the same, taking as long whatever they hold.
pub(crate) fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |differ, (x, y)| differ | (x ^ y))
            == 0
}

/// Hands an agent's model call, `/models/v1/{rest}`, to the workspace's
/// object, with its token, which the object checks: there's no session to
/// ask the directory about. A token not signed for this workspace is turned
/// away here, before its body is read or its object woken. Its answer,
/// streamed as it comes.
async fn models_call(
    mut req: Request,
    env: &Env,
    workspace: &str,
    rest: &[&str],
) -> Result<Response> {
    let auth = req.headers().get("Authorization")?;
    let signed = auth
        .as_deref()
        .and_then(|auth| auth.strip_prefix("Bearer "))
        .and_then(|token| token.strip_prefix(MODEL_TOKEN_PREFIX))
        .and_then(|token| token.split_once('_'))
        .is_some_and(|(random, signature)| {
            model_token_signature(env, workspace, random)
                .is_some_and(|expected| same(&expected, signature))
        });
    if !signed {
        let body = serde_json::json!({
            "error": { "message": "That model token doesn’t work here.", "type": "yaklet", "code": 401 }
        });
        return Ok(Response::from_json(&body)?.with_status(401));
    }
    let url = format!("https://workspace/internal/models/{}", rest.join("/"));
    let headers = Headers::new();
    if let Some(auth) = auth {
        headers.set("Authorization", &auth)?;
    }
    let mut init = RequestInit::new();
    init.with_method(req.method());
    if req.method() == Method::Post {
        let bytes = match http::read_body_up_to(&mut req, MAX_MODEL_CALL_BYTES).await {
            Ok(bytes) => bytes,
            Err(failure) => return http::failure_response(failure),
        };
        headers.set("Content-Type", "application/json")?;
        init.with_body(Some(js_sys::Uint8Array::from(bytes.as_slice()).into()));
    }
    init.with_headers(headers);
    env.durable_object("WORKSPACE")?
        .get_by_name(workspace)?
        .fetch_with_request(Request::new_with_init(&url, &init)?)
        .await
}

/// Whether this server is a Connect hub: its `CONNECT_HUB` is "on".
fn hub_on(env: &Env) -> bool {
    env.var("CONNECT_HUB")
        .is_ok_and(|value| value.to_string().trim() == "on")
}

/// Makes a share at this hub, in a new object of its own.
async fn new_share(mut req: Request, env: &Env) -> Result<Response> {
    let bytes = match http::read_body(&mut req).await {
        Ok(bytes) => bytes,
        Err(failure) => return http::failure_response(failure),
    };
    let share = http::random_hex(12)?;
    let headers = Headers::new();
    headers.set("Content-Type", "application/json")?;
    let mut init = RequestInit::new();
    init.with_method(Method::Post)
        .with_headers(headers)
        .with_body(Some(js_sys::Uint8Array::from(bytes.as_slice()).into()));
    env.durable_object("HUB")?
        .get_by_name(&share)?
        .fetch_with_request(Request::new_with_init(
            &format!("https://hub/connect/shares/{share}/create"),
            &init,
        )?)
        .await
}

/// The most an app's call or a webhook's message can be.
pub(crate) const MAX_APP_CALL_BYTES: usize = 1024 * 1024;

/// What an app's bot token starts with, and what an incoming webhook's
/// secret is signed for.
pub(crate) const BOT_TOKEN_PREFIX: &str = "ykb_";
pub(crate) const BOT_TOKENS: &str = "yaklet bot tokens";
pub(crate) const WEBHOOKS: &str = "yaklet incoming webhooks";

/// Slack's answer when something's wrong with a call, with its status: 200
/// for most, as Slack's own clients expect.
fn api_refusal(status: u16, error: &str) -> Result<Response> {
    Ok(
        Response::from_json(&serde_json::json!({ "ok": false, "error": error }))?
            .with_status(status),
    )
}

/// Hands a webhook's message to its workspace's object, which checks its
/// secret against the one it keeps: one not signed for this workspace and
/// hook is turned away here, before its object wakes.
async fn hook_call(
    mut req: Request,
    env: &Env,
    workspace: &str,
    hook: &str,
    secret: &str,
) -> Result<Response> {
    if req.method() != Method::Post {
        return api_refusal(405, "invalid_method");
    }
    let signed = secret.split_once('_').is_some_and(|(random, signature)| {
        token_signature(env, WEBHOOKS, &format!("{workspace}.{hook}"), random)
            .is_some_and(|expected| same(&expected, signature))
    });
    if !signed {
        return Response::error("invalid_token", 403);
    }
    let query = req.url()?.query().map(str::to_string);
    forward_app_call(
        &mut req,
        env,
        workspace,
        &format!("hook/{hook}"),
        query,
        &[("X-Hook-Secret", secret)],
    )
    .await
}

/// Hands an app's API call to the workspace its token is for, which checks
/// the token against the one it keeps. A token not signed by this server
/// is turned away here.
async fn bot_call(mut req: Request, env: &Env, method: &str) -> Result<Response> {
    if !method
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.')
        || method.len() > 64
    {
        return api_refusal(404, "unknown_method");
    }
    // Only in the header, as Slack prefers: never in a form or the query,
    // where it would end up in logs.
    let auth = req.headers().get("Authorization")?;
    let Some(token) = auth
        .as_deref()
        .and_then(|auth| auth.strip_prefix("Bearer "))
        .map(str::trim)
    else {
        return api_refusal(200, "not_authed");
    };
    let Some(workspace) = bot_token_workspace(env, token) else {
        return api_refusal(200, "invalid_auth");
    };
    let query = req.url()?.query().map(str::to_string);
    forward_app_call(
        &mut req,
        env,
        &workspace,
        &format!("api/{method}"),
        query,
        &[("Authorization", &format!("Bearer {token}"))],
    )
    .await
}

/// The workspace a bot token is for, if this server signed it:
/// `ykb_<workspace>_<random>_<signature>`.
pub(crate) fn bot_token_workspace(env: &Env, token: &str) -> Option<String> {
    let rest = token.strip_prefix(BOT_TOKEN_PREFIX)?;
    let (rest, signature) = rest.rsplit_once('_')?;
    let (workspace, random) = rest.rsplit_once('_')?;
    if !plain(workspace) || random.is_empty() {
        return None;
    }
    let expected = token_signature(env, BOT_TOKENS, workspace, random)?;
    same(&expected, signature).then(|| workspace.to_string())
}

/// Passes an app's call or webhook on to `workspace`'s object at
/// `internal/{path}`, with its body, kind, query and `headers`.
async fn forward_app_call(
    req: &mut Request,
    env: &Env,
    workspace: &str,
    path: &str,
    query: Option<String>,
    headers: &[(&str, &str)],
) -> Result<Response> {
    let forwarded = Headers::new();
    for (name, value) in headers {
        forwarded.set(name, value)?;
    }
    if let Some(kind) = req.headers().get("Content-Type")? {
        forwarded.set("Content-Type", &kind)?;
    }
    let mut init = RequestInit::new();
    init.with_method(req.method());
    if req.method() == Method::Post {
        let bytes = match http::read_body_up_to(req, MAX_APP_CALL_BYTES).await {
            Ok(bytes) => bytes,
            Err(_) => return api_refusal(413, "request_too_large"),
        };
        init.with_body(Some(js_sys::Uint8Array::from(bytes.as_slice()).into()));
    }
    init.with_headers(forwarded);
    let url = match query {
        Some(query) => format!("https://workspace/internal/{path}?{query}"),
        None => format!("https://workspace/internal/{path}"),
    };
    env.durable_object("WORKSPACE")?
        .get_by_name(workspace)?
        .fetch_with_request(Request::new_with_init(&url, &init)?)
        .await
}

/// Asks the directory who is calling and whether they belong to `workspace`.
/// When they don't, `Err` holds the directory's answer to pass back as it is.
async fn authorize(
    req: &Request,
    directory: &Stub,
    workspace: &str,
) -> Result<std::result::Result<Identity, Response>> {
    let mut check = Request::new_with_init(
        &format!("https://directory/internal/authorize/{workspace}"),
        RequestInit::new().with_headers(req.headers().clone()),
    )?;
    // Without this the directory would treat the check as an upgrade.
    check.headers_mut()?.delete("Upgrade")?;
    let mut verdict = directory.fetch_with_request(check).await?;
    if verdict.status_code() != 200 {
        return Ok(Err(verdict));
    }
    Ok(Ok(verdict.json().await?))
}

/// What to send a workspace's object along with a request.
enum Body {
    Empty,
    Json(String),
    WebSocket,
}

/// Calls `path` on `workspace`'s object as `caller`.
async fn call_workspace(
    env: &Env,
    workspace: &str,
    caller: &Identity,
    method: Method,
    path: &str,
    body: Body,
) -> Result<Response> {
    let mut url = Url::parse_with_params(
        &format!("https://workspace/{path}"),
        [("user_id", &caller.user_id), ("name", &caller.name)],
    )?;
    if let Some(session) = &caller.session {
        url.query_pairs_mut().append_pair("session", session);
    }
    if let Some(expires) = caller.expires_at_ms {
        url.query_pairs_mut()
            .append_pair("expires_at_ms", &expires.to_string());
    }
    if let Some(role) = caller.role {
        url.query_pairs_mut().append_pair("role", role.as_str());
    }
    if let Some(joined) = caller.joined_at_ms {
        url.query_pairs_mut()
            .append_pair("joined_at_ms", &joined.to_string());
    }
    if caller.guest {
        url.query_pairs_mut().append_pair("guest", "true");
    }
    let headers = Headers::new();
    let mut init = RequestInit::new();
    init.with_method(method);
    match body {
        Body::Empty => {}
        Body::Json(json) => {
            headers.set("Content-Type", "application/json")?;
            init.with_body(Some(JsValue::from_str(&json)));
        }
        Body::WebSocket => headers.set("Upgrade", "websocket")?,
    }
    init.with_headers(headers);

    env.durable_object("WORKSPACE")?
        .get_by_name(workspace)?
        .fetch_with_request(Request::new_with_init(url.as_str(), &init)?)
        .await
}

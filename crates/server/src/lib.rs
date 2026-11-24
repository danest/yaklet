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
        // A page's file, by the address `open` signed (workspace/pages.rs).
        ["p", token, rest @ ..] => serve_page(&req, &env, token, rest).await,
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
        ["connect", "shares", ..] if hub_on(&env) => hub::call(req, &env, false).await,
        ["workspaces", workspace, rest @ ..]
            if !plain(workspace) || !rest.iter().all(|s| plain(s)) =>
        {
            Response::error("not found", 404)
        }
        ["workspaces", workspace, "pages", page, "open"] => {
            open_page(&req, &env, &directory, workspace, page).await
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
                        | &"pages"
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
pub(crate) fn plain(segment: &str) -> bool {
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
    // A page's files, made or changed, are bigger than other requests.
    let most = match rest {
        ["channels", _, "pages"] | ["pages", _] => yaklet_protocol::pages::MAX_PAGE_REQUEST_BYTES,
        _ => http::MAX_BODY_BYTES,
    };
    let body = if req.headers().get("Upgrade")?.as_deref() == Some("websocket") {
        Body::WebSocket
    } else if req.method() == Method::Get {
        Body::Empty
    } else {
        // Capped here too, so the Worker never holds a huge body either.
        match http::read_body_up_to(&mut req, most).await {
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

/// What page addresses are signed for, apart from every other token.
const PAGE_ADDRESSES: &str = "yaklet pages";

/// An address that shows `page` of `workspace` at `version` until
/// `expires_at_ms`, without signing in: its parts, then their signature.
fn page_token(
    env: &Env,
    workspace: &str,
    page: &str,
    version: u32,
    expires_at_ms: i64,
) -> Option<String> {
    let about = format!("{workspace}.{page}.{version}");
    let signature = token_signature(env, PAGE_ADDRESSES, &about, &expires_at_ms.to_string())?;
    Some(format!("{about}.{expires_at_ms}.{signature}"))
}

/// A page address's parts: its workspace, page, version, when it runs out,
/// and its signature, if it has their shape.
fn page_token_parts(token: &str) -> Option<(&str, &str, u32, i64, &str)> {
    let mut parts = token.split('.');
    let (workspace, page, version, expires, signature) = (
        parts.next()?,
        parts.next()?,
        parts.next()?,
        parts.next()?,
        parts.next()?,
    );
    if parts.next().is_some() || !plain(workspace) || !plain(page) || !plain(signature) {
        return None;
    }
    if !version.bytes().all(|b| b.is_ascii_digit()) || !expires.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some((
        workspace,
        page,
        version.parse().ok()?,
        expires.parse().ok()?,
        signature,
    ))
}

/// The page a signed address shows, if it's signed by this server and
/// hasn't run out: its workspace, page and version.
fn read_page_token<'a>(env: &Env, token: &'a str, now: i64) -> Option<(&'a str, &'a str, u32)> {
    let (workspace, page, version, expires, signature) = page_token_parts(token)?;
    if expires < now {
        return None;
    }
    let expected = token_signature(
        env,
        PAGE_ADDRESSES,
        &format!("{workspace}.{page}.{version}"),
        &expires.to_string(),
    )?;
    same(&expected, signature).then_some((workspace, page, version))
}

/// An address to see a page by, for someone who sees it: its workspace
/// says which version, and this signs it.
async fn open_page(
    req: &Request,
    env: &Env,
    directory: &Stub,
    workspace: &str,
    page: &str,
) -> Result<Response> {
    if !plain(workspace) || !plain(page) {
        return Response::error("not found", 404);
    }
    if !matches!(req.method(), Method::Get | Method::Post) {
        return http::failure_response(http::Failure(405, "Not that way.".to_string()));
    }
    let caller = match authorize(req, directory, workspace).await? {
        Ok(caller) => caller,
        Err(refusal) => return Ok(refusal),
    };
    let mut answer = call_workspace(
        env,
        workspace,
        &caller,
        Method::Get,
        &format!("pages/{page}/open"),
        Body::Empty,
    )
    .await?;
    if answer.status_code() != 200 {
        return Ok(answer);
    }
    #[derive(Deserialize)]
    struct Opened {
        version: u32,
    }
    let opened: Opened = answer.json().await?;
    let expires_at_ms = http::now_ms() + yaklet_protocol::pages::PAGE_OPEN_MS;
    let Some(token) = page_token(env, workspace, page, opened.version, expires_at_ms) else {
        return http::failure_response(http::Failure(
            503,
            "This server has no VAULT_KEY to sign pages' addresses with.".to_string(),
        ));
    };
    Response::from_json(&yaklet_protocol::pages::PageOpen {
        url: format!("/p/{token}/"),
        version: opened.version,
        expires_at_ms,
    })
}

/// A page's file, by an address [`open_page`] signed: sandboxed, so its
/// code runs on no site's origin, reaching nobody's session, cookies or
/// storage, even opened on its own; and never saying where it came from.
async fn serve_page(req: &Request, env: &Env, token: &str, rest: &[&str]) -> Result<Response> {
    let headers = Headers::new();
    headers.set(
        "Content-Security-Policy",
        "sandbox allow-scripts allow-forms allow-popups allow-popups-to-escape-sandbox \
         allow-modals allow-downloads; frame-ancestors 'self'",
    )?;
    headers.set("X-Content-Type-Options", "nosniff")?;
    headers.set("Referrer-Policy", "no-referrer")?;
    headers.set(
        "Permissions-Policy",
        "camera=(), microphone=(), geolocation=(), payment=(), usb=(), serial=(), hid=()",
    )?;
    headers.set("Cache-Control", "private, max-age=300")?;
    let refuse = |status: u16, said: &str| -> Result<Response> {
        headers.set("Content-Type", "text/plain; charset=utf-8")?;
        Ok(Response::error(said, status)?.with_headers(headers.clone()))
    };
    if !matches!(req.method(), Method::Get | Method::Head) {
        return refuse(405, "Not that way.");
    }
    let Some((workspace, page, version)) = read_page_token(env, token, http::now_ms()) else {
        return refuse(404, "That page's address has run out, or isn't one.");
    };
    let path = rest.join("/");
    let mut init = RequestInit::new();
    init.with_method(Method::Post);
    let body = serde_json::json!({ "page": page, "version": version, "path": path });
    init.with_body(Some(JsValue::from_str(&body.to_string())));
    let answer = env
        .durable_object("WORKSPACE")?
        .get_by_name(workspace)?
        .fetch_with_request(Request::new_with_init(
            "https://workspace/internal/pages/serve",
            &init,
        )?)
        .await?;
    if answer.status_code() != 200 {
        return refuse(404, "That page has no file there.");
    }
    let kind = answer
        .headers()
        .get("Content-Type")?
        .unwrap_or_else(|| "application/octet-stream".to_string());
    headers.set("Content-Type", &kind)?;
    Ok(answer.with_headers(headers))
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
pub(crate) fn hub_on(env: &Env) -> bool {
    env.var("CONNECT_HUB")
        .is_ok_and(|value| value.to_string().trim() == "on")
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_addresses_have_their_shape() {
        assert_eq!(
            page_token_parts("ws_1.0a1b.3.1800000000000.deadbeef"),
            Some(("ws_1", "0a1b", 3, 1_800_000_000_000, "deadbeef"))
        );
        for token in [
            "",
            "a.b.c.d",
            "a.b.1.2.sig.extra",
            "a.b.-1.2.sig",
            "a.b.1.-2.sig",
            "a/b.c.1.2.sig",
            "a.b.1.2.",
            "a.b.99999999999.2.sig",
            "a.b.+1.2.sig",
        ] {
            assert_eq!(page_token_parts(token), None, "{token:?}");
        }
    }

    proptest::proptest! {
        // Whatever an address says, reading its parts never panics, and
        // what's read is plain enough to route by.
        #[test]
        fn fuzzed_page_addresses_are_read_safely(token in "\\PC{0,80}") {
            if let Some((workspace, page, _, _, signature)) = page_token_parts(&token) {
                proptest::prop_assert!(plain(workspace) && plain(page) && plain(signature));
            }
        }

        #[test]
        fn page_addresses_read_back(
            workspace in "[A-Za-z0-9_-]{1,20}",
            page in "[0-9a-f]{16}",
            version in 1u32..100_000,
            expires in 0i64..4_000_000_000_000,
            signature in "[0-9a-f]{32}",
        ) {
            let token = format!("{workspace}.{page}.{version}.{expires}.{signature}");
            proptest::prop_assert_eq!(
                page_token_parts(&token),
                Some((workspace.as_str(), page.as_str(), version, expires, signature.as_str()))
            );
        }
    }
}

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

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use worker::wasm_bindgen::JsValue;
use worker::*;
use yaklet_protocol::api::Role;
use yaklet_protocol::{FileInfo, ImageInfo, Person};

use workspace::pages::{Kept, PublishedPointer};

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
pub(crate) fn dev_tools(env: &Env) -> bool {
    env.var("DEV_TOOLS")
        .is_ok_and(|value| value.to_string() == "true")
}

#[event(fetch)]
async fn fetch(req: Request, env: Env, _ctx: Context) -> Result<Response> {
    let response = if env.durable_object("PUSH_DEVICE").is_ok() {
        match workspace::push::relay::route(req, env).await {
            Ok(res) => res,
            Err(error) => http::failure_response(error)?,
        }
    } else {
        match route(req, env).await {
            Ok(response) => response,
            Err(error) => {
                console_error!("request failed: {error}");
                Response::error("Internal server error", 500)?
            }
        }
    };
    // Account data, session replies, invitations and errors are private.
    // Downloads and sandboxed pages set their own caching rules.
    if response.status_code() == 101 || response.headers().has("Cache-Control")? {
        return Ok(response);
    }
    let headers = response.headers().clone();
    headers.set("Cache-Control", "private, no-store")?;
    headers.set("X-Content-Type-Options", "nosniff")?;
    Ok(response.with_headers(headers))
}

async fn route(req: Request, env: Env) -> Result<Response> {
    let path = req.path();
    let segments: Vec<&str> = path.trim_matches('/').split('/').collect();
    let directory = env.durable_object("DIRECTORY")?.get_by_name("directory")?;

    match segments.as_slice() {
        [""] => Response::ok("yaklet server is running"),
        // Reserved for calls between the Worker and its Durable Objects.
        ["internal", ..] => Response::error("not found", 404),
        // A page's file, by the address `open` signed (workspace/pages.rs).
        ["p", token, rest @ ..] => serve_page(&req, &env, token, rest).await,
        // A published page's file, by its public address.
        ["s", publish_id, rest @ ..] => serve_published(&req, &env, publish_id, rest).await,
        // Signed integration events are delivered to just the configured workspace.
        [
            "events",
            workspace,
            kind @ ("stripe" | "tickets" | "workflows"),
        ] if plain(workspace) && req.method() == Method::Post => {
            let mut req = req;
            if !env
                .var(if *kind == "workflows" {
                    "WORKFLOW_WORKSPACE"
                } else {
                    "SUPPORT_WORKSPACE"
                })
                .is_ok_and(|id| id.to_string() == *workspace)
            {
                return Response::error("not found", 404);
            }
            let header = if *kind == "stripe" {
                "Stripe-Signature"
            } else {
                "Yaklet-Signature"
            };
            let signature = req.headers().get(header)?.unwrap_or_default();
            forward_app_call(
                &mut req,
                &env,
                workspace,
                kind,
                None,
                &[(header, &signature)],
            )
            .await
        }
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
        ["workspaces", workspace, "pages", page, "publish"] => {
            publish_page(&req, &env, &directory, workspace, page).await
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
                        | &"knowledge"
                        | &"support"
                        | &"inbox"
                        | &"library"
                        | &"schedule"
                        | &"migration"
                        | &"push"
                        | &"calls"
                        | &"checklist"
                        | &"emoji"
                        | &"usage"
                        | &"workflows"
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
        #[serde(default)]
        published: Option<String>,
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
        url: format!("{}/p/{token}/", pages_origin(env).unwrap_or_default()),
        version: opened.version,
        expires_at_ms,
        published_url: opened
            .published
            .map(|publish_id| published_url(env, req, &publish_id)),
    })
}

/// The client a page loads to reach its data and channel through the app
/// showing it (`.yaklet/page.js`).
const PAGE_CLIENT: &str = include_str!("page_client.js");

/// Where pages are served from, if not from wherever they're asked for:
/// `PAGES_URL`, a site of their own (a second domain on this Worker), so
/// a page opened on its own is on no site of yaklet's, even should its
/// sandbox be lost on the way. Its origin, as `https://pages.example`.
pub(crate) fn pages_origin(env: &Env) -> Option<String> {
    let set = env.var("PAGES_URL").ok()?.to_string();
    let url = Url::parse(set.trim()).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| url.origin().ascii_serialization())
}

/// Who may show a page in a frame: its own site, and the web app's
/// (`APP_URL`), should pages be served from a site of their own.
fn page_frame_ancestors(app_url: Option<&str>) -> String {
    let app = app_url
        .and_then(|app| Url::parse(app.trim()).ok())
        .filter(|app| matches!(app.scheme(), "http" | "https"))
        .map(|app| app.origin().ascii_serialization());
    match app {
        Some(app) => format!("'self' {app}"),
        None => "'self'".to_string(),
    }
}

/// The part of a file of `size` bytes a `Range` header asks for: one range
/// of bytes, as a video's player asks. Anything else (several ranges,
/// another unit, nonsense) is answered with the whole file, as HTTP allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ByteRange {
    All,
    Part { start: u64, length: u64 },
    Unsatisfiable,
}

fn byte_range(header: Option<&str>, size: u64) -> ByteRange {
    let Some(spec) = header.and_then(|header| header.trim().strip_prefix("bytes=")) else {
        return ByteRange::All;
    };
    if spec.contains(',') {
        return ByteRange::All;
    }
    let Some((first, last)) = spec.trim().split_once('-') else {
        return ByteRange::All;
    };
    let (first, last) = (first.trim(), last.trim());
    let number = |digits: &str| -> Option<u64> {
        (!digits.is_empty() && digits.len() <= 19 && digits.bytes().all(|b| b.is_ascii_digit()))
            .then(|| digits.parse().ok())
            .flatten()
    };
    match (first.is_empty(), last.is_empty()) {
        (true, true) => ByteRange::All,
        // The last so many bytes.
        (true, false) => match number(last) {
            None => ByteRange::All,
            Some(0) => ByteRange::Unsatisfiable,
            Some(_) if size == 0 => ByteRange::Unsatisfiable,
            Some(suffix) => {
                let length = suffix.min(size);
                ByteRange::Part {
                    start: size - length,
                    length,
                }
            }
        },
        (false, _) => {
            let Some(start) = number(first) else {
                return ByteRange::All;
            };
            let end = if last.is_empty() {
                None
            } else {
                match number(last) {
                    Some(end) if end >= start => Some(end),
                    _ => return ByteRange::All,
                }
            };
            if start >= size {
                return ByteRange::Unsatisfiable;
            }
            let end = end.map_or(size - 1, |end| end.min(size - 1));
            ByteRange::Part {
                start,
                length: end - start + 1,
            }
        }
    }
}

/// The file a page's address names: its path, or for its root or a folder
/// (one ending in `/`), the `index.html` there. `None` if it isn't a plain
/// path a page can have.
fn page_file_path(rest: &[&str], folder: bool) -> Option<String> {
    let path = rest.join("/");
    let path = if path.is_empty() {
        yaklet_protocol::pages::PAGE_INDEX.to_string()
    } else if folder {
        format!("{path}/{}", yaklet_protocol::pages::PAGE_INDEX)
    } else {
        path
    };
    yaklet_protocol::pages::page_path_problem(&path)
        .is_none()
        .then_some(path)
}

/// A version's files, as its manifest lists them, and when it was read.
type ReadManifest = (i64, Rc<Vec<Kept>>);

thread_local! {
    /// Versions' manifests, as read from R2, and when: a version never
    /// changes, but it can be let go of, or its page removed, which should
    /// show soon, so each is kept a little while.
    static MANIFESTS: RefCell<HashMap<String, ReadManifest>> = RefCell::default();
}

/// The most manifests an isolate keeps at once.
const MANIFESTS_KEPT: usize = 256;

/// How long an isolate keeps a manifest it read.
const MANIFEST_KEPT_MS: i64 = 30_000;

/// A version's files, from its manifest.
async fn page_manifest(env: &Env, key: &str) -> Result<Option<Rc<Vec<Kept>>>> {
    let now = http::now_ms();
    let fresh = MANIFESTS.with(|kept| {
        kept.borrow()
            .get(key)
            .filter(|(read_at, _)| now - read_at < MANIFEST_KEPT_MS)
            .map(|(_, files)| files.clone())
    });
    if let Some(files) = fresh {
        return Ok(Some(files));
    }
    let Some(object) = env.bucket("FILES")?.get(key).execute().await? else {
        return Ok(None);
    };
    let Some(body) = object.body() else {
        return Ok(None);
    };
    let Ok(files) = serde_json::from_slice::<Vec<Kept>>(&body.bytes().await?) else {
        return Ok(None);
    };
    let files = Rc::new(files);
    MANIFESTS.with(|kept| {
        let mut kept = kept.borrow_mut();
        if kept.len() >= MANIFESTS_KEPT {
            kept.clear();
        }
        kept.insert(key.to_string(), (now, files.clone()));
    });
    Ok(Some(files))
}

/// The headers every page's file goes out with: sandboxed, so its code
/// runs on no site's origin, reaching nobody's session, cookies or storage,
/// even opened on its own; never saying where it came from; open to the
/// page's own requests from that no-origin (its modules, fonts, JSON), as
/// the address is all the access there is. Framed only by its own site and
/// the web app, or, published, by any site.
fn page_headers(env: &Env, published: bool) -> Result<Headers> {
    let app_url = env.var("APP_URL").ok().map(|app| app.to_string());
    let ancestors = if published {
        "*".to_string()
    } else {
        page_frame_ancestors(app_url.as_deref())
    };
    let headers = Headers::new();
    headers.set(
        "Content-Security-Policy",
        &format!(
            "sandbox allow-scripts allow-forms allow-popups allow-popups-to-escape-sandbox \
             allow-modals allow-downloads; frame-ancestors {ancestors}"
        ),
    )?;
    headers.set("X-Content-Type-Options", "nosniff")?;
    headers.set("Referrer-Policy", "no-referrer")?;
    headers.set(
        "Permissions-Policy",
        "camera=(), microphone=(), geolocation=(), payment=(), usb=(), serial=(), hid=(), \
         fullscreen=(), display-capture=(), picture-in-picture=()",
    )?;
    headers.set("Access-Control-Allow-Origin", "*")?;
    Ok(headers)
}

/// A page's file not served, sandboxed still.
fn page_refused(headers: &Headers, status: u16, said: &str) -> Result<Response> {
    headers.set("Content-Type", "text/plain; charset=utf-8")?;
    headers.set("Cache-Control", "no-store")?;
    Ok(Response::error(said, status)?.with_headers(headers.clone()))
}

/// A page's file, by an address [`open_page`] signed, for an hour.
async fn serve_page(req: &Request, env: &Env, token: &str, rest: &[&str]) -> Result<Response> {
    let headers = page_headers(env, false)?;
    if !matches!(req.method(), Method::Get | Method::Head) {
        return page_refused(&headers, 405, "Not that way.");
    }
    let Some((workspace, page, version)) = read_page_token(env, token, http::now_ms()) else {
        return page_refused(
            &headers,
            404,
            "That page's address has run out, or isn't one.",
        );
    };
    // Validate the signed address on every use, including near expiry.
    headers.set("Cache-Control", "private, no-cache")?;
    let served = Served {
        workspace,
        page,
        version,
        root: format!("/p/{token}/"),
    };
    serve_page_file(req, env, headers, &served, rest).await
}

/// A published page's file, by its public address: the version an owner or
/// admin published, to anyone, until it's unpublished. Only on pages' own
/// site (`PAGES_URL`; on a development server without one, anywhere), so a
/// page anyone can see is never on yaklet's.
async fn serve_published(
    req: &Request,
    env: &Env,
    publish_id: &str,
    rest: &[&str],
) -> Result<Response> {
    let headers = page_headers(env, true)?;
    // Not to be found by searching: it's unlisted.
    headers.set("X-Robots-Tag", "noindex, nofollow")?;
    if !matches!(req.method(), Method::Get | Method::Head) {
        return page_refused(&headers, 405, "Not that way.");
    }
    let on_pages_site = match pages_origin(env) {
        Some(origin) => req.url()?.origin().ascii_serialization() == origin,
        None => dev_tools(env),
    };
    let pointer = if on_pages_site && is_publish_id(publish_id) {
        published_pointer(env, publish_id).await?
    } else {
        None
    };
    let Some(pointer) = pointer else {
        return page_refused(&headers, 404, "No page is published there.");
    };
    // It can change any time: asked again each time, which its ETag
    // makes cheap.
    headers.set("Cache-Control", "no-cache")?;
    let served = Served {
        workspace: &pointer.workspace,
        page: &pointer.page,
        version: pointer.version,
        root: format!("/s/{publish_id}/"),
    };
    serve_page_file(req, env, headers, &served, rest).await
}

/// Whether `id` could be a public address's id: 32 lowercase hex digits,
/// as they're made. Anything else isn't looked for.
fn is_publish_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Which page's version a request is for, and where its address starts.
struct Served<'a> {
    workspace: &'a str,
    page: &'a str,
    version: u32,
    root: String,
}

/// A page's file, straight from R2 by its version's manifest, without
/// waking its workspace: its root sent on to its slash, its client beside
/// its files, and its files with ETags and byte ranges.
async fn serve_page_file(
    req: &Request,
    env: &Env,
    headers: Headers,
    served: &Served<'_>,
    rest: &[&str],
) -> Result<Response> {
    let head = req.method() == Method::Head;
    // Its root, without the slash its files' relative paths need.
    if rest.is_empty() && !req.path().ends_with('/') {
        headers.set("Location", &served.root)?;
        headers.set("Cache-Control", "no-store")?;
        return Ok(Response::empty()?.with_status(301).with_headers(headers));
    }
    // yaklet's client, beside every page's files.
    if rest.join("/") == yaklet_protocol::pages::PAGE_CLIENT_PATH {
        headers.set("Content-Type", "text/javascript; charset=utf-8")?;
        let response = if head {
            Response::empty()?
        } else {
            Response::ok(PAGE_CLIENT)?
        };
        return Ok(response.with_headers(headers));
    }
    let Some(path) = page_file_path(rest, req.path().ends_with('/')) else {
        return page_refused(&headers, 404, "That page has no file there.");
    };
    let manifest =
        workspace::pages::page_manifest_key(served.workspace, served.page, served.version);
    let Some(files) = page_manifest(env, &manifest).await? else {
        return page_refused(&headers, 404, "That version of the page is gone.");
    };
    let Some(file) = files.iter().find(|file| file.path == path) else {
        return page_refused(&headers, 404, "That page has no file there.");
    };
    let etag = format!("\"{}\"", file.hash);
    headers.set("Content-Type", &file.content_type)?;
    headers.set("ETag", &etag)?;
    headers.set("Accept-Ranges", "bytes")?;
    if req
        .headers()
        .get("If-None-Match")?
        .is_some_and(|asked| asked.split(',').any(|tag| tag.trim() == etag))
    {
        return Ok(Response::empty()?.with_status(304).with_headers(headers));
    }
    let range = byte_range(req.headers().get("Range")?.as_deref(), file.size);
    if range == ByteRange::Unsatisfiable {
        headers.set("Content-Range", &format!("bytes */{}", file.size))?;
        return page_refused(&headers, 416, "That's past the end of the file.");
    }
    let key = workspace::pages::page_file_key(served.workspace, served.page, &file.hash);
    let bucket = env.bucket("FILES")?;
    let mut get = bucket.get(key);
    let mut status = 200;
    let mut length = file.size;
    if let ByteRange::Part {
        start,
        length: part,
    } = range
    {
        get = get.range(worker::Range::OffsetWithLength {
            offset: start,
            length: part,
        });
        status = 206;
        length = part;
        headers.set(
            "Content-Range",
            &format!("bytes {start}-{}/{}", start + part - 1, file.size),
        )?;
    }
    headers.set("Content-Length", &length.to_string())?;
    if head {
        return Ok(Response::empty()?.with_status(status).with_headers(headers));
    }
    let object = get.execute().await?;
    let Some(body) = object.as_ref().and_then(Object::body) else {
        return page_refused(&headers, 404, "That file is missing.");
    };
    Ok(Response::from_body(body.response_body()?)?
        .with_status(status)
        .with_headers(headers))
}

/// A public address's pointer as read (or that there's none), and when.
type ReadPointer = (i64, Option<Rc<PublishedPointer>>);

thread_local! {
    /// Public addresses' pointers, as read from R2 (or that there's none),
    /// and when: kept a few seconds, so a page published again or
    /// unpublished shows that soon.
    static POINTERS: RefCell<HashMap<String, ReadPointer>> = RefCell::default();
}

/// How long an isolate keeps a public address's pointer.
const POINTER_KEPT_MS: i64 = 5_000;

/// What a public address shows, if a page is published there.
async fn published_pointer(env: &Env, publish_id: &str) -> Result<Option<Rc<PublishedPointer>>> {
    let now = http::now_ms();
    let fresh = POINTERS.with(|kept| {
        kept.borrow()
            .get(publish_id)
            .filter(|(read_at, _)| now - read_at < POINTER_KEPT_MS)
            .map(|(_, pointer)| pointer.clone())
    });
    if let Some(pointer) = fresh {
        return Ok(pointer);
    }
    let key = workspace::pages::published_key(publish_id);
    let read = match env.bucket("FILES")?.get(key).execute().await? {
        Some(object) => match object.body() {
            Some(body) => serde_json::from_slice::<PublishedPointer>(&body.bytes().await?).ok(),
            None => None,
        },
        None => None,
    };
    let pointer = read
        .filter(|pointer| plain(&pointer.workspace) && plain(&pointer.page))
        .map(Rc::new);
    POINTERS.with(|kept| {
        let mut kept = kept.borrow_mut();
        if kept.len() >= MANIFESTS_KEPT {
            kept.clear();
        }
        kept.insert(publish_id.to_string(), (now, pointer.clone()));
    });
    Ok(pointer)
}

/// Publishes a page, or takes its public address away, for an owner or
/// admin who sees it: its workspace says so, and this makes the address.
async fn publish_page(
    req: &Request,
    env: &Env,
    directory: &Stub,
    workspace: &str,
    page: &str,
) -> Result<Response> {
    if !plain(workspace) || !plain(page) {
        return Response::error("not found", 404);
    }
    if !matches!(req.method(), Method::Post | Method::Delete) {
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
        req.method(),
        &format!("pages/{page}/publish"),
        Body::Empty,
    )
    .await?;
    if req.method() == Method::Delete || answer.status_code() != 200 {
        return Ok(answer);
    }
    #[derive(Deserialize)]
    struct Published {
        published: String,
    }
    let published: Published = answer.json().await?;
    Response::from_json(&yaklet_protocol::pages::PagePublished {
        url: published_url(env, req, &published.published),
    })
}

/// A published page's public address: on pages' own site, or (on a
/// development server without one) this server's, as asked for.
fn published_url(env: &Env, req: &Request, publish_id: &str) -> String {
    let origin = pages_origin(env).unwrap_or_else(|| {
        req.url()
            .map(|url| url.origin().ascii_serialization())
            .unwrap_or_default()
    });
    format!("{origin}/s/{publish_id}/")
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

    #[test]
    fn a_published_pointer_reads_back_as_it_was_written() {
        let pointer = PublishedPointer {
            workspace: "dev-team".into(),
            page: "0a1b2c".into(),
            version: 7,
        };
        let written = serde_json::to_vec(&pointer).unwrap();
        assert_eq!(
            serde_json::from_slice::<PublishedPointer>(&written).unwrap(),
            pointer
        );
    }

    #[test]
    fn only_publish_ids_are_looked_for() {
        assert!(is_publish_id("0123456789abcdef0123456789abcdef"));
        for id in [
            "",
            "0123456789ABCDEF0123456789ABCDEF",
            "0123456789abcdef",
            "g123456789abcdef0123456789abcdef",
            "../../etc/passwd/0123456789abcdef",
        ] {
            assert!(!is_publish_id(id), "{id}");
        }
    }

    #[test]
    fn ranges_are_read_as_players_ask() {
        use ByteRange::*;
        assert_eq!(byte_range(None, 10), All);
        assert_eq!(
            byte_range(Some("bytes=0-"), 10),
            Part {
                start: 0,
                length: 10
            }
        );
        assert_eq!(
            byte_range(Some("bytes=2-4"), 10),
            Part {
                start: 2,
                length: 3
            }
        );
        assert_eq!(
            byte_range(Some("bytes=8-100"), 10),
            Part {
                start: 8,
                length: 2
            }
        );
        assert_eq!(
            byte_range(Some("bytes=-3"), 10),
            Part {
                start: 7,
                length: 3
            }
        );
        assert_eq!(
            byte_range(Some("bytes=-30"), 10),
            Part {
                start: 0,
                length: 10
            }
        );
        assert_eq!(byte_range(Some("bytes=10-"), 10), Unsatisfiable);
        assert_eq!(byte_range(Some("bytes=-0"), 10), Unsatisfiable);
        assert_eq!(byte_range(Some("bytes=0-"), 0), Unsatisfiable);
        assert_eq!(byte_range(Some("bytes=5-2"), 10), All);
        assert_eq!(byte_range(Some("bytes=0-1,4-5"), 10), All);
        assert_eq!(byte_range(Some("items=0-1"), 10), All);
        assert_eq!(byte_range(Some("bytes=a-b"), 10), All);
        assert_eq!(byte_range(Some("bytes=99999999999999999999-"), 10), All);
    }

    #[test]
    fn a_page_s_files_are_found_by_plain_paths() {
        assert_eq!(page_file_path(&[""], false).as_deref(), Some("index.html"));
        assert_eq!(page_file_path(&[], false).as_deref(), Some("index.html"));
        assert_eq!(
            page_file_path(&["docs"], true).as_deref(),
            Some("docs/index.html")
        );
        assert_eq!(
            page_file_path(&["css", "a.css"], false).as_deref(),
            Some("css/a.css")
        );
        assert_eq!(page_file_path(&["..", "x"], false), None);
        assert_eq!(page_file_path(&[".env"], false), None);
        assert_eq!(page_file_path(&["a%2e"], false), None);
    }

    #[test]
    fn pages_are_framed_by_the_web_app_only() {
        assert_eq!(page_frame_ancestors(None), "'self'");
        assert_eq!(
            page_frame_ancestors(Some("https://chat.example.com/app/")),
            "'self' https://chat.example.com"
        );
        assert_eq!(page_frame_ancestors(Some("javascript:alert(1)")), "'self'");
        assert_eq!(page_frame_ancestors(Some("'none'; script-src *")), "'self'");
    }

    proptest::proptest! {
        // Whatever range is asked for, the part given is inside the file.
        #[test]
        fn fuzzed_ranges_stay_in_the_file(header in "\\PC{0,40}", size in 0u64..5_000_000, a in 0u64..6_000_000, b in 0u64..6_000_000) {
            for header in [header.clone(), format!("bytes={a}-{b}"), format!("bytes={a}-"), format!("bytes=-{b}")] {
                if let ByteRange::Part { start, length } = byte_range(Some(&header), size) {
                    proptest::prop_assert!(length >= 1);
                    proptest::prop_assert!(start + length <= size);
                }
            }
        }

        // Whatever an address's path is, the file found is a plain path.
        #[test]
        fn fuzzed_page_paths_are_plain(parts in proptest::collection::vec("\\PC{0,12}", 0..6), folder: bool) {
            let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
            if let Some(path) = page_file_path(&parts, folder) {
                proptest::prop_assert!(yaklet_protocol::pages::page_path_problem(&path).is_none());
            }
        }

        // Whatever APP_URL is, only an origin joins 'self'.
        #[test]
        fn fuzzed_frame_ancestors_are_an_origin(app in "\\PC{0,40}") {
            let ancestors = page_frame_ancestors(Some(&app));
            proptest::prop_assert!(!ancestors.contains(';') && !ancestors.contains(','));
            proptest::prop_assert!(ancestors.split(' ').count() <= 2);
        }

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

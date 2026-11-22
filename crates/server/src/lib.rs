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
use worker::wasm_bindgen::JsValue;
use worker::*;
use yaklet_protocol::api::Role;
use yaklet_protocol::{FileInfo, ImageInfo, Person};

mod directory;
mod http;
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
}

/// What the directory tells a workspace about someone in it: who they are
/// and their role, and when they joined, if they've just joined.
#[derive(Serialize, Deserialize)]
struct PersonNews {
    #[serde(flatten)]
    person: Person,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    joined_at_ms: Option<i64>,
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
                    &"ws"
                        | &"channels"
                        | &"dms"
                        | &"agents"
                        | &"vault"
                        | &"sites"
                        | &"models"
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
const MAX_MODEL_CALL_BYTES: usize = 8 * 1024 * 1024;

/// Hands an agent's model call, `/models/v1/{rest}`, to the workspace's
/// object as it is, with its token, which the object checks: there's no
/// session to ask the directory about. Its answer, streamed as it comes.
async fn models_call(
    mut req: Request,
    env: &Env,
    workspace: &str,
    rest: &[&str],
) -> Result<Response> {
    let url = format!("https://workspace/internal/models/{}", rest.join("/"));
    let headers = Headers::new();
    if let Some(auth) = req.headers().get("Authorization")? {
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

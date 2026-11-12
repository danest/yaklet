//! The yaklet server: one Cloudflare Worker and two kinds of Durable Object.
//!
//! - [`directory::Directory`]: a single object holding accounts, sessions,
//!   workspaces, members and invites. It serves most of the HTTP API.
//! - [`workspace::Workspace`]: one object per workspace, holding its channels,
//!   direct messages, messages and every open WebSocket.
//!
//! The Worker itself only routes. Before anything reaches a workspace it asks
//! the directory who is calling and whether they belong there.

use serde::{Deserialize, Serialize};
use worker::wasm_bindgen::JsValue;
use worker::*;

mod directory;
mod http;
mod workspace;

/// Who is calling a workspace. The Worker gets this from the directory and
/// passes it on; the workspace trusts it because only the Worker and the
/// directory can reach a Durable Object.
#[derive(Serialize, Deserialize)]
struct Identity {
    user_id: String,
    name: String,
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
            if matches!(rest.first(), Some(&"ws" | &"channels" | &"dms")) =>
        {
            to_workspace(req, &env, &directory, workspace, rest).await
        }
        _ => directory.fetch_with_request(req).await,
    }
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
    // Only ids and route names; anything else could steer the request.
    let plain = |segment: &&str| {
        !segment.is_empty()
            && segment
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    if !plain(&workspace) || !rest.iter().all(plain) {
        return Response::error("not found", 404);
    }

    let mut check = Request::new_with_init(
        &format!("https://directory/internal/authorize/{workspace}"),
        RequestInit::new().with_headers(req.headers().clone()),
    )?;
    // Without this the directory would treat the check as an upgrade.
    check.headers_mut()?.delete("Upgrade")?;
    let mut verdict = directory.fetch_with_request(check).await?;
    if verdict.status_code() != 200 {
        return Ok(verdict);
    }
    let identity: Identity = verdict.json().await?;

    let url = Url::parse_with_params(
        &format!("https://workspace/{}", rest.join("/")),
        [("user_id", &identity.user_id), ("name", &identity.name)],
    )?;
    let headers = Headers::new();
    let mut init = RequestInit::new();
    init.with_method(req.method());
    if req.headers().get("Upgrade")?.as_deref() == Some("websocket") {
        headers.set("Upgrade", "websocket")?;
    } else if req.method() != Method::Get {
        headers.set("Content-Type", "application/json")?;
        init.with_body(Some(JsValue::from_str(&req.text().await?)));
    }
    init.with_headers(headers);

    env.durable_object("WORKSPACE")?
        .get_by_name(workspace)?
        .fetch_with_request(Request::new_with_init(url.as_str(), &init)?)
        .await
}

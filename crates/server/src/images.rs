//! Shared images and other files, and people's pictures of themselves.
//! Their bytes live in the `FILES` R2 bucket under "<workspace id>/<id>".
//! The workspace's object records which channel each one belongs to, or
//! whose picture it is, and decides who may fetch it.
//!
//! The Worker streams bytes straight between the caller and R2 without
//! reading them, so even a large file costs it almost no CPU time.

use serde::Deserialize;
use worker::*;
use yaklet_protocol::{
    FileInfo, IMAGE_TYPES, ImageInfo, MAX_FILE_BYTES, MAX_IMAGE_BYTES, MAX_PICTURE_BYTES,
    PICTURE_TYPES, file_type,
};

use crate::http::{Failure, failure_response, random_hex};
use crate::{Body, Identity, NewFile, NewImage, UploadCheck, authorize, call_workspace};

/// What's stored: images, shown in messages, or any other file, which is
/// only ever downloaded, and pictures of such files. The workspace keeps
/// them all in its images table, told apart by [`Kind::as_str`]. And
/// people's pictures of themselves, which the workspace keeps with them.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Image,
    File,
    /// A picture of a file, uploaded as an image and then tied to it.
    Preview,
    /// Someone's picture of themselves.
    Picture,
}

impl Kind {
    /// Its routes, in the API and in the workspace's object.
    pub fn route(self) -> &'static str {
        match self {
            Kind::Image | Kind::Preview => "images",
            Kind::File => "files",
            Kind::Picture => "pictures",
        }
    }

    /// How the images table's `kind` column says it.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Image => "image",
            Kind::File => "file",
            Kind::Preview => "preview",
            Kind::Picture => "picture",
        }
    }
}

/// The routes under `/images` (`kind` [`Kind::Image`]), `/files`
/// ([`Kind::File`]) and `/pictures` ([`Kind::Picture`]). A file's picture
/// is uploaded as an image.
pub async fn handle(
    req: Request,
    env: &Env,
    directory: &Stub,
    workspace: &str,
    rest: &[&str],
    kind: Kind,
) -> Result<Response> {
    let caller = match authorize(&req, directory, workspace).await? {
        Ok(caller) => caller,
        Err(refusal) => return Ok(refusal),
    };
    match (req.method(), rest) {
        (Method::Post, []) => upload(req, env, workspace, &caller, kind).await,
        (Method::Get | Method::Head, [id]) => {
            download(&req, env, workspace, &caller, id, kind).await
        }
        // Back to the default figure. The workspace deletes the bytes.
        (Method::Delete, []) if kind == Kind::Picture => {
            let Ok(whose) = req.query::<Whose>() else {
                return refuse(400, "That isn’t an agent.");
            };
            let Some(route) = picture_route(&whose.agent_id) else {
                return refuse(400, "That isn’t an agent.");
            };
            call_workspace(env, workspace, &caller, Method::Delete, &route, Body::Empty).await
        }
        _ => refuse(404, "not found"),
    }
}

fn refuse(status: u16, message: &str) -> Result<Response> {
    failure_response(Failure(status, message.to_string()))
}

/// The query string of an image's upload.
#[derive(Deserialize)]
struct Upload {
    channel_id: String,
    name: String,
    width: u32,
    height: u32,
}

/// The query string of a picture of yourself, or of an agent of yours.
#[derive(Deserialize)]
struct PictureUpload {
    width: u32,
    height: u32,
    #[serde(default)]
    agent_id: Option<String>,
}

/// Whose picture is going back to the default: yours, or with `agent_id`
/// an agent of yours.
#[derive(Deserialize)]
struct Whose {
    #[serde(default)]
    agent_id: Option<String>,
}

/// Where in the workspace a picture of yours, or of `agent_id`, is set,
/// unless the agent's id could steer the request elsewhere.
fn picture_route(agent_id: &Option<String>) -> Option<String> {
    match agent_id {
        None => Some("pictures".to_string()),
        Some(agent) if crate::plain(agent) => Some(format!("pictures/agents/{agent}")),
        Some(_) => None,
    }
}

/// The query string of any other file's upload.
#[derive(Deserialize)]
struct FileUpload {
    channel_id: String,
    name: String,
    /// An image uploaded just before, to show as a picture of it.
    #[serde(default)]
    preview_id: Option<String>,
}

async fn upload(
    req: Request,
    env: &Env,
    workspace: &str,
    caller: &Identity,
    kind: Kind,
) -> Result<Response> {
    let sent_type = req.headers().get("Content-Type")?.unwrap_or_default();
    let content_type = file_type(&sent_type);
    // Anything but a file has to be an image a browser can show.
    if kind == Kind::Picture && !PICTURE_TYPES.contains(&content_type.as_str()) {
        return refuse(415, "A picture can be a PNG or a JPEG.");
    }
    if kind != Kind::File && !IMAGE_TYPES.contains(&content_type.as_str()) {
        return refuse(415, "Only PNG, JPEG, GIF and WebP images can be shared.");
    }
    // R2 needs the length up front to store a stream.
    let Some(size) = req
        .headers()
        .get("Content-Length")?
        .and_then(|length| length.parse::<u64>().ok())
    else {
        return refuse(411, "An upload needs a Content-Length.");
    };
    let (empty, limit, too_big) = match kind {
        Kind::Image | Kind::Preview => (
            "That image is empty.",
            MAX_IMAGE_BYTES,
            "Images can be up to 25 MB.",
        ),
        Kind::File => (
            "That file is empty.",
            MAX_FILE_BYTES,
            "Files can be up to 100 MB.",
        ),
        Kind::Picture => (
            "That picture is empty.",
            MAX_PICTURE_BYTES,
            "Pictures can be up to 5 MB.",
        ),
    };
    if size == 0 {
        return refuse(400, empty);
    }
    if size > limit {
        return refuse(413, too_big);
    }
    // Checked before anything is stored.
    let record = match kind {
        Kind::Image | Kind::Preview => match req.query::<Upload>() {
            Ok(upload) => Record::Image(upload),
            Err(_) => return refuse(400, "An upload needs channel_id, name, width and height."),
        },
        Kind::File => match req.query::<FileUpload>() {
            Ok(upload) => Record::File(upload),
            Err(_) => return refuse(400, "An upload needs channel_id and name."),
        },
        Kind::Picture => match req.query::<PictureUpload>() {
            Ok(upload) if picture_route(&upload.agent_id).is_some() => Record::Picture(upload),
            Ok(_) => return refuse(400, "That isn’t an agent."),
            Err(_) => return refuse(400, "A picture's upload needs its width and height."),
        },
    };
    // Asked before a byte is stored: whether they can post in that channel,
    // and haven't too much waiting unsent already. A picture of yourself
    // replaces the last, so it can't pile up.
    let channel_id = match &record {
        Record::Image(upload) => Some(&upload.channel_id),
        Record::File(upload) => Some(&upload.channel_id),
        Record::Picture(_) => None,
    };
    if let Some(channel_id) = channel_id {
        let check = serde_json::to_string(&UploadCheck {
            channel_id: channel_id.clone(),
            size,
        })?;
        let allowed = call_workspace(
            env,
            workspace,
            caller,
            Method::Post,
            "uploads/check",
            Body::Json(check),
        )
        .await?;
        if allowed.status_code() != 204 {
            return Ok(allowed);
        }
    }
    let Some(body) = req.inner().body() else {
        return refuse(400, empty);
    };

    let id = random_hex(16)?;
    let key = format!("{workspace}/{id}");
    let bucket = env.bucket("FILES")?;
    bucket
        .put(&key, body)
        .http_metadata(HttpMetadata {
            content_type: Some(content_type.clone()),
            ..Default::default()
        })
        .execute()
        .await?;

    let route = match &record {
        Record::Picture(upload) => picture_route(&upload.agent_id).unwrap_or_default(),
        _ => kind.route().to_string(),
    };
    let json = match record {
        Record::Image(upload) => serde_json::to_string(&NewImage {
            channel_id: upload.channel_id,
            image: ImageInfo {
                id,
                name: upload.name,
                content_type,
                size,
                width: upload.width,
                height: upload.height,
            },
        })?,
        Record::File(upload) => serde_json::to_string(&NewFile {
            channel_id: upload.channel_id,
            file: FileInfo {
                id,
                name: upload.name,
                content_type,
                size,
                preview: None,
            },
            preview_id: upload.preview_id,
        })?,
        Record::Picture(upload) => serde_json::to_string(&ImageInfo {
            id,
            name: "picture".to_string(),
            content_type,
            size,
            width: upload.width,
            height: upload.height,
        })?,
    };
    let recorded = match call_workspace(
        env,
        workspace,
        caller,
        Method::Post,
        &route,
        Body::Json(json),
    )
    .await
    {
        Ok(recorded) => recorded,
        Err(error) => {
            // Not recorded, so nothing would ever clean it up. Except a
            // picture, which may have been set before the answer was lost:
            // better a few bytes left over than a picture with none.
            if kind != Kind::Picture {
                let _ = bucket.delete(&key).await;
            }
            return Err(error);
        }
    };
    if recorded.status_code() != 200 {
        // Not someone who can post in that channel, or not a sensible image.
        bucket.delete(&key).await?;
    }
    Ok(recorded)
}

/// What the workspace is told about an upload, once its bytes are stored.
enum Record {
    Image(Upload),
    File(FileUpload),
    Picture(PictureUpload),
}

async fn download(
    req: &Request,
    env: &Env,
    workspace: &str,
    caller: &Identity,
    id: &str,
    kind: Kind,
) -> Result<Response> {
    let path = format!("{}/{id}", kind.route());
    let mut found = call_workspace(env, workspace, caller, Method::Get, &path, Body::Empty).await?;
    if found.status_code() != 200 {
        return Ok(found);
    }
    // Images show where they're used; anything else only ever downloads.
    let (name, content_type, disposition) = match kind {
        Kind::Image | Kind::Preview | Kind::Picture => {
            let image: ImageInfo = found.json().await?;
            (image.name, image.content_type, "inline")
        }
        Kind::File => {
            let file: FileInfo = found.json().await?;
            (file.name, file.content_type, "attachment")
        }
    };

    let headers = Headers::new();
    headers.set("Content-Type", &content_type)?;
    // Files are immutable, but access can change. Recheck membership before
    // a cache hit, without fetching the bytes from R2 again.
    let etag = format!("\"{id}\"");
    headers.set("Cache-Control", "private, no-cache")?;
    headers.set("ETag", &etag)?;
    headers.set("Vary", "Authorization, Cookie")?;
    // A browser must never treat it as a page.
    headers.set("X-Content-Type-Options", "nosniff")?;
    headers.set("Content-Security-Policy", "default-src 'none'; sandbox")?;
    headers.set(
        "Content-Disposition",
        &format!("{disposition}; filename*=UTF-8''{}", percent_encode(&name)),
    )?;
    if req.headers().get("If-None-Match")?.is_some_and(|asked| {
        asked.trim() == "*"
            || asked.split(',').any(|tag| {
                let tag = tag.trim();
                tag.strip_prefix("W/").unwrap_or(tag) == etag
            })
    }) {
        return Ok(Response::empty()?.with_status(304).with_headers(headers));
    }
    let files = env.bucket("FILES")?;
    let key = format!("{workspace}/{id}");
    if req.method() == Method::Head {
        let Some(metadata) = files.head(key).await? else {
            return refuse(404, "That file is missing.");
        };
        headers.set("Content-Length", &metadata.size().to_string())?;
        return Ok(Response::empty()?.with_headers(headers));
    }
    let object = files.get(key).execute().await?;
    let Some(body) = object.as_ref().and_then(Object::body) else {
        return refuse(404, "That file is missing.");
    };
    Ok(Response::from_body(body.response_body()?)?.with_headers(headers))
}

/// Encodes a file name for `filename*=` (RFC 8187).
fn percent_encode(name: &str) -> String {
    let mut encoded = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b"!#$&+-.^_`|~".contains(&byte) {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::percent_encode;

    #[test]
    fn file_names_are_encoded_for_headers() {
        assert_eq!(percent_encode("cat.gif"), "cat.gif");
        assert_eq!(percent_encode("my photo.jpg"), "my%20photo.jpg");
        assert_eq!(percent_encode("café\";.png"), "caf%C3%A9%22%3B.png");
    }
}

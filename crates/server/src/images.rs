//! Shared images. Their bytes live in the `FILES` R2 bucket under
//! "<workspace id>/<image id>". The workspace's object records which channel
//! each one belongs to and decides who may fetch it.
//!
//! The Worker streams bytes straight between the caller and R2 without
//! reading them, so even a large image costs it almost no CPU time.

use serde::Deserialize;
use worker::*;
use yaklet_protocol::{IMAGE_TYPES, ImageInfo, MAX_IMAGE_BYTES};

use crate::http::{Failure, failure_response, random_hex};
use crate::{Body, Identity, NewImage, authorize, call_workspace};

pub async fn handle(
    req: Request,
    env: &Env,
    directory: &Stub,
    workspace: &str,
    rest: &[&str],
) -> Result<Response> {
    let caller = match authorize(&req, directory, workspace).await? {
        Ok(caller) => caller,
        Err(refusal) => return Ok(refusal),
    };
    match (req.method(), rest) {
        (Method::Post, []) => upload(req, env, workspace, &caller).await,
        (Method::Get, [id]) => download(env, workspace, &caller, id).await,
        _ => refuse(404, "not found"),
    }
}

fn refuse(status: u16, message: &str) -> Result<Response> {
    failure_response(Failure(status, message.to_string()))
}

/// The query string of an upload.
#[derive(Deserialize)]
struct Upload {
    channel_id: String,
    name: String,
    width: u32,
    height: u32,
}

async fn upload(req: Request, env: &Env, workspace: &str, caller: &Identity) -> Result<Response> {
    let content_type = req.headers().get("Content-Type")?.unwrap_or_default();
    let content_type = content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if !IMAGE_TYPES.contains(&content_type.as_str()) {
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
    if size == 0 {
        return refuse(400, "That image is empty.");
    }
    if size > MAX_IMAGE_BYTES {
        return refuse(413, "Images can be up to 25 MB.");
    }
    let Ok(upload) = req.query::<Upload>() else {
        return refuse(400, "An upload needs channel_id, name, width and height.");
    };
    let Some(body) = req.inner().body() else {
        return refuse(400, "That image is empty.");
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

    let new = NewImage {
        channel_id: upload.channel_id,
        image: ImageInfo {
            id,
            name: upload.name,
            content_type,
            size,
            width: upload.width,
            height: upload.height,
        },
    };
    let json = serde_json::to_string(&new)?;
    let recorded = match call_workspace(
        env,
        workspace,
        caller,
        Method::Post,
        "images",
        Body::Json(json),
    )
    .await
    {
        Ok(recorded) => recorded,
        Err(error) => {
            // Not recorded, so nothing would ever clean it up.
            let _ = bucket.delete(&key).await;
            return Err(error);
        }
    };
    if recorded.status_code() != 200 {
        // Not someone who can post in that channel, or not a sensible image.
        bucket.delete(&key).await?;
    }
    Ok(recorded)
}

async fn download(env: &Env, workspace: &str, caller: &Identity, id: &str) -> Result<Response> {
    let path = format!("images/{id}");
    let mut found = call_workspace(env, workspace, caller, Method::Get, &path, Body::Empty).await?;
    if found.status_code() != 200 {
        return Ok(found);
    }
    let image: ImageInfo = found.json().await?;

    let object = env
        .bucket("FILES")?
        .get(format!("{workspace}/{id}"))
        .execute()
        .await?;
    let Some(body) = object.as_ref().and_then(Object::body) else {
        return refuse(404, "That image is missing.");
    };

    let headers = Headers::new();
    headers.set("Content-Type", &image.content_type)?;
    // An image never changes once shared.
    headers.set("Cache-Control", "private, max-age=31536000, immutable")?;
    // A browser must only ever treat it as an image, never as a page.
    headers.set("X-Content-Type-Options", "nosniff")?;
    headers.set("Content-Security-Policy", "default-src 'none'; sandbox")?;
    headers.set(
        "Content-Disposition",
        &format!("inline; filename*=UTF-8''{}", percent_encode(&image.name)),
    )?;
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

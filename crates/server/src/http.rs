//! Helpers shared by the Durable Objects that answer HTTP requests.

use serde::Deserialize;
use worker::*;

/// A failed request: an HTTP status and a message safe to show the caller.
pub struct Failure(pub u16, pub String);

pub type Api<T> = std::result::Result<T, Failure>;

pub fn fail<T>(status: u16, message: &str) -> Api<T> {
    Err(Failure(status, message.to_string()))
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        console_error!("internal error: {error}");
        Failure(500, "internal error".to_string())
    }
}

/// The JSON error body for a failed request.
pub fn failure_response(Failure(status, error): Failure) -> Result<Response> {
    Ok(Response::from_json(&yaklet_protocol::api::ApiError { error })?.with_status(status))
}

/// The row of a `SELECT COUNT(*) AS n` query.
#[derive(Deserialize)]
pub struct Count {
    pub n: i64,
}

pub async fn body<T: serde::de::DeserializeOwned>(req: &mut Request) -> Api<T> {
    match req.json().await {
        Ok(body) => Ok(body),
        Err(_) => fail(400, "The request body is not the expected JSON."),
    }
}

pub fn json<T: serde::Serialize>(value: &T) -> Api<Response> {
    Ok(Response::from_json(value)?)
}

pub fn no_content() -> Api<Response> {
    Ok(Response::empty()?.with_status(204))
}

pub fn now_ms() -> i64 {
    Date::now().as_millis() as i64
}

fn random_bytes<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0u8; N];
    getrandom::getrandom(&mut bytes).map_err(|error| Error::RustError(error.to_string()))?;
    Ok(bytes)
}

pub fn random_u32() -> Result<u32> {
    Ok(u32::from_le_bytes(random_bytes()?))
}

/// `bytes` random bytes as lowercase hex.
pub fn random_hex(bytes: usize) -> Result<String> {
    let random = random_bytes::<32>()?;
    Ok(hex(&random[..bytes]))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

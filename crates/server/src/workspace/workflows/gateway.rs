use super::*;
use futures_util::{
    StreamExt,
    future::{Either, select},
};
use std::time::Duration;

pub(super) struct Gateway {
    pub url: Url,
    pub token: String,
}
fn unavailable() -> Failure {
    Failure(
        502,
        "The connector did not confirm the request. Check its activity before retrying.".into(),
    )
}

impl Gateway {
    pub async fn call(&self, payload: Value, key: Option<&str>) -> Api<Value> {
        let headers = Headers::new();
        headers.set("Authorization", &format!("Bearer {}", self.token))?;
        headers.set("Content-Type", "application/json")?;
        if let Some(k) = key {
            headers.set("Idempotency-Key", k)?;
        }
        let mut init = RequestInit::new();
        init.with_method(Method::Post)
            .with_headers(headers)
            .with_redirect(RequestRedirect::Manual)
            .with_cache(CacheMode::NoStore)
            .with_body(Some(payload.to_string().into()));
        let request = Request::new_with_init(self.url.as_str(), &init)?;
        let controller = AbortController::default();
        let signal = controller.signal();
        let work = async {
            let mut res = Fetch::Request(request)
                .send_with_signal(&signal)
                .await
                .map_err(|_| unavailable())?;
            if key.is_some() {
                return if res.status_code() == 204 {
                    Ok(Value::Null)
                } else {
                    Err(unavailable())
                };
            }
            if res.status_code() != 200 {
                return Err(unavailable());
            }
            let mut buf = Vec::new();
            let mut stream = res.stream().map_err(|_| unavailable())?;
            while let Some(chunk) = stream.next().await {
                let bytes = chunk.map_err(|_| unavailable())?;
                if buf.len() + bytes.len() > 16384 {
                    return Err(unavailable());
                }
                buf.extend_from_slice(&bytes);
            }
            let v: Value = serde_json::from_slice(&buf).map_err(|_| unavailable())?;
            if v["id"] != payload["record"] || v.to_string().contains(&self.token) {
                return Err(unavailable());
            }
            let field = |k: &str| {
                v[k].as_str()
                    .filter(|s| !s.is_empty() && s.len() <= 256 && !s.chars().any(char::is_control))
                    .ok_or_else(unavailable)
            };
            Ok(
                json!({"id":field("id")?,"title":field("title")?,"status":field("status")?,"version":field("version")?}),
            )
        };
        let answer = match select(
            std::pin::pin!(work),
            std::pin::pin!(Delay::from(Duration::from_secs(6))),
        )
        .await
        {
            Either::Left((value, _)) => value,
            _ => Err(unavailable()),
        };
        controller.abort();
        answer
    }
}

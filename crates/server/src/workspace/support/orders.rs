use super::*;
use futures_util::{
    StreamExt,
    future::{Either, select},
};
use std::time::Duration;

fn unavailable() -> Failure {
    Failure(
        502,
        "Could not verify the current order. Try again or ask fulfillment.".into(),
    )
}

impl Workspace {
    pub(super) async fn lookup_order(&self, mode: &str, id: &str, customer: &str) -> Api<Value> {
        let missing = || Failure(404, "No matching order for this customer.".into());
        let data = if mode == "demo" {
            let (owner, status, carrier) = match id {
                "YS-1042" => ("cus_mira", "shipped", "Parcel Express"),
                "YS-1041" => ("cus_jon", "processing", ""),
                "YS-1038" => ("cus_sana", "delivered", "City Courier"),
                "YS-1036" => ("cus_leo", "delivered", "Parcel Express"),
                _ => return Err(missing()),
            };
            json!({"id":id,"customer_id":owner,"status":status,"carrier":carrier})
        } else {
            self.fetch_order(id).await?
        };
        if data["id"] != id || data["customer_id"] != customer {
            return Err(missing());
        }
        let status = data["status"]
            .as_str()
            .filter(|s| {
                matches!(
                    *s,
                    "received"
                        | "processing"
                        | "packed"
                        | "shipped"
                        | "delivered"
                        | "canceled"
                        | "returned"
                        | "delayed"
                )
            })
            .ok_or_else(unavailable)?;
        let carrier = data["carrier"].as_str().filter(|s| {
            !s.is_empty()
                && s.len() <= 60
                && s.chars().all(|c| c.is_alphanumeric() || " -.".contains(c))
        });
        Ok(
            json!({"mode":mode,"id":id,"customer_id":customer,"status":status,"carrier":carrier,"checked_ms":now_ms(),"source":if mode=="demo"{"Order simulator"}else{"Orders API"}}),
        )
    }

    async fn fetch_order(&self, id: &str) -> Api<Value> {
        // Only the operator sets the destination. The caller supplies a single
        // validated path component. Never send the bearer token on a redirect.
        let base = self
            .env
            .var("ORDERS_BASE_URL")
            .map_err(|_| unavailable())?
            .to_string();
        let mut url = Url::parse(&base).map_err(|_| unavailable())?;
        if url.scheme() != "https"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || !identifier(id)
        {
            return Err(unavailable());
        }
        url.path_segments_mut()
            .map_err(|_| unavailable())?
            .pop_if_empty()
            .push(id);
        let token = self
            .env
            .secret("ORDERS_TOKEN")
            .map_err(|_| unavailable())?
            .to_string();
        if token.trim().is_empty() {
            return Err(unavailable());
        }
        let headers = Headers::new();
        headers
            .set("Authorization", &format!("Bearer {token}"))
            .map_err(|_| unavailable())?;
        headers.set("Accept", "application/json")?;
        let mut init = RequestInit::new();
        init.with_method(Method::Get)
            .with_headers(headers)
            .with_redirect(RequestRedirect::Manual)
            .with_cache(CacheMode::NoStore);
        let request = Request::new_with_init(url.as_str(), &init).map_err(|_| unavailable())?;
        let controller = AbortController::default();
        let signal = controller.signal();
        let work = async {
            let mut response = Fetch::Request(request)
                .send_with_signal(&signal)
                .await
                .map_err(|_| unavailable())?;
            if response.status_code() == 404 {
                return fail(404, "No matching order for this customer.");
            }
            if response.status_code() != 200 {
                return Err(unavailable());
            }
            let mut bytes = Vec::new();
            let mut stream = response.stream().map_err(|_| unavailable())?;
            while let Some(chunk) = stream.next().await {
                let chunk = chunk.map_err(|_| unavailable())?;
                if bytes.len() + chunk.len() > 32768 {
                    return Err(unavailable());
                }
                bytes.extend_from_slice(&chunk);
            }
            if String::from_utf8_lossy(&bytes).contains(&token) {
                return Err(unavailable());
            }
            serde_json::from_slice::<Value>(&bytes).map_err(|_| unavailable())
        };
        let result = match select(
            std::pin::pin!(work),
            std::pin::pin!(Delay::from(Duration::from_secs(6))),
        )
        .await
        {
            Either::Left((answer, _)) => answer,
            Either::Right(_) => Err(unavailable()),
        };
        controller.abort();
        result
    }
}

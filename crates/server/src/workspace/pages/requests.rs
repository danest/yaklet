//! A page's requests with the vault's keys (step 4, `docs/pages.md`): a
//! page says in its `yaklet.json` which secret it would send where; an
//! owner or admin allows that, for its version as it is; and then, asked
//! through the app showing it as whoever's looking, yaklet makes the
//! request, putting the secret where the page wrote `{{NAME}}`, and gives
//! back what came, with the secret taken out. The page never sees it.

use base64::Engine;
use futures_util::StreamExt;
use futures_util::future::{Either, select};
use yaklet_protocol::pages::{
    MAX_PAGE_FETCH_ANSWER_BYTES, PAGE_ASKS_PATH, PageAsk, PageAsks, PageFetch, PageFetched,
    page_fetch_allowed, read_page_asks,
};

use super::*;

/// How long a request has to answer.
const PAGE_FETCH_WAIT: std::time::Duration = std::time::Duration::from_secs(15);
/// How many requests someone's page makes in ten seconds, and a page, for
/// everyone looking at it, in a minute: so a page asking in a loop, or open
/// on many screens, doesn't run up the account its secret is for.
const PAGE_FETCHES_PER_10S: u32 = 30;
const PAGE_FETCHES_PER_MINUTE: u32 = 120;

#[derive(Deserialize)]
struct AllowedRow {
    version: i64,
    asks: String,
    allowed_by: String,
    allowed_at_ms: i64,
}

impl Workspace {
    /// What a page asks of the vault, as its current version says, and
    /// whether it's allowed, for whoever sees it.
    pub(in crate::workspace) async fn page_asks(
        &self,
        caller: &Identity,
        page_id: &str,
    ) -> Api<PageAsks> {
        let (row, _) = self.seen_page(caller, page_id)?;
        let (asks, mut problems) = self.asked(&row).await?;
        let allowed = self.allowed_row(&row.id)?;
        for ask in &asks {
            if self.secret_value(&ask.secret)?.is_none() {
                problems.push(format!("{}: the vault has no such secret.", ask.secret));
            }
        }
        let current = allowed.as_ref().is_some_and(|allowed| {
            allowed.version == row.version && same_asks(&allowed.asks, &asks)
        });
        Ok(PageAsks {
            allowed: current && problems.is_empty(),
            allowed_by: allowed.as_ref().map(|allowed| allowed.allowed_by.clone()),
            allowed_at_ms: allowed.as_ref().map(|allowed| allowed.allowed_at_ms),
            allowed_version: allowed.as_ref().map(|allowed| allowed.version as u32),
            asks,
            problems,
        })
    }

    /// Allows what a page asks, for its version as it is: owners and
    /// admins, outside an archived channel, when it's all as it should be.
    pub(in crate::workspace) async fn allow_page_asks(
        &self,
        caller: &Identity,
        page_id: &str,
    ) -> Api<PageAsks> {
        let (row, channel) = self.seen_page(caller, page_id)?;
        if caller.guest || !caller.role.unwrap_or_default().manages_people() {
            return fail(
                403,
                "Only owners and admins allow a page to use the vault's keys.",
            );
        }
        if channel.archived {
            return fail(403, &format!("#{} is archived.", channel.name));
        }
        let asked = self.page_asks(caller, page_id).await?;
        if asked.asks.is_empty() {
            return fail(
                400,
                "This page doesn't ask for anything in its yaklet.json.",
            );
        }
        if let Some(problem) = asked.problems.first() {
            return fail(400, problem);
        }
        // Reading its files waited: still the version that was read.
        let Some(now) = self.page_row(&row.id)? else {
            return fail(404, "That page is gone.");
        };
        if now.version != row.version {
            return fail(409, "The page changed just now. Look again, then allow it.");
        }
        let asks =
            serde_json::to_string(&asked.asks).map_err(|error| Failure(500, error.to_string()))?;
        self.sql.exec(
            "INSERT INTO page_approvals (page_id, version, asks, allowed_by, allowed_at_ms)
             VALUES (?, ?, ?, ?, ?)
             ON CONFLICT (page_id) DO UPDATE SET version = excluded.version,
                asks = excluded.asks, allowed_by = excluded.allowed_by,
                allowed_at_ms = excluded.allowed_at_ms",
            vec![
                row.id.clone().into(),
                row.version.into(),
                asks.into(),
                caller.user_id.clone().into(),
                now_ms().into(),
            ],
        )?;
        self.page_asks(caller, page_id).await
    }

    /// Takes away what a page was allowed: owners and admins.
    pub(in crate::workspace) fn forbid_page_asks(
        &self,
        caller: &Identity,
        page_id: &str,
    ) -> Api<()> {
        let (row, _) = self.seen_page(caller, page_id)?;
        if caller.guest || !caller.role.unwrap_or_default().manages_people() {
            return fail(403, "Only owners and admins change what a page may use.");
        }
        self.sql.exec(
            "DELETE FROM page_approvals WHERE page_id = ?",
            vec![row.id.into()],
        )?;
        Ok(())
    }

    /// A page's request, for whoever's looking at it, if it's what the page
    /// was allowed for the version it is: made, with the secret put where
    /// the page wrote its name, and what came back, the secret taken out.
    pub(in crate::workspace) async fn page_fetch(
        &self,
        caller: &Identity,
        page_id: &str,
        fetch: PageFetch,
    ) -> Api<PageFetched> {
        let (row, _) = self.seen_page(caller, page_id)?;
        let Some(allowed) = self.allowed_row(&row.id)? else {
            return fail(
                403,
                "This page hasn't been allowed to make requests. An owner or admin allows what \
                 its yaklet.json asks, in its bar.",
            );
        };
        if allowed.version != row.version {
            return fail(
                403,
                "This page changed since an owner or admin allowed its requests. They allow it \
                 again, in its bar.",
            );
        }
        let asks: Vec<PageAsk> = serde_json::from_str(&allowed.asks).unwrap_or_default();
        let secret = page_fetch_allowed(&asks, &fetch).map_err(|problem| Failure(403, problem))?;
        self.page_fetch_allowance(&caller.user_id, &row.id)?;
        let value = match &secret {
            Some(name) => match self.secret_value(name)? {
                Some(value) => Some(value),
                None => return fail(409, &format!("The vault has no {name} any more.")),
            },
            None => None,
        };
        let fill = |text: &str, encode: bool| match (&secret, &value) {
            (Some(name), Some(value)) => {
                let put = if encode {
                    url::form_urlencoded::byte_serialize(value.as_bytes()).collect::<String>()
                } else {
                    value.clone()
                };
                fill_secret(text, name, &put)
            }
            _ => text.to_string(),
        };
        let method = fetch
            .method
            .as_deref()
            .unwrap_or("GET")
            .trim()
            .to_ascii_uppercase();
        let headers = Headers::new();
        for (name, header) in &fetch.headers {
            headers.set(name, &fill(header, false))?;
        }
        let mut init = RequestInit::new();
        init.with_method(Method::from(method));
        init.with_headers(headers);
        // A redirect isn't followed: it could lead anywhere, with the secret.
        init.with_redirect(RequestRedirect::Manual);
        if let Some(body) = &fetch.body {
            init.with_body(Some(wasm_bindgen::JsValue::from_str(body)));
        }
        let request = Request::new_with_init(&fill(&fetch.url, true), &init)?;
        let controller = AbortController::default();
        let signal = controller.signal();
        let work = async {
            let mut response = Fetch::Request(request)
                .send_with_signal(&signal)
                .await
                .ok()?;
            let mut bytes: Vec<u8> = Vec::new();
            let mut cut = false;
            if let Ok(mut stream) = response.stream() {
                while let Some(chunk) = stream.next().await {
                    let chunk = chunk.ok()?;
                    if bytes.len() + chunk.len() > MAX_PAGE_FETCH_ANSWER_BYTES {
                        cut = true;
                        break;
                    }
                    bytes.extend_from_slice(&chunk);
                }
            }
            Some((response, bytes, cut))
        };
        let work = std::pin::pin!(work);
        let late = std::pin::pin!(Delay::from(PAGE_FETCH_WAIT));
        let answered = match select(work, late).await {
            Either::Left((answered, _)) => answered,
            Either::Right(_) => None,
        };
        controller.abort();
        let Some((response, bytes, cut)) = answered else {
            return fail(
                502,
                "That request didn't answer in time, or couldn't be made.",
            );
        };
        if cut {
            return fail(413, "What came back is over 1 MB, more than a page gets.");
        }
        // Whatever form the secret came back in, taken out.
        let hide = |text: String| match &value {
            Some(value) => hide_secret(&text, value, secret.as_deref().unwrap_or_default()),
            None => text,
        };
        let content_type = response.headers().get("Content-Type")?.map(&hide);
        let location = response.headers().get("Location")?.map(&hide);
        let (body, base64) = match String::from_utf8(bytes) {
            Ok(text) => (hide(text), false),
            Err(error) => {
                let bytes = error.into_bytes();
                let leaked = value.as_ref().is_some_and(|value| {
                    !value.is_empty()
                        && bytes
                            .windows(value.len())
                            .any(|window| window == value.as_bytes())
                });
                if leaked {
                    return fail(
                        502,
                        "What came back had the secret in it, so it isn't given.",
                    );
                }
                (
                    base64::engine::general_purpose::STANDARD.encode(bytes),
                    true,
                )
            }
        };
        Ok(PageFetched {
            status: response.status_code(),
            content_type,
            location,
            body,
            base64,
        })
    }

    /// That `who` hasn't had their page make too many requests lately, nor
    /// the page, for everyone.
    fn page_fetch_allowance(&self, who: &str, page_id: &str) -> Api<()> {
        let now = now_ms();
        let mut passed = self.page_data_passed.borrow_mut();
        let mut within = |key: String, span: i64, most: u32| {
            let (began, count) = passed.entry(key).or_insert((now, 0));
            if now - *began >= span {
                *began = now;
                *count = 0;
            }
            *count += 1;
            *count <= most
        };
        let mine = within(
            format!("fetch:{who}:{page_id}"),
            10_000,
            PAGE_FETCHES_PER_10S,
        );
        let page = within(format!("fetch:{page_id}"), 60_000, PAGE_FETCHES_PER_MINUTE);
        if !mine || !page {
            return fail(429, "This page is making requests too often. Slow down.");
        }
        Ok(())
    }

    /// What a page's version asks, from its `yaklet.json`, and what's
    /// wrong with it.
    async fn asked(&self, row: &PageRow) -> Api<(Vec<PageAsk>, Vec<String>)> {
        let files = self.version_files(&row.id, row.version as u32)?;
        let Some(file) = files.iter().find(|file| file.path == PAGE_ASKS_PATH) else {
            return Ok((Vec::new(), Vec::new()));
        };
        let bytes = self.page_bytes(&row.id, &file.hash).await?;
        Ok(read_page_asks(&bytes))
    }

    fn allowed_row(&self, page_id: &str) -> Api<Option<AllowedRow>> {
        Ok(self
            .sql
            .exec(
                "SELECT version, asks, allowed_by, allowed_at_ms FROM page_approvals
                 WHERE page_id = ?",
                vec![page_id.into()],
            )?
            .to_array()?
            .pop())
    }
}

/// Whether what was allowed is what's asked now.
fn same_asks(allowed: &str, asks: &[PageAsk]) -> bool {
    serde_json::from_str::<Vec<PageAsk>>(allowed).is_ok_and(|allowed| allowed == asks)
}

/// `text` with `{{NAME}}` (spaced or not) as `value`.
fn fill_secret(text: &str, name: &str, value: &str) -> String {
    let mut filled = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            break;
        };
        filled.push_str(&rest[..start]);
        if after[..end].trim() == name {
            filled.push_str(value);
        } else {
            filled.push_str(&rest[start..start + 2 + end + 2]);
        }
        rest = &after[end + 2..];
    }
    filled.push_str(rest);
    filled
}

/// `text` with `value` taken out wherever it is, as it is or encoded for
/// an address or as JSON writes it, as `[NAME]`.
fn hide_secret(text: &str, value: &str, name: &str) -> String {
    if value.is_empty() {
        return text.to_string();
    }
    let mut forms = vec![value.to_string()];
    forms.push(url::form_urlencoded::byte_serialize(value.as_bytes()).collect());
    if let Ok(json) = serde_json::to_string(value) {
        forms.push(json.trim_matches('"').to_string());
    }
    let mut hidden = text.to_string();
    for form in forms.iter().filter(|form| !form.is_empty()) {
        hidden = hidden.replace(form.as_str(), &format!("[{name}]"));
    }
    hidden
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn secrets_go_where_named_and_come_back_hidden() {
        assert_eq!(
            fill_secret("Bearer {{ KEY }} and {{OTHER}}", "KEY", "s3cr3t"),
            "Bearer s3cr3t and {{OTHER}}"
        );
        assert_eq!(fill_secret("no {{ end", "KEY", "x"), "no {{ end");
        assert_eq!(
            hide_secret("got s3cr/t and s3cr%2Ft", "s3cr/t", "KEY"),
            "got [KEY] and [KEY]"
        );
        assert_eq!(
            hide_secret(r#"{"echo":"a\"b"}"#, r#"a"b"#, "KEY"),
            r#"{"echo":"[KEY]"}"#
        );
        assert_eq!(hide_secret("abc", "", "KEY"), "abc");
    }

    proptest! {
        // However the secret's written into what comes back (as it is, for
        // an address, or as JSON), it's never there after.
        #[test]
        fn fuzzed_secrets_never_come_back(value in "[ -~]{8,30}", before in "[ -~]{0,20}", after in "[ -~]{0,20}") {
            let encoded: String = url::form_urlencoded::byte_serialize(value.as_bytes()).collect();
            let json = serde_json::to_string(&value).unwrap();
            for form in [value.clone(), encoded, json.trim_matches('"').to_string()] {
                let hidden = hide_secret(&format!("{before}{form}{after}"), &value, "KEY");
                prop_assert!(!hidden.contains(&value), "{hidden}");
            }
        }
    }
}

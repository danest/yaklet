//! A page's requests with the vault's keys (step 4, `docs/pages.md`): a
//! page says in its `yaklet.json` which secret it would send where (an
//! address it starts, its methods, and the header or query parameter it
//! goes in); an owner or admin allows that, for its version as they saw
//! it; and then, asked through the app showing it as whoever's looking,
//! yaklet makes each request that matches, puts the secret where the ask
//! says (the page never names it), and gives back what came, with the
//! secret taken out as well as it can be. The page never sees it.
//!
//! - **Who:** anyone who sees the page but a guest; anything but a GET,
//!   only whoever can say something in its channel (not an archived one).
//! - **How much:** 30 requests in ten seconds per person and page, 120 a
//!   minute per page, and a few at once in the workspace, each holding its
//!   answer (up to 1 MB) in memory for a moment.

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
/// How many requests the workspace makes at once, for all its pages.
const PAGE_FETCHES_AT_ONCE: usize = 6;

#[derive(Deserialize)]
struct AllowedRow {
    version: i64,
    asks: String,
    allowed_by: String,
    allowed_at_ms: i64,
}

/// Allowing what a page asks: the version an owner or admin saw it at,
/// which is what's allowed, and nothing it was changed to since.
#[derive(Deserialize)]
pub(in crate::workspace) struct AllowPage {
    version: u32,
}

/// A request under way: while it's held, it counts toward those at once.
struct Fetching<'a>(&'a Cell<usize>);

impl Drop for Fetching<'_> {
    fn drop(&mut self) {
        self.0.set(self.0.get().saturating_sub(1));
    }
}

impl Workspace {
    /// What a page asks of the vault, as its current version says, and
    /// whether it's allowed, for whoever sees it but a guest.
    pub(in crate::workspace) async fn page_asks(
        &self,
        caller: &Identity,
        page_id: &str,
    ) -> Api<PageAsks> {
        if caller.guest {
            return fail(403, "Guests don't see what pages ask of the vault.");
        }
        let (row, _) = self.seen_page(caller, page_id)?;
        let (asks, mut problems) = self.asked(&row).await?;
        for ask in &asks {
            if !self.vault_has(&ask.secret)? {
                problems.push(format!("{}: the vault has no such secret.", ask.secret));
            }
        }
        let allowed = self.allowed_row(&row.id)?;
        let current = allowed.as_ref().is_some_and(|allowed| {
            allowed.version == row.version && same_asks(&allowed.asks, &asks)
        });
        Ok(PageAsks {
            allowed: current && problems.is_empty(),
            allowed_by: allowed.as_ref().map(|allowed| allowed.allowed_by.clone()),
            allowed_at_ms: allowed.as_ref().map(|allowed| allowed.allowed_at_ms),
            allowed_version: allowed.as_ref().map(|allowed| allowed.version as u32),
            version: row.version as u32,
            asks,
            problems,
        })
    }

    /// Allows what a page asks, at the version an owner or admin saw it at
    /// (refused if it's changed since): owners and admins, outside an
    /// archived channel, when it's all as it should be.
    pub(in crate::workspace) async fn allow_page_asks(
        &self,
        caller: &Identity,
        page_id: &str,
        allow: AllowPage,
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
        let changed = || {
            fail(
                409,
                "The page has changed since you looked. Look again, then allow it.",
            )
        };
        if allow.version != row.version as u32 {
            return changed();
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
        // Reading its files waited: still the version that was seen.
        if self
            .page_row(&row.id)?
            .is_none_or(|now| now.version as u32 != allow.version)
        {
            return changed();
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
                (allow.version as i64).into(),
                asks.into(),
                caller.user_id.clone().into(),
                now_ms().into(),
            ],
        )?;
        self.page_asks(caller, page_id).await
    }

    /// Takes away what a page was allowed: owners and admins, even in an
    /// archived channel.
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
    /// was allowed for the version it is: made, with the secret where the
    /// ask says, and what came back, the secret taken out.
    pub(in crate::workspace) async fn page_fetch(
        &self,
        caller: &Identity,
        page_id: &str,
        fetch: PageFetch,
    ) -> Api<PageFetched> {
        if caller.guest {
            return fail(
                403,
                "Guests' pages don't make requests with the vault's keys.",
            );
        }
        let (row, channel) = self.seen_page(caller, page_id)?;
        let method = fetch
            .method
            .as_deref()
            .unwrap_or("GET")
            .trim()
            .to_ascii_uppercase();
        // Changing something, through the page: whoever can say something
        // in its channel.
        if method != "GET" {
            self.writable_channel(&channel.id, &caller.user_id)?;
        }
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
        let (ask, mut url) = page_fetch_allowed(&asks, &fetch, crate::dev_tools(&self.env))
            .map_err(|problem| Failure(403, problem))?;
        let ask = &asks[ask];
        self.page_fetch_allowance(&caller.user_id, &row.id)?;
        let Some(value) = self.secret_value(&ask.secret)? else {
            return fail(409, &format!("The vault has no {} any more.", ask.secret));
        };
        // Where the ask says: a header (after its prefix), or the query.
        let headers = Headers::new();
        for (name, header) in &fetch.headers {
            if ask
                .header
                .as_ref()
                .is_none_or(|placed| !placed.eq_ignore_ascii_case(name))
            {
                headers.set(name, header)?;
            }
        }
        if let Some(header) = &ask.header {
            if value.contains(['\r', '\n']) {
                return fail(
                    409,
                    &format!(
                        "{} has more than one line, so it can't go in a header.",
                        ask.secret
                    ),
                );
            }
            headers.set(
                header,
                &format!("{}{value}", ask.prefix.as_deref().unwrap_or_default()),
            )?;
        }
        if let Some(query) = &ask.query {
            let kept: Vec<(String, String)> = url
                .query_pairs()
                .filter(|(name, _)| name != query)
                .map(|(name, value)| (name.into_owned(), value.into_owned()))
                .collect();
            url.query_pairs_mut()
                .clear()
                .extend_pairs(kept)
                .append_pair(query, &value);
        }
        let mut init = RequestInit::new();
        init.with_method(Method::from(method));
        init.with_headers(headers);
        // A redirect isn't followed: it could lead anywhere, with the secret.
        init.with_redirect(RequestRedirect::Manual);
        if let Some(body) = &fetch.body {
            init.with_body(Some(wasm_bindgen::JsValue::from_str(body)));
        }
        let request = Request::new_with_init(url.as_str(), &init)?;
        let _fetching = self.page_fetching()?;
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
        let forms = secret_forms(&value);
        let hide = |text: String| hide_secret(&text, &forms, &ask.secret);
        let content_type = response.headers().get("Content-Type")?.map(hide);
        let location = response.headers().get("Location")?.map(hide);
        let (body, base64) = match String::from_utf8(bytes) {
            Ok(text) => (hide(text), false),
            Err(error) => {
                let bytes = error.into_bytes();
                if forms
                    .iter()
                    .any(|form| has_ignoring_case(&bytes, form.as_bytes()))
                {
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

    /// A turn to make a request, of the few the workspace makes at once.
    fn page_fetching(&self) -> Api<Fetching<'_>> {
        if self.page_fetching.get() >= PAGE_FETCHES_AT_ONCE {
            return fail(
                503,
                "Pages are making a lot of requests just now. Try again in a moment.",
            );
        }
        self.page_fetching.set(self.page_fetching.get() + 1);
        Ok(Fetching(&self.page_fetching))
    }

    /// That `who` hasn't had their page make too many requests lately, nor
    /// the page, for everyone: one person's own limit is spent before the
    /// page's, so one can't use up everyone's.
    fn page_fetch_allowance(&self, who: &str, page_id: &str) -> Api<()> {
        let now = now_ms();
        let mut passed = self.page_fetch_passed.borrow_mut();
        if passed.len() > 2000 {
            passed.retain(|_, (began, _)| now - *began < 60_000);
        }
        let mut within = |key: String, span: i64, most: u32| {
            let (began, count) = passed.entry(key).or_insert((now, 0));
            if now - *began >= span {
                *began = now;
                *count = 0;
            }
            *count += 1;
            *count <= most
        };
        let slow_down = || fail(429, "This page is making requests too often. Slow down.");
        if !within(format!("{who}:{page_id}"), 10_000, PAGE_FETCHES_PER_10S) {
            return slow_down();
        }
        if !within(page_id.to_string(), 60_000, PAGE_FETCHES_PER_MINUTE) {
            return slow_down();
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
        Ok(read_page_asks(&bytes, crate::dev_tools(&self.env)))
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

    /// Whether the vault has a secret by this name, without opening it.
    fn vault_has(&self, name: &str) -> Api<bool> {
        Ok(self.count(
            "SELECT COUNT(*) AS n FROM vault WHERE name = ?",
            vec![name.into()],
        )? > 0)
    }
}

/// Whether what was allowed is what's asked now.
fn same_asks(allowed: &str, asks: &[PageAsk]) -> bool {
    serde_json::from_str::<Vec<PageAsk>>(allowed).is_ok_and(|allowed| allowed == asks)
}

/// The forms a secret could come back in, longest first: as it is, encoded
/// for an address (as a form does, and every character), as JSON writes it
/// (and with its slashes escaped), in base64 (each way), and each of its
/// lines, if it has several. Taking them out is as well as it can be: an
/// API can say a secret back some other way, so allow only those that
/// don't say it back at all.
fn secret_forms(value: &str) -> Vec<String> {
    let mut forms = vec![value.to_string()];
    forms.push(url::form_urlencoded::byte_serialize(value.as_bytes()).collect());
    // Every character but letters and digits encoded, and as JavaScript's
    // encodeURIComponent does.
    for kept in [&b"-._~"[..], &b"-_.!~*'()"[..]] {
        forms.push(
            value
                .bytes()
                .map(|b| {
                    if b.is_ascii_alphanumeric() || kept.contains(&b) {
                        (b as char).to_string()
                    } else {
                        format!("%{b:02X}")
                    }
                })
                .collect(),
        );
    }
    if let Ok(json) = serde_json::to_string(value) {
        let json = json.trim_matches('"').to_string();
        forms.push(json.replace('/', "\\/"));
        forms.push(json);
    }
    let engines = [
        base64::engine::general_purpose::STANDARD,
        base64::engine::general_purpose::URL_SAFE,
        base64::engine::general_purpose::STANDARD_NO_PAD,
        base64::engine::general_purpose::URL_SAFE_NO_PAD,
    ];
    for engine in engines {
        forms.push(engine.encode(value));
    }
    forms.extend(
        value
            .lines()
            .map(str::trim)
            .filter(|line| line.len() >= 8 && *line != value)
            .map(str::to_string),
    );
    forms.retain(|form| !form.is_empty());
    forms.sort_by_key(|form| std::cmp::Reverse(form.len()));
    forms.dedup();
    forms
}

/// `text` with each of the secret's `forms` taken out, whatever their
/// letters' case, as `[NAME]`.
fn hide_secret(text: &str, forms: &[String], name: &str) -> String {
    let mut hidden = text.to_string();
    for form in forms {
        hidden = replace_ignoring_case(&hidden, form, &format!("[{name}]"));
    }
    hidden
}

/// `text` with `form` (whatever its letters' case) as `with`.
fn replace_ignoring_case(text: &str, form: &str, with: &str) -> String {
    if form.is_empty() {
        return text.to_string();
    }
    // Lowering ASCII letters keeps every character where it was.
    let lower = text.to_ascii_lowercase();
    let form = form.to_ascii_lowercase();
    let mut replaced = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(found) = lower[at..].find(&form) {
        replaced.push_str(&text[at..at + found]);
        replaced.push_str(with);
        at += found + form.len();
    }
    replaced.push_str(&text[at..]);
    replaced
}

/// Whether `bytes` has `form` in it, whatever its letters' case.
fn has_ignoring_case(bytes: &[u8], form: &[u8]) -> bool {
    !form.is_empty()
        && bytes
            .windows(form.len())
            .any(|window| window.eq_ignore_ascii_case(form))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn a_secret_comes_back_hidden_in_any_form_it_s_written() {
        let value = "Sk/Live+Test==9";
        let forms = secret_forms(value);
        let base64 = base64::engine::general_purpose::STANDARD.encode(value);
        for said in [
            format!("token {value}"),
            format!("token {}", value.to_ascii_lowercase()),
            "token Sk%2FLive%2BTest%3D%3D9".to_string(),
            "token sk%2flive%2btest%3d%3d9".to_string(),
            r#"{"t":"Sk\/Live+Test==9"}"#.to_string(),
            format!("token {base64}"),
        ] {
            let hidden = hide_secret(&said, &forms, "KEY");
            assert!(hidden.contains("[KEY]"), "{said} → {hidden}");
            assert!(
                !hidden.to_ascii_lowercase().contains("live+test"),
                "{said} → {hidden}"
            );
        }
        assert_eq!(hide_secret("nothing", &forms, "KEY"), "nothing");
        let lines = secret_forms("-----BEGIN-----\nabcdefghijkl\n-----END-----");
        assert!(lines.contains(&"abcdefghijkl".to_string()));
    }

    proptest! {
        // However the secret's written into what comes back (as it is, any
        // case, for an address, as JSON, in base64), it's never there after.
        #[test]
        fn fuzzed_secrets_never_come_back(value in "[ -~]{8,30}", before in "[ -~]{0,20}", after in "[ -~]{0,20}") {
            let forms = secret_forms(&value);
            let encoded: String = url::form_urlencoded::byte_serialize(value.as_bytes()).collect();
            let json = serde_json::to_string(&value).unwrap();
            let base64 = base64::engine::general_purpose::STANDARD.encode(&value);
            for form in [value.clone(), value.to_ascii_uppercase(), encoded, json.trim_matches('"').to_string(), base64] {
                let hidden = hide_secret(&format!("{before}{form}{after}"), &forms, "KEY");
                prop_assert!(!hidden.to_ascii_lowercase().contains(&value.to_ascii_lowercase()), "{}", hidden);
            }
        }
    }
}

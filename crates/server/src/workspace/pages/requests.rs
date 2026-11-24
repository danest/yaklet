//! A page's requests with the vault's keys (step 4, `docs/pages.md`): a
//! page says in its `yaklet.json` which secret it would send where (an
//! address it starts, its methods, and the header or query parameter it
//! goes in); an owner or admin allows that, for its version as they saw
//! it; and then, asked through the app showing it as whoever's looking,
//! yaklet makes each request that matches, puts the secret where the ask
//! says (the page never names it), and gives back what came, unless it has
//! the secret in it, in any form that can be told: then nothing. The page
//! never sees it.
//!
//! - **Who:** anyone who sees the page but a guest; anything but a GET,
//!   only whoever can say something in its channel (not an archived one).
//! - **Which secrets:** only ones too long and varied to guess, as anything
//!   that says back what a page sends could tell it whether it guessed it.
//! - **How much:** 30 requests in ten seconds and 40 a minute per person and
//!   page, 120 a minute per page, two at once per person, and a few at once
//!   in the workspace, each holding its answer (up to 1 MB) for a moment.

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
const PAGE_FETCHES_PER_PERSON_MINUTE: u32 = 40;
const PAGE_FETCHES_PER_MINUTE: u32 = 120;
/// How many requests the workspace makes at once, for all its pages, and
/// for one person.
const PAGE_FETCHES_AT_ONCE: usize = 6;
const PAGE_FETCHES_AT_ONCE_EACH: usize = 2;
/// The shortest a secret a page sends can be, and the fewest different
/// characters it has.
const PAGE_SECRET_LEAST_CHARS: usize = 20;
const PAGE_SECRET_LEAST_DIFFERENT: usize = 10;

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

/// A request under way: while it's held, it counts toward those at once, in
/// the workspace and for whoever asked.
struct Fetching<'a> {
    all: &'a Cell<usize>,
    each: &'a RefCell<HashMap<String, usize>>,
    who: String,
}

impl Drop for Fetching<'_> {
    fn drop(&mut self) {
        self.all.set(self.all.get().saturating_sub(1));
        let mut each = self.each.borrow_mut();
        if let Some(count) = each.get_mut(&self.who) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                each.remove(&self.who);
            }
        }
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
            match self.secret_value(&ask.secret)? {
                None => problems.push(format!("{}: the vault has no such secret.", ask.secret)),
                Some(value) => {
                    if let Some(problem) = page_secret_problem(&value) {
                        problems.push(format!("{}: {problem}", ask.secret));
                    }
                }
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
        if let Some(problem) = page_secret_problem(&value) {
            return fail(409, &format!("{}: {problem}", ask.secret));
        }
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
        let _fetching = self.page_fetching(&caller.user_id)?;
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
        // Nothing with the secret in it, in any form that can be told, nor
        // anything in a charset it could pass in unseen: refused whole, so
        // there's nothing to piece together, nor to guess at.
        let refuse = || {
            fail(
                502,
                "What came back had the secret in it, or was in a charset other than UTF-8, so \
                 it isn't given.",
            )
        };
        let content_type = response.headers().get("Content-Type")?;
        let location = response.headers().get("Location")?;
        if content_type
            .as_deref()
            .is_some_and(|kind| !utf8_or_none(kind))
        {
            return refuse();
        }
        let shown = [content_type.as_deref(), location.as_deref()];
        if reveals(&bytes, &value)
            || shown
                .into_iter()
                .flatten()
                .any(|said| reveals(said.as_bytes(), &value))
        {
            return refuse();
        }
        let (body, base64) = match String::from_utf8(bytes) {
            Ok(text) => (text, false),
            Err(error) => (
                base64::engine::general_purpose::STANDARD.encode(error.into_bytes()),
                true,
            ),
        };
        Ok(PageFetched {
            status: response.status_code(),
            content_type,
            location,
            body,
            base64,
        })
    }

    /// A turn to make a request, of the few the workspace makes at once,
    /// and the two each person does.
    fn page_fetching(&self, who: &str) -> Api<Fetching<'_>> {
        let mine = self
            .page_fetching_each
            .borrow()
            .get(who)
            .copied()
            .unwrap_or(0);
        if self.page_fetching.get() >= PAGE_FETCHES_AT_ONCE || mine >= PAGE_FETCHES_AT_ONCE_EACH {
            return fail(
                503,
                "Pages are making a lot of requests just now. Try again in a moment.",
            );
        }
        self.page_fetching.set(self.page_fetching.get() + 1);
        *self
            .page_fetching_each
            .borrow_mut()
            .entry(who.to_string())
            .or_insert(0) += 1;
        Ok(Fetching {
            all: &self.page_fetching,
            each: &self.page_fetching_each,
            who: who.to_string(),
        })
    }

    /// That `who` hasn't had their page make too many requests lately, nor
    /// the page, for everyone: one person's own minute (well under the
    /// page's) is spent before the page's, so one can't use up everyone's.
    /// Kept in memory: a workspace put away and woken starts them again.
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
        if !within(format!("{who}:{page_id}"), 10_000, PAGE_FETCHES_PER_10S)
            || !within(
                format!("{who}:{page_id}:minute"),
                60_000,
                PAGE_FETCHES_PER_PERSON_MINUTE,
            )
        {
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
}

/// Whether what was allowed is what's asked now.
fn same_asks(allowed: &str, asks: &[PageAsk]) -> bool {
    serde_json::from_str::<Vec<PageAsk>>(allowed).is_ok_and(|allowed| allowed == asks)
}

/// What's wrong with a secret a page would send, if anything: too short or
/// plain to be beyond guessing (whatever says back what a page sends could
/// tell it whether it guessed it), or with spaces at its ends or anything
/// but plain characters in it, which wouldn't go out as it's kept.
fn page_secret_problem(value: &str) -> Option<&'static str> {
    let different: std::collections::BTreeSet<char> = value.chars().collect();
    if value.chars().count() < PAGE_SECRET_LEAST_CHARS
        || different.len() < PAGE_SECRET_LEAST_DIFFERENT
    {
        return Some(
            "a page sends only secrets of 20 characters or more, varied enough not to be guessed.",
        );
    }
    if value.trim() != value || value.chars().any(|c| !(' '..='~').contains(&c)) {
        return Some("a page sends only secrets of one line of plain characters.");
    }
    None
}

/// Whether a kind (a `Content-Type`) says nothing of its charset, or says
/// UTF-8 (or ASCII, which is).
fn utf8_or_none(kind: &str) -> bool {
    kind.split(';').skip(1).all(|part| {
        let Some((name, value)) = part.split_once('=') else {
            return true;
        };
        !name.trim().eq_ignore_ascii_case("charset")
            || matches!(
                value.trim().trim_matches('"').to_ascii_lowercase().as_str(),
                "utf-8" | "utf8" | "us-ascii" | "ascii"
            )
    })
}

/// Whether `bytes` has the secret `value` in it, in any form that can be
/// told: whatever its letters' case; with NULs between its characters (as
/// UTF-16 or UTF-32 write ASCII); after taking away (twice) escapes of
/// addresses (`%2F`), JSON (`\u002B`, `\/`) and HTML (`&#43;`, `&amp;`),
/// with `+` read as a space or as itself; in base64 however it lines up,
/// across lines too; and, for a secret of several lines, any of them. It
/// can't tell everything an API might do to it: allow only APIs that don't
/// say credentials back.
fn reveals(bytes: &[u8], value: &str) -> bool {
    let secret = value.to_ascii_lowercase();
    let lines: Vec<String> = value
        .lines()
        .map(str::trim)
        .filter(|line| line.len() >= 8 && *line != value)
        .map(str::to_ascii_lowercase)
        .collect();
    let found = |text: &str| {
        let lower = text.to_ascii_lowercase();
        lower.contains(&secret)
            || lower.replace('+', " ").contains(&secret)
            || lines.iter().any(|line| lower.contains(line.as_str()))
    };
    let raw = String::from_utf8_lossy(bytes).into_owned();
    let without_nuls: Vec<u8> = bytes.iter().copied().filter(|b| *b != 0).collect();
    let without_nuls = String::from_utf8_lossy(&without_nuls).into_owned();
    let cores = base64_cores(value);
    let encoded = encoded_forms(value);
    for text in [&raw, &without_nuls] {
        if found(text) {
            return true;
        }
        // Encoded as an address is, matched as it is, however the escapes
        // around it line up.
        let lower = text.to_ascii_lowercase();
        if encoded.iter().any(|form| lower.contains(form.as_str())) {
            return true;
        }
        let unwrapped: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        if cores.iter().any(|core| unwrapped.contains(core.as_str())) {
            return true;
        }
        // Each kind of escape read alone, and all of them, then all again:
        // one at a time, as an answer can be big.
        for kinds in [Escapes::JSON, Escapes::ADDRESS, Escapes::HTML, Escapes::ALL] {
            let once = unescaped(text, kinds);
            if found(&once) || found(&unescaped(&once, Escapes::ALL)) {
                return true;
            }
        }
    }
    false
}

/// Which escapes [`unescaped`] reads.
#[derive(Clone, Copy)]
struct Escapes {
    json: bool,
    address: bool,
    html: bool,
}

impl Escapes {
    const JSON: Self = Self {
        json: true,
        address: false,
        html: false,
    };
    const ADDRESS: Self = Self {
        json: false,
        address: true,
        html: false,
    };
    const HTML: Self = Self {
        json: false,
        address: false,
        html: true,
    };
    const ALL: Self = Self {
        json: true,
        address: true,
        html: true,
    };
}

/// The secret as addresses encode it, in lower case: as a form does, every
/// character but letters and digits, and as JavaScript's encodeURIComponent
/// does.
fn encoded_forms(value: &str) -> Vec<String> {
    let mut forms: Vec<String> =
        vec![url::form_urlencoded::byte_serialize(value.as_bytes()).collect()];
    for kept in [&b"-._~"[..], &b"-_.!~*'()"[..]] {
        forms.push(
            value
                .bytes()
                .map(|b| {
                    if b.is_ascii_alphanumeric() || kept.contains(&b) {
                        (b as char).to_string()
                    } else {
                        format!("%{b:02x}")
                    }
                })
                .collect(),
        );
    }
    for form in &mut forms {
        *form = form.to_ascii_lowercase();
    }
    forms
}

/// Pieces of the secret's base64 that don't depend on what's around it,
/// however it lines up (after none, one or two bytes before it), each way
/// of writing base64: what any base64 with the secret in it has.
fn base64_cores(value: &str) -> Vec<String> {
    let engines = [
        base64::engine::general_purpose::STANDARD,
        base64::engine::general_purpose::URL_SAFE,
    ];
    let mut cores = Vec::new();
    for engine in engines {
        for (before, skip) in [(0usize, 0usize), (1, 2), (2, 3)] {
            let mut bytes = vec![0u8; before];
            bytes.extend_from_slice(value.as_bytes());
            let written = engine.encode(&bytes);
            let end = written.trim_end_matches('=').len().saturating_sub(3);
            if end > skip + 8 {
                cores.push(written[skip..end].to_string());
            }
        }
    }
    cores
}

/// `text` with escapes of addresses (`%XX`), JSON (`\uXXXX`, `\/`, `\\`,
/// `\"`) and HTML (`&#NN;`, `&#xNN;`, `&amp;` and the like) read as what
/// they stand for (those of `kinds`), once.
fn unescaped(text: &str, kinds: Escapes) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let hex = |slice: &[u8]| {
        std::str::from_utf8(slice)
            .ok()
            .and_then(|digits| u32::from_str_radix(digits, 16).ok())
    };
    let mut at = 0;
    while at < bytes.len() {
        let rest = &bytes[at..];
        let push_char = |out: &mut Vec<u8>, code: u32| {
            if let Some(c) = char::from_u32(code) {
                let mut buffer = [0u8; 4];
                out.extend_from_slice(c.encode_utf8(&mut buffer).as_bytes());
            }
        };
        if kinds.address
            && rest[0] == b'%'
            && rest.len() >= 3
            && let Some(byte) = hex(&rest[1..3])
        {
            out.push(byte as u8);
            at += 3;
        } else if kinds.json
            && rest.starts_with(b"\\u")
            && rest.len() >= 6
            && let Some(code) = hex(&rest[2..6])
        {
            push_char(&mut out, code);
            at += 6;
        } else if kinds.json && rest[0] == b'\\' && rest.len() >= 2 && b"/\\\"'".contains(&rest[1])
        {
            out.push(rest[1]);
            at += 2;
        } else if kinds.html
            && rest[0] == b'&'
            && let Some(end) = rest.iter().take(12).position(|b| *b == b';')
        {
            let entity = &rest[1..end];
            let code = match entity {
                b"amp" => Some(u32::from(b'&')),
                b"lt" => Some(u32::from(b'<')),
                b"gt" => Some(u32::from(b'>')),
                b"quot" => Some(u32::from(b'"')),
                b"apos" => Some(u32::from(b'\'')),
                [b'#', b'x' | b'X', digits @ ..] => hex(digits),
                [b'#', digits @ ..] => std::str::from_utf8(digits)
                    .ok()
                    .and_then(|d| d.parse().ok()),
                _ => None,
            };
            match code {
                Some(code) => {
                    push_char(&mut out, code);
                    at += end + 1;
                }
                None => {
                    out.push(b'&');
                    at += 1;
                }
            }
        } else {
            out.push(rest[0]);
            at += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const SECRET: &str = "sk_Live/Test+Key=9Abc4Zx";

    #[test]
    fn an_answer_with_the_secret_in_it_in_any_form_is_told() {
        let b64 = |text: &str| base64::engine::general_purpose::STANDARD.encode(text);
        let utf16: Vec<u8> = SECRET.bytes().flat_map(|b| [b, 0]).collect();
        let mut utf16_marked = vec![0xff, 0xfe];
        utf16_marked.extend(&utf16);
        let json_escaped: String = SECRET
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_string()
                } else {
                    format!("\\u{:04X}", c as u32)
                }
            })
            .collect();
        let entities: String = SECRET.chars().map(|c| format!("&#{};", c as u32)).collect();
        let wrapped: String = b64(&format!("user:{SECRET}"))
            .chars()
            .collect::<Vec<_>>()
            .chunks(10)
            .map(|chunk| chunk.iter().collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        for (said, how) in [
            (SECRET.to_string().into_bytes(), "as it is"),
            (SECRET.to_ascii_uppercase().into_bytes(), "in upper case"),
            (utf16, "in UTF-16"),
            (utf16_marked, "in UTF-16, marked"),
            ("sk_Live%2FTest%2BKey%3D9Abc4Zx".into(), "for an address"),
            (
                "sk_live%2ftest%2bkey%3d9abc4zx".into(),
                "for an address, in lower case",
            ),
            ("sk_Live/Test+Key%3D9Abc4Zx".into(), "partly encoded"),
            (
                "sk_Live%252FTest%252BKey%253D9Abc4Zx".into(),
                "encoded twice",
            ),
            (json_escaped.into_bytes(), "every character JSON-escaped"),
            (r#"sk_Live\/Test+Key=9Abc4Zx"#.into(), "with \\/"),
            (entities.into_bytes(), "as HTML entities"),
            (b64(SECRET).into_bytes(), "in base64"),
            (
                b64(&format!("user:{SECRET}")).into_bytes(),
                "in base64, after one byte",
            ),
            (
                b64(&format!("u:{SECRET}")).into_bytes(),
                "in base64, after two",
            ),
            (wrapped.into_bytes(), "in base64, wrapped"),
        ] {
            let around = [b"before ".to_vec(), said, b" after".to_vec()].concat();
            assert!(reveals(&around, SECRET), "{how}");
        }
        assert!(!reveals(b"nothing of it here, sk_Live/Test", SECRET));
        let lines = "-----BEGIN-----\nabcdefghijkl\n-----END-----";
        assert!(reveals(b"...abcdefghijkl...", lines));
    }

    #[test]
    fn only_secrets_beyond_guessing_go_out() {
        assert_eq!(page_secret_problem(SECRET), None);
        for weak in [
            "hunter22",
            "aaaaaaaaaaaaaaaaaaaaaaaa",
            " sk_Live/Test+Key=9Abc4Zx",
            "sk_Live/Test+Key=9Abc4Zx\n2",
            "sk_Lïve/Test+Key=9Abc4Zx",
        ] {
            assert!(page_secret_problem(weak).is_some(), "{weak:?}");
        }
    }

    #[test]
    fn answers_are_in_utf8() {
        for kind in [
            "application/json",
            "text/plain; charset=utf-8",
            "text/html;charset=\"UTF-8\"",
            "application/json; boundary=x",
        ] {
            assert!(utf8_or_none(kind), "{kind}");
        }
        for kind in [
            "application/json; charset=utf-16",
            "text/plain; charset=UTF-16LE",
            "text/plain; charset=iso-8859-1",
        ] {
            assert!(!utf8_or_none(kind), "{kind}");
        }
    }

    proptest! {
        // However the secret's written into what comes back (any case, for
        // an address, as JSON, in base64 however it lines up, in UTF-16),
        // it's told.
        #[test]
        fn fuzzed_secrets_are_always_told(
            value in "[!-~]{20,40}",
            before in "[ -~]{0,20}",
            after in "[ -~]{0,20}",
            pad in 0usize..3,
        ) {
            let encoded: String = url::form_urlencoded::byte_serialize(value.as_bytes()).collect();
            let json = serde_json::to_string(&value).unwrap();
            let base64 = base64::engine::general_purpose::STANDARD.encode(format!("{}{value}", "x".repeat(pad)));
            let utf16: Vec<u8> = value.bytes().flat_map(|b| [b, 0]).collect();
            for form in [value.clone().into_bytes(), value.to_ascii_uppercase().into_bytes(), encoded.into_bytes(), json.into_bytes(), base64.into_bytes(), utf16] {
                let around = [before.as_bytes(), &form, after.as_bytes()].concat();
                prop_assert!(reveals(&around, &value));
            }
        }

        // Reading escapes never fails, whatever it's given.
        #[test]
        fn fuzzed_escapes_are_read(text in "\\PC{0,60}") {
            let _ = unescaped(&text, Escapes::ALL);
            let _ = reveals(text.as_bytes(), "sk_Live/Test+Key=9Abc4Zx");
        }
    }
}

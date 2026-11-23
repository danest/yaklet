//! Web search and reading pages for a workspace's agents, through TinyFish
//! (tinyfish.ai): its Search and Fetch, free within their limits. The key
//! never leaves the server.
//!
//! - **Whose key:** the workspace's own, kept sealed with the vault's key,
//!   or the one whoever runs the server provides as its `TINYFISH_API_KEY`
//!   secret ("use yaklet's" when we host it). Owners and admins choose, on
//!   the Integrations page, and whether agents may search, read pages or
//!   both; it's off until they do.
//! - **Agents' calls:** an agent's yaklet tools ask its owner's app, which
//!   asks here with its session: `POST web/search` and `POST web/pages`.
//!   Guests have no agents, so they can't.
//! - **Use:** each person's searches and pages read are counted by the day
//!   (UTC), for owners and admins to see. TinyFish's own limits apply to
//!   the key's account; when it says they're reached, the agent is told so
//!   plainly. The server's key is shared by every workspace on the server,
//!   so each may use only so much of it a day (`WEB_PROVIDED_DAILY_SEARCHES`
//!   and `WEB_PROVIDED_DAILY_PAGES`), and one can't use it up for the rest.
//! - **Memory:** each page is asked for on its own, and what TinyFish sends
//!   back is read only up to [`MAX_ANSWER_BYTES`], so a huge document can't
//!   take this object, and everyone's connections, down with it.

use futures_util::StreamExt;
use serde_json::{Value, json};
use yaklet_protocol::WebToolSet;
use yaklet_protocol::api::{
    Balance, MAX_WEB_KEY_BYTES, MAX_WEB_PAGES, MAX_WEB_PAGES_CHARS, MAX_WEB_QUERY_CHARS,
    PageFailure, PagesRead, ReadPages, SetWebTools, WebFound, WebPage, WebResult, WebSearch,
    WebSource, WebTools, WebUse,
};

use super::*;

/// The name the workspace's own key is sealed under, apart from the vault's
/// secrets.
const SEALED_KEY_NAME: &str = "web:tinyfish-key";

const SEARCH_URL: &str = "https://api.search.tinyfish.ai";
const FETCH_URL: &str = "https://api.fetch.tinyfish.ai";
/// What's in the key's account's wallet.
const WALLET_URL: &str = "https://agent.tinyfish.ai/v1/wallet";

/// The furthest page of results TinyFish gives.
const LAST_PAGE: u32 = 10;

/// How long a page may take to load, at TinyFish.
const PAGE_TIMEOUT_MS: u32 = 45_000;

/// How long each person's use is kept, in days.
const USE_KEPT_DAYS: i64 = 31;

/// With the server's key, the most searches and pages a day a workspace may
/// use, unless the server says otherwise.
const PROVIDED_DAILY_SEARCHES: u32 = 100;
const PROVIDED_DAILY_PAGES: u32 = 100;

/// The most of TinyFish's answer read for one page, or a search: anything
/// longer is turned away.
const MAX_ANSWER_BYTES: usize = 4 * 1024 * 1024;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Deserialize)]
struct WebRow {
    source: Option<String>,
    key_sealed: Option<String>,
    key_set_at_ms: Option<i64>,
    key_set_by: Option<String>,
    /// What owners and admins let agents do: 1 or 0, 1 when not chosen.
    search_on: Option<i64>,
    pages_on: Option<i64>,
}

impl WebRow {
    /// What owners and admins chose agents may do, key or no key.
    fn chosen(&self) -> WebToolSet {
        WebToolSet {
            search: self.search_on.unwrap_or(1) != 0,
            pages: self.pages_on.unwrap_or(1) != 0,
        }
    }
}

impl Workspace {
    /// The workspace's web search, as `caller` may see it.
    pub(super) fn web_tools(&self, caller: &Identity) -> Api<WebTools> {
        let row = self.web_row()?;
        let source = row.as_ref().map(source_of).unwrap_or_default();
        let own = source == WebSource::Own;
        let manages = caller.role.unwrap_or_default().manages_people();
        let provided = self.provided_web_key().is_some();
        let (searches_today, pages_today) = self.web_used_today()?;
        let (daily_searches, daily_pages) = self.provided_daily();
        let chosen = row
            .as_ref()
            .map(WebRow::chosen)
            .unwrap_or(WebToolSet::all(true));
        Ok(WebTools {
            source,
            on: self.web_on(),
            search: chosen.search,
            pages: chosen.pages,
            provided,
            provided_daily_searches: provided.then_some(daily_searches),
            provided_daily_pages: provided.then_some(daily_pages),
            searches_today,
            pages_today,
            key_set_at_ms: row
                .as_ref()
                .and_then(|row| row.key_set_at_ms)
                .filter(|_| own),
            key_set_by: row
                .as_ref()
                .and_then(|row| row.key_set_by.clone())
                .filter(|_| own),
            used_today: if manages {
                self.web_use_today()?
            } else {
                Vec::new()
            },
        })
    }

    /// Turns web search on or off, changes whose key it uses or what agents
    /// may do with it, and tells everyone connected if their agents' tools
    /// changed.
    pub(super) fn set_web_tools(&self, caller: &Identity, body: SetWebTools) -> Api<WebTools> {
        if !caller.role.unwrap_or_default().manages_people() {
            return fail(403, "Only owners and admins can turn web search on or off.");
        }
        let was = self.web_tool_set();
        let row = self.web_row()?;
        let mut sealed = row.as_ref().and_then(|row| row.key_sealed.clone());
        let mut set_at = row.as_ref().and_then(|row| row.key_set_at_ms);
        let mut set_by = row.as_ref().and_then(|row| row.key_set_by.clone());
        let chosen = row
            .as_ref()
            .map(WebRow::chosen)
            .unwrap_or(WebToolSet::all(true));
        let chosen = WebToolSet {
            search: body.search.unwrap_or(chosen.search),
            pages: body.pages.unwrap_or(chosen.pages),
        };
        if body.source != WebSource::Off {
            self.agents_on()?;
        }
        if body.source != WebSource::Off && !chosen.any() {
            return fail(
                400,
                "Choose what agents can do: search the web, read pages, or both.",
            );
        }
        match body.source {
            WebSource::Off | WebSource::Provided => {
                if body.source == WebSource::Provided && self.provided_web_key().is_none() {
                    return fail(400, "This server doesn’t provide web search.");
                }
                (sealed, set_at, set_by) = (None, None, None);
            }
            WebSource::Own => match body.key.as_deref().map(str::trim) {
                Some(key) if !key.is_empty() => {
                    if !looks_like_key(key) {
                        return fail(400, "That isn’t a TinyFish key.");
                    }
                    sealed = Some(self.seal(SEALED_KEY_NAME, key)?);
                    set_at = Some(now_ms());
                    set_by = Some(caller.user_id.clone());
                }
                _ if sealed.is_none() => {
                    return fail(400, "Paste the workspace’s TinyFish key.");
                }
                _ => {}
            },
        }
        self.sql.exec(
            "INSERT INTO web_tools
                 (id, source, key_sealed, key_set_at_ms, key_set_by, search_on, pages_on)
             VALUES (1, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET source = excluded.source,
                 key_sealed = excluded.key_sealed, key_set_at_ms = excluded.key_set_at_ms,
                 key_set_by = excluded.key_set_by, search_on = excluded.search_on,
                 pages_on = excluded.pages_on",
            vec![
                source_name(body.source).into(),
                sealed.into(),
                set_at.into(),
                set_by.into(),
                i64::from(chosen.search).into(),
                i64::from(chosen.pages).into(),
            ],
        )?;
        let now = self.web_tool_set();
        if now != was {
            let frame = ServerMsg::WebTools { tools: now }.to_json();
            let sockets = self.member_sockets();
            self.trace_sending(&sockets, &frame);
            for (socket, _) in sockets {
                let _ = socket.send_with_str(&frame);
            }
        }
        self.web_tools(caller)
    }

    /// Whether the workspace's agents can search the web or read pages:
    /// it's on, with a key to do it with.
    pub(super) fn web_on(&self) -> bool {
        self.web_tool_set().any()
    }

    /// What the workspace's agents can do with web search now: what owners
    /// and admins chose, while it's on with a key to do it with.
    pub(super) fn web_tool_set(&self) -> WebToolSet {
        // They're agents' tools: off with them.
        if !self.ai().agents {
            return WebToolSet::default();
        }
        let Ok(Some(row)) = self.web_row() else {
            return WebToolSet::default();
        };
        let keyed = match source_of(&row) {
            WebSource::Off => false,
            WebSource::Provided => self.provided_web_key().is_some(),
            WebSource::Own => row.key_sealed.is_some(),
        };
        if keyed {
            row.chosen()
        } else {
            WebToolSet::default()
        }
    }

    /// Searches the web for one of `caller`'s agents.
    pub(super) async fn web_search(&self, caller: &Identity, body: WebSearch) -> Api<WebFound> {
        let query = match checked_query(&body.query) {
            Ok(query) => query,
            Err(problem) => return fail(400, problem),
        };
        let page = body.page.unwrap_or(0).min(LAST_PAGE);
        let (key, source) = self.web_key(caller)?;
        if !self.web_tool_set().search {
            return fail(
                409,
                "Searching the web is off in this workspace: agents may only read pages. An \
                 owner or admin can change that in Integrations.",
            );
        }
        self.within_share(source, 1, 0)?;
        let (search_url, _) = self.web_endpoints();
        let url = Url::parse_with_params(
            &search_url,
            &[("query", query.as_str()), ("page", &page.to_string())],
        )
        .map_err(|_| Failure(500, "The search address can’t be made.".to_string()))?;
        let (status, text) = send(url.as_str(), &key, None).await?;
        if status != 200 {
            return Err(refusal(status, source, &text));
        }
        let Some(results) = search_results(&text) else {
            return fail(
                502,
                "TinyFish’s answer couldn’t be read. Try again in a moment.",
            );
        };
        self.count_web_use(&caller.user_id, 1, 0)?;
        Ok(WebFound { results })
    }

    /// Reads web pages for one of `caller`'s agents, as Markdown: as much
    /// of each as fits in [`MAX_WEB_PAGES_CHARS`] shared between them, from
    /// `from` for one page.
    pub(super) async fn read_pages(&self, caller: &Identity, body: ReadPages) -> Api<PagesRead> {
        let urls = match checked_urls(&body.urls) {
            Ok(urls) => urls,
            Err(problem) => return fail(400, &problem),
        };
        let from = match body.from {
            Some(from) if from > 0 && urls.len() > 1 => {
                return fail(400, "Read on from a point one page at a time.");
            }
            from => from.unwrap_or(0) as usize,
        };
        let (key, source) = self.web_key(caller)?;
        if !self.web_tool_set().pages {
            return fail(
                409,
                "Reading web pages is off in this workspace: agents may only search. An owner \
                 or admin can change that in Integrations.",
            );
        }
        self.within_share(source, 0, urls.len() as u32)?;
        let (_, fetch_url) = self.web_endpoints();
        // Each page on its own, all at once: so one huge page is turned
        // away alone, and what comes back is never more than a page's worth.
        let asks = urls.iter().map(|url| {
            let asked = json!({
                "urls": [url],
                "format": "markdown",
                "per_url_timeout_ms": PAGE_TIMEOUT_MS,
            });
            let (key, fetch_url) = (key.clone(), fetch_url.clone());
            async move { (url.clone(), send(&fetch_url, &key, Some(&asked)).await) }
        });
        let answers = futures_util::future::join_all(asks).await;
        let budget = MAX_WEB_PAGES_CHARS / urls.len();
        let mut read = PagesRead::default();
        let mut refused = None;
        for (url, answer) in answers {
            match answer {
                Ok((200, text)) => match pages_read(&text, from, budget) {
                    Some(one) => {
                        read.pages.extend(one.pages);
                        read.failed.extend(one.failed);
                    }
                    None => read.failed.push(PageFailure {
                        url,
                        reason: "TinyFish’s answer couldn’t be read.".to_string(),
                    }),
                },
                Ok((status, text)) => {
                    let failure = refusal(status, source, &text);
                    // Turned down as a whole, as for a limit: said once.
                    if matches!(status, 401 | 402 | 429) {
                        refused.get_or_insert(failure);
                    } else {
                        read.failed.push(PageFailure {
                            url,
                            reason: failure.1,
                        });
                    }
                }
                Err(Failure(_, said)) => read.failed.push(PageFailure { url, reason: said }),
            }
        }
        if read.pages.is_empty()
            && let Some(refused) = refused
        {
            return Err(refused);
        }
        self.count_web_use(&caller.user_id, 0, read.pages.len() as i64)?;
        Ok(read)
    }

    /// With the server's key, whether the workspace has this much of its
    /// share left today: it's shared with every workspace on the server.
    fn within_share(&self, source: WebSource, searches: u32, pages: u32) -> Api<()> {
        if source != WebSource::Provided {
            return Ok(());
        }
        let (searched, read) = self.web_used_today()?;
        let (daily_searches, daily_pages) = self.provided_daily();
        if searches > 0 && searched + searches > daily_searches {
            return fail(
                429,
                &format!(
                    "This workspace has used its share of the server’s web search for today \
                     ({daily_searches} searches). It starts again at midnight UTC, or an owner \
                     or admin can use the workspace’s own TinyFish key, in Integrations."
                ),
            );
        }
        if pages > 0 && read + pages > daily_pages {
            return fail(
                429,
                &format!(
                    "This workspace has read its share of pages with the server’s key for today \
                     ({daily_pages} pages). It starts again at midnight UTC, or an owner or \
                     admin can use the workspace’s own TinyFish key, in Integrations."
                ),
            );
        }
        Ok(())
    }

    /// The most searches and pages a day a workspace may use of the
    /// server's key.
    fn provided_daily(&self) -> (u32, u32) {
        let setting = |name: &str, default: u32| {
            self.env
                .var(name)
                .ok()
                .and_then(|value| value.to_string().trim().parse().ok())
                .unwrap_or(default)
        };
        (
            setting("WEB_PROVIDED_DAILY_SEARCHES", PROVIDED_DAILY_SEARCHES),
            setting("WEB_PROVIDED_DAILY_PAGES", PROVIDED_DAILY_PAGES),
        )
    }

    /// The key to search with, and whose it is, for `caller`'s agents.
    fn web_key(&self, caller: &Identity) -> Api<(String, WebSource)> {
        if caller.guest {
            return fail(403, "Guests can’t use web search.");
        }
        self.agents_on()?;
        let off = "Web search is off in this workspace. An owner or admin can turn it on in \
                   Integrations.";
        let Some(row) = self.web_row()? else {
            return fail(409, off);
        };
        match source_of(&row) {
            WebSource::Off => fail(409, off),
            WebSource::Provided => match self.provided_web_key() {
                Some(key) => Ok((key, WebSource::Provided)),
                None => fail(
                    409,
                    "This server no longer provides web search. An owner or admin can use the \
                     workspace’s own TinyFish key instead, in Integrations.",
                ),
            },
            WebSource::Own => match row.key_sealed.as_deref() {
                Some(sealed) => Ok((
                    vault::open(&self.vault_cipher()?, SEALED_KEY_NAME, sealed)?,
                    WebSource::Own,
                )),
                None => fail(409, off),
            },
        }
    }

    /// What's in the TinyFish wallet of the workspace's own key, as TinyFish
    /// says: `None` without a key of its own.
    pub(super) async fn tinyfish_balance(&self) -> Api<Option<Balance>> {
        let Some(row) = self.web_row()? else {
            return Ok(None);
        };
        let sealed = match (source_of(&row), row.key_sealed.as_deref()) {
            (WebSource::Own, Some(sealed)) => sealed,
            _ => return Ok(None),
        };
        let key = vault::open(&self.vault_cipher()?, SEALED_KEY_NAME, sealed)?;
        let (said, low) = match balances::within(send(&self.wallet_url(), &key, None)).await {
            Some(Ok((200, text))) => wallet_said(&text),
            Some(Ok((status, _))) => wallet_refused(status),
            Some(Err(_)) => (
                "TinyFish couldn’t be reached to say what’s in its wallet.".to_string(),
                false,
            ),
            None => (
                "TinyFish took too long to say what’s in its wallet.".to_string(),
                false,
            ),
        };
        Ok(Some(Balance {
            integration: "tinyfish".to_string(),
            said,
            low,
        }))
    }

    /// The TinyFish key whoever runs this server provides, if any.
    fn provided_web_key(&self) -> Option<String> {
        self.env
            .secret("TINYFISH_API_KEY")
            .ok()
            .map(|key| key.to_string())
            .filter(|key| !key.trim().is_empty())
    }

    /// Where Search and Fetch are: TinyFish's, or on a development server, a
    /// pretend one on this computer, such as `script/fake-tinyfish`, from
    /// its `TINYFISH_BASE` setting.
    fn web_endpoints(&self) -> (String, String) {
        match self
            .env
            .var("TINYFISH_BASE")
            .ok()
            .map(|base| base.to_string())
        {
            Some(base) if self.trace && sites::on_this_computer(&base) => {
                let base = base.trim_end_matches('/');
                (format!("{base}/search"), format!("{base}/fetch"))
            }
            _ => (SEARCH_URL.to_string(), FETCH_URL.to_string()),
        }
    }

    /// Where TinyFish's wallet is: its own, or on a development server, the
    /// pretend TinyFish's.
    fn wallet_url(&self) -> String {
        match self
            .env
            .var("TINYFISH_BASE")
            .ok()
            .map(|base| base.to_string())
        {
            Some(base) if self.trace && sites::on_this_computer(&base) => {
                format!("{}/v1/wallet", base.trim_end_matches('/'))
            }
            _ => WALLET_URL.to_string(),
        }
    }

    fn web_row(&self) -> Api<Option<WebRow>> {
        Ok(self
            .sql
            .exec(
                "SELECT source, key_sealed, key_set_at_ms, key_set_by, search_on, pages_on
                 FROM web_tools WHERE id = 1",
                None,
            )?
            .to_array::<WebRow>()?
            .pop())
    }

    /// Counts what `user_id`'s agents used, by the day, letting go of days
    /// long past.
    fn count_web_use(&self, user_id: &str, searches: i64, pages: i64) -> Api<()> {
        let today = now_ms().div_euclid(DAY_MS);
        self.sql.exec(
            "INSERT INTO web_use (day, user_id, searches, pages) VALUES (?, ?, ?, ?)
             ON CONFLICT (day, user_id) DO UPDATE SET
                 searches = searches + excluded.searches, pages = pages + excluded.pages",
            vec![today.into(), user_id.into(), searches.into(), pages.into()],
        )?;
        self.sql.exec(
            "DELETE FROM web_use WHERE day < ?",
            vec![(today - USE_KEPT_DAYS).into()],
        )?;
        Ok(())
    }

    /// The whole workspace's searches and pages read today.
    fn web_used_today(&self) -> Api<(u32, u32)> {
        #[derive(Deserialize)]
        struct Totals {
            searches: Option<i64>,
            pages: Option<i64>,
        }
        let totals: Option<Totals> = self
            .sql
            .exec(
                "SELECT SUM(searches) AS searches, SUM(pages) AS pages FROM web_use WHERE day = ?",
                vec![now_ms().div_euclid(DAY_MS).into()],
            )?
            .to_array()?
            .pop();
        let count = |n: Option<i64>| n.unwrap_or(0).clamp(0, u32::MAX as i64) as u32;
        Ok(totals.map_or((0, 0), |totals| {
            (count(totals.searches), count(totals.pages))
        }))
    }

    fn web_use_today(&self) -> Api<Vec<WebUse>> {
        #[derive(Deserialize)]
        struct UseRow {
            user_id: String,
            searches: i64,
            pages: i64,
        }
        let rows: Vec<UseRow> = self
            .sql
            .exec(
                "SELECT user_id, searches, pages FROM web_use WHERE day = ?
                 ORDER BY searches + pages DESC",
                vec![now_ms().div_euclid(DAY_MS).into()],
            )?
            .to_array()?;
        Ok(rows
            .into_iter()
            .map(|row| WebUse {
                user_id: row.user_id,
                searches: row.searches.clamp(0, u32::MAX as i64) as u32,
                pages: row.pages.clamp(0, u32::MAX as i64) as u32,
            })
            .collect())
    }
}

/// Sends a request to TinyFish with `key`: a GET, or a POST of `body`. Its
/// status and what it said, read as it comes and no further than
/// [`MAX_ANSWER_BYTES`].
async fn send(url: &str, key: &str, body: Option<&Value>) -> Api<(u16, String)> {
    let headers = Headers::new();
    headers.set("X-API-Key", key)?;
    let mut init = RequestInit::new();
    match body {
        Some(body) => {
            headers.set("Content-Type", "application/json")?;
            init.with_method(Method::Post);
            init.with_body(Some(wasm_bindgen::JsValue::from_str(&body.to_string())));
        }
        None => {
            init.with_method(Method::Get);
        }
    }
    init.with_headers(headers);
    let request = Request::new_with_init(url, &init)?;
    let mut response = Fetch::Request(request).send().await.map_err(|_| {
        Failure(
            502,
            "TinyFish couldn’t be reached. Try again in a moment.".to_string(),
        )
    })?;
    let mut bytes: Vec<u8> = Vec::new();
    if let Ok(mut stream) = response.stream() {
        while let Some(chunk) = stream.next().await {
            let Ok(chunk) = chunk else { break };
            if bytes.len() + chunk.len() > MAX_ANSWER_BYTES {
                return fail(413, "It’s too big to read here: over 4 MB.");
            }
            bytes.extend_from_slice(&chunk);
        }
    }
    Ok((
        response.status_code(),
        String::from_utf8_lossy(&bytes).into_owned(),
    ))
}

/// Whether `key` could be a TinyFish key: printable ASCII, as it must be to
/// go in a header, and not an address.
fn looks_like_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= MAX_WEB_KEY_BYTES
        && key.bytes().all(|b| b.is_ascii_graphic())
        && !key.contains("://")
}

/// A search as it's sent: one line, trimmed, not empty and not too long.
fn checked_query(query: &str) -> Result<String, &'static str> {
    let query = query
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>();
    let query = query.split_whitespace().collect::<Vec<_>>().join(" ");
    if query.is_empty() {
        return Err("Say what to search for.");
    }
    if query.chars().count() > MAX_WEB_QUERY_CHARS {
        return Err("That search is too long.");
    }
    Ok(query)
}

/// The pages to read: one to [`MAX_WEB_PAGES`] web addresses, each once, as
/// written out.
fn checked_urls(urls: &[String]) -> Result<Vec<String>, String> {
    let mut checked: Vec<String> = Vec::new();
    for url in urls {
        let url = url.trim();
        let parsed = Url::parse(url).map_err(|_| format!("“{url}” isn’t a web address."))?;
        if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
            return Err(format!("“{url}” isn’t a web address."));
        }
        if url.len() > 2048 {
            return Err("That address is too long.".to_string());
        }
        // As written out, so https://a.example and https://a.example/ are
        // one page.
        let url = parsed.as_str().to_string();
        if !checked.contains(&url) {
            checked.push(url);
        }
    }
    match checked.len() {
        0 => Err("Say which page to read.".to_string()),
        n if n > MAX_WEB_PAGES => Err(format!("Read up to {MAX_WEB_PAGES} pages at once.")),
        _ => Ok(checked),
    }
}

/// What TinySearch found, from its answer, or `None` if it isn't one.
fn search_results(text: &str) -> Option<Vec<WebResult>> {
    let answer: Value = serde_json::from_str(text).ok()?;
    let string = |value: &Value, key: &str| value[key].as_str().unwrap_or_default().to_string();
    let results = answer["results"].as_array()?;
    Some(
        results
            .iter()
            .filter(|result| result["url"].is_string())
            .map(|result| WebResult {
                title: string(result, "title"),
                url: string(result, "url"),
                snippet: string(result, "snippet"),
                site: string(result, "site_name"),
                date: result["date"].as_str().map(str::to_string),
            })
            .collect(),
    )
}

/// The pages TinyFetch read, each from character `from` and at most
/// `budget` characters of it, and those it couldn't, from its answer, or
/// `None` if it isn't one.
fn pages_read(text: &str, from: usize, budget: usize) -> Option<PagesRead> {
    let answer: Value = serde_json::from_str(text).ok()?;
    let pages = answer["results"]
        .as_array()?
        .iter()
        .filter_map(|result| {
            let url = result["url"].as_str()?.to_string();
            let final_url = result["final_url"]
                .as_str()
                .filter(|final_url| *final_url != url)
                .map(str::to_string);
            let whole = result["text"].as_str().unwrap_or_default();
            let (text, total) = window(whole, from, budget);
            Some(WebPage {
                url,
                final_url,
                title: result["title"].as_str().map(str::to_string),
                text,
                from: from.min(total) as u32,
                total: total as u32,
            })
        })
        .collect();
    let failed = answer["errors"]
        .as_array()
        .map(|errors| {
            errors
                .iter()
                .filter_map(|error| {
                    Some(PageFailure {
                        url: error["url"].as_str()?.to_string(),
                        reason: page_problem(
                            error["error"].as_str().unwrap_or_default(),
                            error["status"].as_u64(),
                        ),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(PagesRead { pages, failed })
}

/// `budget` characters of `text` from character `from`, and how many
/// characters it has in all.
fn window(text: &str, from: usize, budget: usize) -> (String, usize) {
    let total = text.chars().count();
    let part = text.chars().skip(from).take(budget).collect();
    (part, total)
}

/// Why TinyFetch couldn't read a page, as someone would say it.
fn page_problem(code: &str, status: Option<u64>) -> String {
    match code {
        "page_not_found" => "There’s no such page.".to_string(),
        "target_http_error" => match status {
            Some(status) => format!("The site answered with an error ({status})."),
            None => "The site answered with an error.".to_string(),
        },
        "target_unreachable" | "proxy_error" => "The site couldn’t be reached.".to_string(),
        "timeout" => "The page took too long to load.".to_string(),
        "bot_blocked" => "The site doesn’t let it be read automatically.".to_string(),
        "login_required" => "The page needs signing in.".to_string(),
        "empty_content" => "There’s no text on the page.".to_string(),
        "content_too_large" => "The page is too big to read.".to_string(),
        "invalid_url" | "invalid_redirect_url" => {
            "That address can’t be read: it’s private, or not allowed.".to_string()
        }
        "" => "It couldn’t be read.".to_string(),
        other => format!("It couldn’t be read ({other})."),
    }
}

/// What to say when TinyFish turns a request down with `status`.
fn refusal(status: u16, source: WebSource, text: &str) -> Failure {
    let answer: Value = serde_json::from_str(text).unwrap_or_default();
    let said = answer["error"]["message"]
        .as_str()
        .or_else(|| answer["message"].as_str())
        .unwrap_or_default();
    let daily = answer["error"]["details"]["reason"].as_str() == Some("free_allowance_exhausted")
        || answer["details"]["reason"].as_str() == Some("free_allowance_exhausted");
    let spent = "TinyFish’s free allowance for today is used up. It starts again at midnight \
                 UTC, or sooner once its account has money in its wallet.";
    match status {
        400 | 422 if !said.is_empty() => Failure(400, format!("TinyFish couldn’t do that: {said}")),
        400 | 422 => Failure(400, "TinyFish couldn’t do that.".to_string()),
        401 => Failure(
            502,
            match source {
                WebSource::Provided => "TinyFish turned down the server’s key. Whoever runs this \
                                        server can change it."
                    .to_string(),
                _ => "TinyFish turned down the workspace’s key. An owner or admin can paste a new \
                      one in Integrations."
                    .to_string(),
            },
        ),
        // Not the key: TinyFish wouldn't do this one.
        403 => Failure(
            502,
            "TinyFish wouldn’t do that one (403). Try something else.".to_string(),
        ),
        402 => Failure(429, spent.to_string()),
        429 if daily => Failure(429, spent.to_string()),
        429 => Failure(
            429,
            "TinyFish’s limit is reached for now. Try again in a minute.".to_string(),
        ),
        413 => Failure(413, "It’s too big to read here: over 4 MB.".to_string()),
        _ => Failure(
            502,
            "TinyFish didn’t answer. Try again in a moment.".to_string(),
        ),
    }
}

/// What's in a TinyFish wallet, from its answer, and whether it needs
/// seeing to.
fn wallet_said(text: &str) -> (String, bool) {
    let answer: Value = serde_json::from_str(text).unwrap_or_default();
    let Some(left) = answer["available_balance"]
        .as_str()
        .and_then(|left| left.parse::<f64>().ok())
        .or_else(|| answer["available_balance"].as_f64())
    else {
        return (
            "TinyFish’s answer about its wallet couldn’t be read.".to_string(),
            false,
        );
    };
    if left < 0.0 {
        (
            format!(
                "TinyFish’s wallet is overdrawn: {}. Add money at agent.tinyfish.ai/wallet.",
                balances::dollars(left)
            ),
            true,
        )
    } else if left == 0.0 {
        (
            "Nothing in TinyFish’s wallet: searches and pages are free within its daily \
             allowance, and stop for the day past it."
                .to_string(),
            false,
        )
    } else {
        (
            format!(
                "{} in TinyFish’s wallet, for searches and pages past its free daily allowance.",
                balances::dollars(left)
            ),
            false,
        )
    }
}

/// What to say when TinyFish won't say what's in its wallet, and whether it
/// needs seeing to.
fn wallet_refused(status: u16) -> (String, bool) {
    match status {
        401 => (
            "TinyFish turned down the workspace’s key. Paste a new one.".to_string(),
            true,
        ),
        // An account from before wallets.
        404 => (
            "This TinyFish account has no wallet: searches and pages are free within its daily \
             allowance."
                .to_string(),
            false,
        ),
        // An organization's: its wallet isn't shown to its keys.
        403 => (
            "TinyFish doesn’t show an organization’s wallet here. See it at agent.tinyfish.ai."
                .to_string(),
            false,
        ),
        _ => (
            "TinyFish couldn’t say what’s in its wallet just now.".to_string(),
            false,
        ),
    }
}

fn source_of(row: &WebRow) -> WebSource {
    match row.source.as_deref() {
        Some("provided") => WebSource::Provided,
        Some("own") => WebSource::Own,
        _ => WebSource::Off,
    }
}

fn source_name(source: WebSource) -> &'static str {
    match source {
        WebSource::Off => "off",
        WebSource::Provided => "provided",
        WebSource::Own => "own",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn searches_are_one_line_and_not_too_long() {
        assert_eq!(
            checked_query("  rust\n\tgpui  "),
            Ok("rust gpui".to_string())
        );
        assert!(checked_query(" \n ").is_err());
        assert!(checked_query(&"x".repeat(MAX_WEB_QUERY_CHARS + 1)).is_err());
        assert!(checked_query(&"x".repeat(MAX_WEB_QUERY_CHARS)).is_ok());
    }

    #[test]
    fn only_web_addresses_are_read_each_once() {
        let urls = |list: &[&str]| list.iter().map(|url| url.to_string()).collect::<Vec<_>>();
        assert_eq!(
            checked_urls(&urls(&[
                "https://a.example",
                " https://a.example/ ",
                "http://b.example/x"
            ])),
            Ok(urls(&["https://a.example/", "http://b.example/x"]))
        );
        assert!(checked_urls(&urls(&["file:///etc/passwd"])).is_err());
        assert!(checked_urls(&urls(&["javascript:alert(1)"])).is_err());
        assert!(checked_urls(&urls(&["not a url"])).is_err());
        assert!(checked_urls(&[]).is_err());
        let many: Vec<String> = (0..=MAX_WEB_PAGES)
            .map(|n| format!("https://example.com/{n}"))
            .collect();
        assert!(checked_urls(&many).is_err());
    }

    #[test]
    fn keys_are_printable_ascii_and_not_addresses() {
        assert!(looks_like_key("tf_abc-123.XYZ"));
        assert!(!looks_like_key("tf-abc’def"));
        assert!(!looks_like_key("tf-ключ"));
        assert!(!looks_like_key("tf\u{200b}abc"));
        assert!(!looks_like_key("has space"));
        assert!(!looks_like_key("https://agent.tinyfish.ai/api-keys"));
        assert!(!looks_like_key(&"k".repeat(MAX_WEB_KEY_BYTES + 1)));
    }

    #[test]
    fn search_results_are_read_from_tinyfish() {
        let found = search_results(
            r#"{"query":"q","results":[
                {"position":1,"site_name":"docs.rs","title":"gpui","snippet":"A UI","url":"https://docs.rs/gpui","date":"2026-01-01"},
                {"position":2,"title":"No url"}
            ],"total_results":2,"page":0}"#,
        )
        .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].site, "docs.rs");
        assert_eq!(found[0].date.as_deref(), Some("2026-01-01"));
        assert!(search_results("not json").is_none());
    }

    #[test]
    fn pages_are_windowed_and_failures_said_plainly() {
        let long = "é".repeat(30_000);
        let answer = format!(
            r#"{{"results":[
                {{"url":"https://a.example","final_url":"https://a.example","title":"A","text":"{long}"}},
                {{"url":"https://b.example","final_url":"https://b.example/home","title":null,"text":"short"}}
            ],"errors":[
                {{"url":"https://c.example","error":"page_not_found","status":404}},
                {{"url":"https://d.example","error":"target_http_error","status":500}}
            ]}}"#
        );
        let read = pages_read(&answer, 0, 8_000).unwrap();
        assert_eq!(read.pages[0].text.chars().count(), 8_000);
        assert_eq!(read.pages[0].total, 30_000);
        assert!(read.pages[0].final_url.is_none());
        assert_eq!(
            read.pages[1].final_url.as_deref(),
            Some("https://b.example/home")
        );
        assert_eq!(read.pages[1].total, 5);
        assert_eq!(read.failed[0].reason, "There’s no such page.");
        assert!(read.failed[1].reason.contains("500"));
        // Reading on from a point.
        let on = pages_read(&answer, 25_000, 40_000).unwrap();
        assert_eq!(on.pages[0].from, 25_000);
        assert_eq!(on.pages[0].text.chars().count(), 5_000);
        assert!(pages_read("not json", 0, 10).is_none());
    }

    #[test]
    fn wallets_are_said_plainly() {
        let (said, low) = wallet_said(r#"{"available_balance":"21.44","currency":"USD"}"#);
        assert!(said.starts_with("$21.44 in TinyFish’s wallet"));
        assert!(!low);
        let (said, low) = wallet_said(r#"{"available_balance":"0","currency":"USD"}"#);
        assert!(said.starts_with("Nothing in TinyFish’s wallet"));
        assert!(!low);
        let (said, low) = wallet_said(r#"{"available_balance":"-1.2","currency":"USD"}"#);
        assert!(said.contains("overdrawn: -$1.20"));
        assert!(low);
        let (said, _) = wallet_said("not json");
        assert!(said.contains("couldn’t be read"));
        assert!(wallet_refused(401).1);
        assert!(wallet_refused(404).0.contains("no wallet"));
        assert!(!wallet_refused(503).1);
    }

    #[test]
    fn tinyfish_refusals_are_said_plainly() {
        let Failure(status, said) = refusal(401, WebSource::Own, "");
        assert_eq!(status, 502);
        assert!(said.contains("workspace’s key"));
        let Failure(_, said) = refusal(401, WebSource::Provided, "");
        assert!(said.contains("server’s key"));
        let Failure(_, said) = refusal(403, WebSource::Own, "");
        assert!(!said.contains("key"));
        let Failure(status, said) = refusal(
            429,
            WebSource::Own,
            r#"{"error":{"code":"RATE_LIMIT_EXCEEDED"}}"#,
        );
        assert_eq!(status, 429);
        assert!(said.contains("a minute"));
        let Failure(_, said) = refusal(
            429,
            WebSource::Own,
            r#"{"error":{"code":"RATE_LIMIT_EXCEEDED","details":{"reason":"free_allowance_exhausted"}}}"#,
        );
        assert!(said.contains("midnight UTC"));
        let Failure(_, said) = refusal(402, WebSource::Own, "");
        assert!(said.contains("midnight UTC") && said.contains("wallet"));
        let Failure(status, said) =
            refusal(400, WebSource::Own, r#"{"error":{"message":"bad page"}}"#);
        assert_eq!(status, 400);
        assert!(said.ends_with("bad page"));
        let Failure(status, _) = refusal(503, WebSource::Own, "");
        assert_eq!(status, 502);
    }
}

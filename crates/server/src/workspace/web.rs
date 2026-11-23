//! Web search and reading pages for a workspace's agents, through TinyFish
//! (tinyfish.ai): its Search and Fetch, free within their limits. The key
//! never leaves the server.
//!
//! - **Whose key:** the workspace's own, kept sealed with the vault's key,
//!   or the one whoever runs the server provides as its `TINYFISH_API_KEY`
//!   secret ("use yaklet's" when we host it). Owners and admins choose, in
//!   Settings; it's off until they do.
//! - **Agents' calls:** an agent's yaklet tools ask its owner's app, which
//!   asks here with its session: `POST web/search` and `POST web/pages`.
//!   Guests have no agents, so they can't.
//! - **Use:** each person's searches and pages read are counted by the day
//!   (UTC), for owners and admins to see. TinyFish's own limits apply to
//!   the key; when it says they're reached, the agent is told so plainly.

use serde_json::{Value, json};
use yaklet_protocol::api::{
    MAX_WEB_KEY_BYTES, MAX_WEB_PAGE_CHARS, MAX_WEB_PAGES, MAX_WEB_QUERY_CHARS, PageFailure,
    PagesRead, ReadPages, SetWebTools, WebFound, WebPage, WebResult, WebSearch, WebSource,
    WebTools, WebUse,
};

use super::*;

/// The name the workspace's own key is sealed under, apart from the vault's
/// secrets.
const SEALED_KEY_NAME: &str = "web:tinyfish-key";

const SEARCH_URL: &str = "https://api.search.tinyfish.ai";
const FETCH_URL: &str = "https://api.fetch.tinyfish.ai";

/// The furthest page of results TinyFish gives.
const LAST_PAGE: u32 = 10;

/// How long a page may take to load, at TinyFish.
const PAGE_TIMEOUT_MS: u32 = 45_000;

/// How long each person's use is kept, in days.
const USE_KEPT_DAYS: i64 = 31;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Deserialize)]
struct WebRow {
    source: Option<String>,
    key_sealed: Option<String>,
    key_set_at_ms: Option<i64>,
    key_set_by: Option<String>,
}

impl Workspace {
    /// The workspace's web search, as `caller` may see it.
    pub(super) fn web_tools(&self, caller: &Identity) -> Api<WebTools> {
        let row = self.web_row()?;
        let source = row.as_ref().map(source_of).unwrap_or_default();
        let own = source == WebSource::Own;
        let manages = caller.role.unwrap_or_default().manages_people();
        Ok(WebTools {
            source,
            provided: self.provided_web_key().is_some(),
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

    /// Turns web search on or off, or changes whose key it uses, and tells
    /// everyone connected if their agents gained or lost it.
    pub(super) fn set_web_tools(&self, caller: &Identity, body: SetWebTools) -> Api<WebTools> {
        if !caller.role.unwrap_or_default().manages_people() {
            return fail(403, "Only owners and admins can turn web search on or off.");
        }
        let was_on = self.web_on();
        let row = self.web_row()?;
        let mut sealed = row.as_ref().and_then(|row| row.key_sealed.clone());
        let mut set_at = row.as_ref().and_then(|row| row.key_set_at_ms);
        let mut set_by = row.as_ref().and_then(|row| row.key_set_by.clone());
        match body.source {
            WebSource::Off | WebSource::Provided => {
                if body.source == WebSource::Provided && self.provided_web_key().is_none() {
                    return fail(400, "This server doesn’t provide web search.");
                }
                (sealed, set_at, set_by) = (None, None, None);
            }
            WebSource::Own => match body.key.as_deref().map(str::trim) {
                Some(key) if !key.is_empty() => {
                    if key.len() > MAX_WEB_KEY_BYTES
                        || key.chars().any(|c| c.is_control() || c.is_whitespace())
                    {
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
            "INSERT INTO web_tools (id, source, key_sealed, key_set_at_ms, key_set_by)
             VALUES (1, ?, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET source = excluded.source,
                 key_sealed = excluded.key_sealed, key_set_at_ms = excluded.key_set_at_ms,
                 key_set_by = excluded.key_set_by",
            vec![
                source_name(body.source).into(),
                sealed.into(),
                set_at.into(),
                set_by.into(),
            ],
        )?;
        let on = self.web_on();
        if on != was_on {
            let frame = ServerMsg::WebTools { on }.to_json();
            let sockets = self.member_sockets();
            self.trace_sending(&sockets, &frame);
            for (socket, _) in sockets {
                let _ = socket.send_with_str(&frame);
            }
        }
        self.web_tools(caller)
    }

    /// Whether the workspace's agents can search the web: it's on, with a
    /// key to do it with.
    pub(super) fn web_on(&self) -> bool {
        match self.web_row() {
            Ok(Some(row)) => match source_of(&row) {
                WebSource::Off => false,
                WebSource::Provided => self.provided_web_key().is_some(),
                WebSource::Own => row.key_sealed.is_some(),
            },
            _ => false,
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
        let found = WebFound {
            results: search_results(&text),
        };
        self.count_web_use(&caller.user_id, 1, 0)?;
        Ok(found)
    }

    /// Reads web pages for one of `caller`'s agents, as Markdown.
    pub(super) async fn read_pages(&self, caller: &Identity, body: ReadPages) -> Api<PagesRead> {
        let urls = match checked_urls(&body.urls) {
            Ok(urls) => urls,
            Err(problem) => return fail(400, &problem),
        };
        let (key, source) = self.web_key(caller)?;
        let (_, fetch_url) = self.web_endpoints();
        let asked = json!({
            "urls": urls,
            "format": "markdown",
            "per_url_timeout_ms": PAGE_TIMEOUT_MS,
        });
        let (status, text) = send(&fetch_url, &key, Some(&asked)).await?;
        if status != 200 {
            return Err(refusal(status, source, &text));
        }
        let read = pages_read(&text);
        self.count_web_use(&caller.user_id, 0, read.pages.len() as i64)?;
        Ok(read)
    }

    /// The key to search with, and whose it is, for `caller`'s agents.
    fn web_key(&self, caller: &Identity) -> Api<(String, WebSource)> {
        if caller.guest {
            return fail(403, "Guests can’t use web search.");
        }
        let off = "Web search is off in this workspace. An owner or admin can turn it on in \
                   Settings.";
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
                     workspace’s own TinyFish key instead, in Settings.",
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

    fn web_row(&self) -> Api<Option<WebRow>> {
        Ok(self
            .sql
            .exec(
                "SELECT source, key_sealed, key_set_at_ms, key_set_by FROM web_tools WHERE id = 1",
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
/// status and what it said.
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
    let text = response.text().await.unwrap_or_default();
    Ok((response.status_code(), text))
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

/// The pages to read: one to [`MAX_WEB_PAGES`] web addresses, each once.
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
        if !checked.iter().any(|seen| seen == url) {
            checked.push(url.to_string());
        }
    }
    match checked.len() {
        0 => Err("Say which page to read.".to_string()),
        n if n > MAX_WEB_PAGES => Err(format!("Read up to {MAX_WEB_PAGES} pages at once.")),
        _ => Ok(checked),
    }
}

/// What TinySearch found, from its answer.
fn search_results(text: &str) -> Vec<WebResult> {
    let answer: Value = serde_json::from_str(text).unwrap_or_default();
    let string = |value: &Value, key: &str| value[key].as_str().unwrap_or_default().to_string();
    answer["results"]
        .as_array()
        .map(|results| {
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
                .collect()
        })
        .unwrap_or_default()
}

/// The pages TinyFetch read, each cut at [`MAX_WEB_PAGE_CHARS`], and those
/// it couldn't, from its answer.
fn pages_read(text: &str) -> PagesRead {
    let answer: Value = serde_json::from_str(text).unwrap_or_default();
    let pages = answer["results"]
        .as_array()
        .map(|results| {
            results
                .iter()
                .filter_map(|result| {
                    let url = result["url"].as_str()?.to_string();
                    let final_url = result["final_url"]
                        .as_str()
                        .filter(|final_url| *final_url != url)
                        .map(str::to_string);
                    let (text, cut) = cut(result["text"].as_str().unwrap_or_default());
                    Some(WebPage {
                        url,
                        final_url,
                        title: result["title"].as_str().map(str::to_string),
                        text,
                        cut,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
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
    PagesRead { pages, failed }
}

/// `text`, cut at [`MAX_WEB_PAGE_CHARS`] characters, and whether it was.
fn cut(text: &str) -> (String, bool) {
    match text.char_indices().nth(MAX_WEB_PAGE_CHARS) {
        Some((at, _)) => (text[..at].to_string(), true),
        None => (text.to_string(), false),
    }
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
    match status {
        400 | 422 if !said.is_empty() => Failure(400, format!("TinyFish couldn’t do that: {said}")),
        400 | 422 => Failure(400, "TinyFish couldn’t do that.".to_string()),
        401 | 403 => Failure(
            502,
            match source {
                WebSource::Provided => "TinyFish turned down the server’s key. Whoever runs this \
                                        server can change it."
                    .to_string(),
                _ => "TinyFish turned down the workspace’s key. An owner or admin can paste a new \
                      one in Settings."
                    .to_string(),
            },
        ),
        402 => Failure(
            429,
            "TinyFish’s free allowance for today is used up. It starts again at midnight UTC."
                .to_string(),
        ),
        429 if daily => Failure(
            429,
            "TinyFish’s free allowance for today is used up. It starts again at midnight UTC."
                .to_string(),
        ),
        429 => Failure(
            429,
            "TinyFish’s limit is reached for now. Try again in a minute.".to_string(),
        ),
        _ => Failure(
            502,
            "TinyFish didn’t answer. Try again in a moment.".to_string(),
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
                "https://a.example/",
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
    fn search_results_are_read_from_tinyfish() {
        let found = search_results(
            r#"{"query":"q","results":[
                {"position":1,"site_name":"docs.rs","title":"gpui","snippet":"A UI","url":"https://docs.rs/gpui","date":"2026-01-01"},
                {"position":2,"title":"No url"}
            ],"total_results":2,"page":0}"#,
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].site, "docs.rs");
        assert_eq!(found[0].date.as_deref(), Some("2026-01-01"));
        assert!(search_results("not json").is_empty());
    }

    #[test]
    fn pages_are_cut_and_failures_said_plainly() {
        let long = "é".repeat(MAX_WEB_PAGE_CHARS + 5);
        let read = pages_read(&format!(
            r#"{{"results":[
                {{"url":"https://a.example","final_url":"https://a.example","title":"A","text":"{long}"}},
                {{"url":"https://b.example","final_url":"https://b.example/home","title":null,"text":"short"}}
            ],"errors":[
                {{"url":"https://c.example","error":"page_not_found","status":404}},
                {{"url":"https://d.example","error":"target_http_error","status":500}}
            ]}}"#
        ));
        assert_eq!(read.pages[0].text.chars().count(), MAX_WEB_PAGE_CHARS);
        assert!(read.pages[0].cut && read.pages[0].final_url.is_none());
        assert_eq!(
            read.pages[1].final_url.as_deref(),
            Some("https://b.example/home")
        );
        assert!(!read.pages[1].cut);
        assert_eq!(read.failed[0].reason, "There’s no such page.");
        assert!(read.failed[1].reason.contains("500"));
    }

    #[test]
    fn tinyfish_refusals_are_said_plainly() {
        let Failure(status, said) = refusal(401, WebSource::Own, "");
        assert_eq!(status, 502);
        assert!(said.contains("workspace’s key"));
        let Failure(_, said) = refusal(401, WebSource::Provided, "");
        assert!(said.contains("server’s key"));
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
        assert!(said.contains("midnight UTC"));
        let Failure(status, said) =
            refusal(400, WebSource::Own, r#"{"error":{"message":"bad page"}}"#);
        assert_eq!(status, 400);
        assert!(said.ends_with("bad page"));
        let Failure(status, _) = refusal(503, WebSource::Own, "");
        assert_eq!(status, 502);
    }
}

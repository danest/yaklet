//! Pages: a channel's tabs beside its messages, each a small web page of
//! its own (HTML, CSS, JavaScript and what they use) that the workspace
//! keeps, that people and agents make and change, and that everyone in the
//! channel sees as it is now (see `docs/pages.md`).
//!
//! What's here is what the server, the web app and the desktop app agree
//! on: the shapes, the limits, and which paths a page's files can have.

use serde::{Deserialize, Serialize};

/// Most pages one channel can have.
pub const MAX_PAGES_PER_CHANNEL: usize = 10;
/// Most files one page can have.
pub const MAX_PAGE_FILES: usize = 100;
/// Most one file can be, in bytes.
pub const MAX_PAGE_FILE_BYTES: usize = 2 * 1024 * 1024;
/// Most a page's files can come to together, in bytes.
pub const MAX_PAGE_BYTES: usize = 5 * 1024 * 1024;
/// Longest a page's title can be, in characters.
pub const MAX_PAGE_TITLE_CHARS: usize = 40;
/// Longest a file's path can be, in bytes, and how many folders deep.
pub const MAX_PAGE_PATH_BYTES: usize = 200;
pub const MAX_PAGE_PATH_DEPTH: usize = 8;
/// Longest a version's note can be, in characters.
pub const MAX_PAGE_NOTE_CHARS: usize = 200;
/// How many of a page's versions are kept, the newest, to go back to.
pub const PAGE_VERSIONS_KEPT: usize = 20;
/// The file a page opens with.
pub const PAGE_INDEX: &str = "index.html";
/// Most a request making or changing a page can be: its files in base64,
/// and the rest.
pub const MAX_PAGE_REQUEST_BYTES: usize = MAX_PAGE_BYTES / 3 * 4 + 256 * 1024;
/// How long an address to see a page works, in milliseconds.
pub const PAGE_OPEN_MS: i64 = 60 * 60 * 1000;

/// A page, as a channel's tab: enough to show it and know when it's
/// changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageTab {
    pub id: String,
    pub title: String,
    /// Each change makes a new one, counting from 1.
    pub version: u32,
    /// Who made it (a person or an agent).
    pub created_by: String,
    /// Who changed it last (a person or an agent), and when, in
    /// milliseconds since the Unix epoch.
    pub updated_by: String,
    pub updated_at_ms: i64,
    /// Published at a public address (step 4): the address's id, and the
    /// version it shows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published: Option<PagePublishedAt>,
}

/// One of a page's files, sent to make or change it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageFile {
    /// Where it is in the page, as `index.html` or `css/site.css`.
    pub path: String,
    /// Its bytes, in base64.
    pub content: String,
}

/// Makes a page on a channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewPage {
    pub title: String,
    /// Its files, `index.html` among them.
    pub files: Vec<PageFile>,
    /// Made by an agent of the caller's, rather than by the caller.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    /// What this version is, as "First draft".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Changes a page: makes a new version, with these files added or
/// replaced, those in `remove` gone, and the rest as they were; or, with
/// `replace_all`, with only these files.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdatePage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<PageFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remove: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub replace_all: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Makes a page as it was at `version`, as a new version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestorePage {
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
}

/// One of a page's files, as it's kept: not its bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageFileInfo {
    pub path: String,
    pub size: u64,
    pub content_type: String,
}

/// A page, with its files as they are now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageInfo {
    pub id: String,
    pub channel_id: String,
    pub title: String,
    pub version: u32,
    pub created_by: String,
    pub created_at_ms: i64,
    pub updated_by: String,
    pub updated_at_ms: i64,
    pub files: Vec<PageFileInfo>,
}

/// One of the versions of a page that's kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageVersion {
    pub version: u32,
    pub made_by: String,
    pub made_at_ms: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    pub files: u32,
    pub bytes: u64,
}

/// Where to see a page now: an address that works for a while, without
/// signing in, as a frame or a window loads it, and its files relative to
/// it. A path on the server's address (on the web, the web app's, which
/// passes it on), or with `PAGES_URL`, a whole address on pages' own site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageOpen {
    pub url: String,
    pub version: u32,
    pub expires_at_ms: i64,
    /// Its public address, if it's published: as `url` is, a path on the
    /// server's address, or a whole one on pages' own site.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published_url: Option<String>,
}

/// Where and which version a page is published at: its public address's
/// id (unlisted, for those who see the page), and the version it shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PagePublishedAt {
    pub id: String,
    pub version: u32,
}

/// A page published: its public address, which shows the version that was
/// published to anyone, without signing in, until it's unpublished.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PagePublished {
    pub url: String,
}

/// What's wrong with `path` as a page file's, if anything: relative, in
/// folders of plain names (letters, digits, `-`, `_` and `.`, not starting
/// with a dot), not too long or deep, and of a kind a page can serve.
pub fn page_path_problem(path: &str) -> Option<&'static str> {
    if path.is_empty() || path.len() > MAX_PAGE_PATH_BYTES {
        return Some("A file's path is up to 200 characters, as css/site.css.");
    }
    let parts: Vec<&str> = path.split('/').collect();
    if parts.len() > MAX_PAGE_PATH_DEPTH {
        return Some("A file can be up to 8 folders deep.");
    }
    let plain = |part: &str| {
        !part.is_empty()
            && !part.starts_with('.')
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    };
    if !parts.iter().all(|part| plain(part)) {
        return Some(
            "A file's path is folders and a name of letters, digits, -, _ and dots, not \
             starting with a dot, as css/site.css.",
        );
    }
    if page_content_type(path).is_none() {
        return Some(
            "A page's files are HTML, CSS, JavaScript, JSON, text, images, fonts, audio or \
             video.",
        );
    }
    None
}

/// What a page file is served as, by its extension, if it's a kind a page
/// can have.
pub fn page_content_type(path: &str) -> Option<&'static str> {
    let extension = path.rsplit_once('.')?.1.to_ascii_lowercase();
    Some(match extension.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json",
        "txt" | "md" => "text/plain; charset=utf-8",
        "csv" => "text/csv; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "wasm" => "application/wasm",
        _ => return None,
    })
}

// --- Live data (step 3) ---

/// The most keys a page's data has.
pub const MAX_PAGE_DATA_KEYS: usize = 500;
/// The longest key, in bytes.
pub const MAX_PAGE_DATA_KEY_BYTES: usize = 100;
/// The most one value can be, written as JSON.
pub const MAX_PAGE_DATA_VALUE_BYTES: usize = 16 * 1024;
/// The most a page's data comes to, its values written as JSON.
pub const MAX_PAGE_DATA_BYTES: usize = 1024 * 1024;
/// The most of its channel's newest messages a page reads at once.
pub const MAX_PAGE_MESSAGES: usize = 100;
/// The client a page loads to reach its data and channel, beside its own
/// files: never one of them, as their paths don't start with a dot.
pub const PAGE_CLIENT_PATH: &str = ".yaklet/page.js";

/// One of a page's values: its key, the value (any JSON), and who set it,
/// when. Everyone who sees the page sees them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageDatum {
    pub key: String,
    pub value: serde_json::Value,
    pub updated_by: String,
    pub updated_at_ms: i64,
}

/// Setting one of a page's values, as whoever's looking at it (through the
/// page), or an agent of theirs. `null` (or nothing) removes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetPageDatum {
    pub key: String,
    #[serde(default)]
    pub value: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
}

/// A message of a page's channel, as a page reads it: who said what, when.
/// Thread replies aren't read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageMessage {
    pub id: i64,
    pub author_id: String,
    pub author: String,
    pub text: String,
    pub sent_at_ms: i64,
}

/// What a page reads of its channel: its newest messages, oldest first, if
/// it may. It may while whoever wrote its current files (or the owner of
/// the agent that did) can still see the channel, so nobody leaves a page
/// behind that goes on reading a channel they're out of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageChannel {
    pub readable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why_not: Option<String>,
    #[serde(default)]
    pub messages: Vec<PageMessage>,
}

// --- Requests with the vault's keys (step 4) ---

/// Where a page says what it asks to do with the vault's keys: a file at
/// its root, `{"requests": [{"secret", "url", "methods"}]}`.
pub const PAGE_ASKS_PATH: &str = "yaklet.json";
/// The most a page asks.
pub const MAX_PAGE_ASKS: usize = 10;
/// The most a request's body can be, and its answer, as a page gets it.
pub const MAX_PAGE_FETCH_BODY_BYTES: usize = 256 * 1024;
pub const MAX_PAGE_FETCH_ANSWER_BYTES: usize = 1024 * 1024;
/// The most headers a request has, and the longest value.
pub const MAX_PAGE_FETCH_HEADERS: usize = 20;
pub const MAX_PAGE_FETCH_HEADER_BYTES: usize = 4096;
/// The methods a page may ask for.
pub const PAGE_FETCH_METHODS: [&str; 5] = ["GET", "POST", "PUT", "PATCH", "DELETE"];

/// One thing a page asks: to send one of the vault's secrets to addresses
/// starting with `url` (https, no query), with these methods (GET, if
/// none are said).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageAsk {
    pub secret: String,
    pub url: String,
    #[serde(default)]
    pub methods: Vec<String>,
}

/// What a page asks of the vault, as its current version's `yaklet.json`
/// says, what's wrong with it, and whether an owner or admin has allowed
/// it, for this version: allowed for an earlier one, it's said which.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageAsks {
    pub asks: Vec<PageAsk>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<String>,
    pub allowed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_at_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_version: Option<u32>,
}

/// A request a page makes through yaklet, with `{{SECRET}}` where a
/// secret's value goes: in a header's value, or the address's query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageFetch {
    pub url: String,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub headers: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub body: Option<String>,
}

/// What came back: its status, kind and body (text, or base64 if it isn't
/// text), with any secret sent taken out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageFetched {
    pub status: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    pub body: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub base64: bool,
}

/// A page's `yaklet.json` read: what it asks, and what's wrong with it.
pub fn read_page_asks(json: &[u8]) -> (Vec<PageAsk>, Vec<String>) {
    #[derive(Deserialize)]
    struct Declared {
        #[serde(default)]
        requests: Vec<PageAsk>,
    }
    let declared: Declared = match serde_json::from_slice(json) {
        Ok(declared) => declared,
        Err(error) => {
            return (
                Vec::new(),
                vec![format!("yaklet.json isn't as it should be: {error}")],
            );
        }
    };
    let mut problems = Vec::new();
    if declared.requests.len() > MAX_PAGE_ASKS {
        problems.push(format!("A page asks up to {MAX_PAGE_ASKS} things."));
    }
    let asks: Vec<PageAsk> = declared
        .requests
        .into_iter()
        .take(MAX_PAGE_ASKS)
        .map(|mut ask| {
            if ask.methods.is_empty() {
                ask.methods.push("GET".to_string());
            }
            for method in &mut ask.methods {
                *method = method.trim().to_ascii_uppercase();
            }
            ask.methods.sort();
            ask.methods.dedup();
            if let Some(problem) = page_ask_problem(&ask) {
                problems.push(format!("{}: {problem}", ask.secret));
            }
            ask
        })
        .collect();
    (asks, problems)
}

/// What's wrong with an ask, if anything: a secret's name, an https
/// address without a query, a fragment, or a name and password, and
/// methods a page may ask for.
pub fn page_ask_problem(ask: &PageAsk) -> Option<String> {
    if let Some(problem) = crate::api::secret_name_problem(&ask.secret) {
        return Some(problem.to_string());
    }
    let Ok(url) = url::Url::parse(&ask.url) else {
        return Some("its url isn't a web address.".to_string());
    };
    if !secure_or_local(&url) {
        return Some("its url must be https.".to_string());
    }
    if url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Some(
            "its url is where requests start: no query, fragment or password.".to_string(),
        );
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Some("its url has no host.".to_string());
    }
    if let Some(method) = ask
        .methods
        .iter()
        .find(|method| !PAGE_FETCH_METHODS.contains(&method.as_str()))
    {
        return Some(format!("{method} isn't a method a page may ask for."));
    }
    None
}

/// Whether a page's request matches what it was allowed: an https address
/// starting with one of `asks`' (as a browser reads both, `..` and all),
/// with one of its methods, sending (if any) only that ask's secret, as
/// `{{NAME}}` in a header's value or the query, nowhere else. The secret
/// to send, if one is.
pub fn page_fetch_allowed(asks: &[PageAsk], fetch: &PageFetch) -> Result<Option<String>, String> {
    let method = fetch
        .method
        .as_deref()
        .unwrap_or("GET")
        .trim()
        .to_ascii_uppercase();
    let Ok(url) = url::Url::parse(&fetch.url) else {
        return Err("That isn't a web address.".to_string());
    };
    if !secure_or_local(&url) || !url.username().is_empty() || url.password().is_some() {
        return Err("A page's requests go to https addresses, without a password.".to_string());
    }
    if fetch.headers.len() > MAX_PAGE_FETCH_HEADERS {
        return Err(format!(
            "A request has up to {MAX_PAGE_FETCH_HEADERS} headers."
        ));
    }
    for (name, value) in &fetch.headers {
        let token = !name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b));
        if !token
            || value.len() > MAX_PAGE_FETCH_HEADER_BYTES
            || value.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0)
        {
            return Err(format!(
                "The header {} isn't one a request can have.",
                name.chars().take(40).collect::<String>()
            ));
        }
    }
    if fetch
        .body
        .as_ref()
        .is_some_and(|body| body.len() > MAX_PAGE_FETCH_BODY_BYTES)
    {
        return Err("A request's body is up to 256 KB.".to_string());
    }
    // Where secrets may go: header values and the query, only.
    let mut where_named: Vec<String> = Vec::new();
    for value in fetch.headers.values() {
        where_named.extend(named_secrets(value));
    }
    where_named.extend(named_secrets(url.query().unwrap_or_default()));
    let in_query = named_secrets(url.query().unwrap_or_default()).len();
    if named_secrets(&fetch.url).len() != in_query {
        return Err("A secret goes only in a header's value or the address's query.".to_string());
    }
    if fetch
        .headers
        .keys()
        .any(|name| !named_secrets(name).is_empty())
        || fetch
            .body
            .as_deref()
            .is_some_and(|body| !named_secrets(body).is_empty())
    {
        return Err("A secret goes only in a header's value or the address's query.".to_string());
    }
    where_named.sort();
    where_named.dedup();
    if where_named.len() > 1 {
        return Err("A request sends one secret at most.".to_string());
    }
    let secret = where_named.pop();
    let matches = |ask: &PageAsk| {
        let Ok(allowed) = url::Url::parse(&ask.url) else {
            return false;
        };
        allowed.scheme() == url.scheme()
            && allowed.host() == url.host()
            && allowed.port_or_known_default() == url.port_or_known_default()
            && url.path().starts_with(allowed.path())
            && ask.methods.contains(&method)
            && secret.as_ref().is_none_or(|secret| *secret == ask.secret)
    };
    if asks.iter().any(matches) {
        Ok(secret)
    } else {
        Err(format!(
            "This page wasn't allowed to {method} {}{}.",
            url.origin().ascii_serialization(),
            url.path()
        ))
    }
}

/// Whether a request may go to `url`: https; or http to this computer,
/// which a server on Cloudflare can't reach anyway, for trying a page out
/// against a pretend service while developing.
fn secure_or_local(url: &url::Url) -> bool {
    match url.scheme() {
        "https" => true,
        "http" => matches!(
            url.host(),
            Some(url::Host::Domain("localhost"))
                | Some(url::Host::Ipv4(std::net::Ipv4Addr::LOCALHOST))
        ),
        _ => false,
    }
}

/// The secrets named in `text`, as `{{NAME}}`.
pub fn named_secrets(text: &str) -> Vec<String> {
    let mut named = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            break;
        };
        named.push(after[..end].trim().to_string());
        rest = &after[end + 2..];
    }
    named
}

/// What's wrong with `key` as a page's data's, if anything: one line of
/// what's seen, not too long.
pub fn page_data_key_problem(key: &str) -> Option<&'static str> {
    if key.is_empty() {
        Some("A value needs a key.")
    } else if key.len() > MAX_PAGE_DATA_KEY_BYTES {
        Some("A key is up to 100 bytes.")
    } else if key.chars().any(|c| c.is_control() || is_unseen(c)) {
        Some("A key is one line of what's seen.")
    } else {
        None
    }
}

/// Characters that aren't seen, or turn the text around them: kept out of
/// keys, so two that look the same are the same.
fn is_unseen(c: char) -> bool {
    matches!(
        c,
        '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}'
    )
}

/// What's wrong with `title` as a page's, if anything.
pub fn page_title_problem(title: &str) -> Option<&'static str> {
    let title = title.trim();
    if title.is_empty() {
        Some("A page needs a title, as its tab shows.")
    } else if title.chars().count() > MAX_PAGE_TITLE_CHARS {
        Some("A page's title is up to 40 characters.")
    } else if title.chars().any(char::is_control) {
        Some("A page's title is one line.")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn hubspot() -> Vec<PageAsk> {
        let (asks, problems) = read_page_asks(
            br#"{"requests":[{"secret":"HUBSPOT_TOKEN","url":"https://api.hubapi.com/crm/v3/"},
                {"secret":"STRIPE_KEY","url":"https://api.stripe.com/v1/charges","methods":["get","post"]}]}"#,
        );
        assert!(problems.is_empty(), "{problems:?}");
        asks
    }

    fn fetch(url: &str, method: &str, header: Option<(&str, &str)>) -> PageFetch {
        PageFetch {
            url: url.to_string(),
            method: Some(method.to_string()),
            headers: header
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .into_iter()
                .collect(),
            body: None,
        }
    }

    #[test]
    fn a_page_says_what_it_asks() {
        let asks = hubspot();
        assert_eq!(asks[0].methods, vec!["GET"]);
        assert_eq!(asks[1].methods, vec!["GET", "POST"]);
        for (json, wrong) in [
            (
                r#"{"requests":[{"secret":"x","url":"https://a.com/"}]}"#,
                "lowercase name",
            ),
            (
                r#"{"requests":[{"secret":"A_KEY","url":"http://a.com/"}]}"#,
                "http",
            ),
            (
                r#"{"requests":[{"secret":"A_KEY","url":"https://a.com/?k=1"}]}"#,
                "a query",
            ),
            (
                r#"{"requests":[{"secret":"A_KEY","url":"https://u:p@a.com/"}]}"#,
                "a password",
            ),
            (
                r#"{"requests":[{"secret":"A_KEY","url":"https://a.com/","methods":["TRACE"]}]}"#,
                "TRACE",
            ),
            (
                r#"{"requests":[{"secret":"PATH","url":"https://a.com/"}]}"#,
                "a name that steers tools",
            ),
            ("not json", "not JSON"),
        ] {
            assert!(!read_page_asks(json.as_bytes()).1.is_empty(), "{wrong}");
        }
    }

    #[test]
    fn requests_go_only_where_and_as_allowed() {
        let asks = hubspot();
        let bearer = Some(("Authorization", "Bearer {{HUBSPOT_TOKEN}}"));
        assert_eq!(
            page_fetch_allowed(
                &asks,
                &fetch(
                    "https://api.hubapi.com/crm/v3/objects/deals?limit=5",
                    "GET",
                    bearer
                )
            ),
            Ok(Some("HUBSPOT_TOKEN".to_string()))
        );
        assert_eq!(
            page_fetch_allowed(
                &asks,
                &fetch(
                    "https://api.stripe.com/v1/charges?key={{STRIPE_KEY}}",
                    "post",
                    None
                )
            ),
            Ok(Some("STRIPE_KEY".to_string()))
        );
        assert_eq!(
            page_fetch_allowed(
                &asks,
                &fetch("https://api.hubapi.com/crm/v3/x", "GET", None)
            ),
            Ok(None)
        );
        for (fetched, why) in [
            (
                fetch("https://api.hubapi.com/crm/v3/x", "DELETE", bearer),
                "a method not asked for",
            ),
            (
                fetch("https://api.hubapi.com/crm/v4/x", "GET", bearer),
                "another path",
            ),
            (
                fetch("https://api.hubapi.com/crm/v3/../../oauth", "GET", bearer),
                "climbing out",
            ),
            (
                fetch(
                    "https://api.hubapi.com/crm/v3/%2e%2e/%2e%2e/oauth",
                    "GET",
                    bearer,
                ),
                "climbing out, encoded",
            ),
            (
                fetch("https://evil.com/crm/v3/", "GET", bearer),
                "another host",
            ),
            (
                fetch("https://api.hubapi.com.evil.com/crm/v3/", "GET", bearer),
                "a host that starts the same",
            ),
            (
                fetch("https://api.hubapi.com:8443/crm/v3/", "GET", bearer),
                "another port",
            ),
            (
                fetch("http://api.hubapi.com/crm/v3/", "GET", bearer),
                "http",
            ),
            (
                fetch("https://x@api.hubapi.com/crm/v3/", "GET", bearer),
                "a name",
            ),
            (
                fetch(
                    "https://api.hubapi.com/crm/v3/{{HUBSPOT_TOKEN}}",
                    "GET",
                    None,
                ),
                "a secret in the path",
            ),
            (
                fetch(
                    "https://api.hubapi.com/crm/v3/x#{{HUBSPOT_TOKEN}}",
                    "GET",
                    None,
                ),
                "a secret in the fragment",
            ),
            (
                fetch(
                    "https://api.hubapi.com/crm/v3/x",
                    "GET",
                    Some(("X-{{HUBSPOT_TOKEN}}", "1")),
                ),
                "a secret in a header's name",
            ),
            (
                fetch(
                    "https://api.hubapi.com/crm/v3/x",
                    "GET",
                    Some(("Authorization", "{{STRIPE_KEY}}")),
                ),
                "another ask's secret",
            ),
            (
                fetch(
                    "https://api.hubapi.com/crm/v3/x?a={{STRIPE_KEY}}",
                    "GET",
                    bearer,
                ),
                "two secrets",
            ),
            (
                fetch(
                    "https://api.hubapi.com/crm/v3/x",
                    "GET",
                    Some(("Bad Name", "1")),
                ),
                "a header that isn't one",
            ),
            (
                fetch(
                    "https://api.hubapi.com/crm/v3/x",
                    "GET",
                    Some(("X-A", "1\r\nHost: evil")),
                ),
                "a header split in two",
            ),
            (
                fetch("https://example.com/", "GET", None),
                "nowhere asked for, even without a secret",
            ),
        ] {
            assert!(page_fetch_allowed(&asks, &fetched).is_err(), "{why}");
        }
        let mut with_body = fetch("https://api.stripe.com/v1/charges", "POST", None);
        with_body.body = Some("token={{STRIPE_KEY}}".to_string());
        assert!(
            page_fetch_allowed(&asks, &with_body).is_err(),
            "a secret in the body"
        );
    }

    #[test]
    fn plain_http_only_to_this_computer() {
        let (asks, problems) = read_page_asks(
            br#"{"requests":[{"secret":"A_KEY","url":"http://127.0.0.1:8799/api/"}]}"#,
        );
        assert!(problems.is_empty(), "{problems:?}");
        assert!(
            page_fetch_allowed(&asks, &fetch("http://127.0.0.1:8799/api/x", "GET", None)).is_ok()
        );
        for url in [
            "http://localhost.evil.com/api/",
            "http://127.0.0.2/api/",
            "http://example.com/api/",
        ] {
            let json = format!(r#"{{"requests":[{{"secret":"A_KEY","url":"{url}"}}]}}"#);
            assert!(!read_page_asks(json.as_bytes()).1.is_empty(), "{url}");
        }
    }

    #[test]
    fn data_keys_are_one_line_of_what_s_seen() {
        assert_eq!(page_data_key_problem("deals.won"), None);
        assert_eq!(page_data_key_problem("Q4 pipeline 🚀"), None);
        assert!(page_data_key_problem("").is_some());
        assert!(page_data_key_problem("a\nb").is_some());
        assert!(page_data_key_problem("a\u{200b}b").is_some());
        assert!(page_data_key_problem("evil\u{202e}gnp").is_some());
        assert!(page_data_key_problem(&"k".repeat(101)).is_some());
        assert_eq!(page_data_key_problem(&"k".repeat(100)), None);
    }

    #[test]
    fn a_value_set_to_nothing_removes_it() {
        let set: SetPageDatum = serde_json::from_str(r#"{"key":"a"}"#).unwrap();
        assert!(set.value.is_null());
        assert_eq!(PAGE_CLIENT_PATH.chars().next(), Some('.'));
        assert!(page_path_problem(PAGE_CLIENT_PATH).is_some());
    }

    #[test]
    fn plain_paths_of_kinds_a_page_serves() {
        for path in [
            "index.html",
            "css/site.css",
            "js/app.mjs",
            "img/logo.SVG",
            "a/b/c/d/e/f/g/h.js",
            "data-2026_q4.json",
        ] {
            assert_eq!(page_path_problem(path), None, "{path}");
        }
        for path in [
            "",
            "/index.html",
            "index.html/",
            "../secret.html",
            "a/../b.html",
            ".env",
            "css/.hidden.css",
            "a//b.css",
            "a\\b.css",
            "café.html",
            "a b.html",
            "run.sh",
            "Makefile",
            "a/b/c/d/e/f/g/h/i.js",
            "%2e%2e/x.html",
        ] {
            assert!(page_path_problem(path).is_some(), "{path:?}");
        }
        assert!(page_path_problem(&format!("{}.js", "a".repeat(200))).is_some());
    }

    #[test]
    fn titles_are_one_short_line() {
        assert_eq!(page_title_problem("Pipeline"), None);
        assert!(page_title_problem("  ").is_some());
        assert!(page_title_problem("a\nb").is_some());
        assert!(page_title_problem(&"x".repeat(41)).is_some());
        assert_eq!(page_title_problem(&"é".repeat(40)), None);
    }

    proptest! {
        // Whatever a page asks to fetch, what's allowed goes to an
        // address an ask starts, with its method, sending only its secret.
        #[test]
        fn fuzzed_requests(
            path in "[a-z0-9./%{}_-]{0,40}",
            query in "[a-z0-9=&{}_A-Z%]{0,30}",
            host in prop::sample::select(vec!["api.hubapi.com", "api.stripe.com", "evil.com", "api.hubapi.com.evil.com"]),
            method in prop::sample::select(vec!["GET", "POST", "DELETE", "get", "TRACE"]),
            header in "[ -~]{0,40}",
        ) {
            let asks = hubspot();
            let fetched = fetch(&format!("https://{host}/{path}?{query}"), method, Some(("Authorization", &header)));
            if let Ok(secret) = page_fetch_allowed(&asks, &fetched) {
                let url = url::Url::parse(&fetched.url).unwrap();
                let method = method.to_ascii_uppercase();
                let ask = asks.iter().find(|ask| {
                    let allowed = url::Url::parse(&ask.url).unwrap();
                    allowed.host() == url.host()
                        && url.path().starts_with(allowed.path())
                        && ask.methods.contains(&method)
                        && secret.as_ref().is_none_or(|secret| *secret == ask.secret)
                });
                prop_assert!(ask.is_some(), "{:?}", fetched);
                prop_assert!(!url.path().contains("{{"));
            }
        }

        // A key taken is never empty, long, or hiding anything.
        #[test]
        fn fuzzed_data_keys(key in "\\PC{0,120}") {
            if page_data_key_problem(&key).is_none() {
                prop_assert!(!key.is_empty() && key.len() <= MAX_PAGE_DATA_KEY_BYTES);
                prop_assert!(!key.chars().any(|c| c.is_control() || is_unseen(c)));
            }
        }

        // Whatever's sent, an allowed path never climbs out, starts at the
        // root, hides, or holds anything but plain characters.
        #[test]
        fn fuzzed_paths_never_escape(path in "\\PC{0,64}") {
            if page_path_problem(&path).is_none() {
                prop_assert!(!path.starts_with('/'));
                prop_assert!(!path.split('/').any(|part| part.is_empty() || part.starts_with('.')));
                prop_assert!(path.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_./".contains(&b)));
                prop_assert!(page_content_type(&path).is_some());
            }
        }

        #[test]
        fn fuzzed_path_shapes_are_judged(
            parts in proptest::collection::vec("[a-zA-Z0-9._%\\\\ -]{0,12}", 1..12),
            extension in "(html|css|js|png|sh|exe|)",
        ) {
            let path = format!("{}.{extension}", parts.join("/"));
            let allowed = page_path_problem(&path).is_none();
            let shaped = parts.len() <= MAX_PAGE_PATH_DEPTH
                && path.len() <= MAX_PAGE_PATH_BYTES
                && path.split('/').all(|part| {
                    !part.is_empty()
                        && !part.starts_with('.')
                        && part.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
                })
                && page_content_type(&path).is_some();
            prop_assert_eq!(allowed, shaped);
        }

        #[test]
        fn fuzzed_titles_never_panic(title in "\\PC*") {
            let _ = page_title_problem(&title);
        }
    }
}

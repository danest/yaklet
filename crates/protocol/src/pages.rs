//! Pages: a channel's sites beside its messages, each a small web page of
//! its own (HTML, CSS, JavaScript and what they use) that the workspace
//! keeps, that people and agents make and change, and that everyone in the
//! channel sees as it is now (see `docs/pages.md`).
//!
//! What's here is what the server, the web app and the desktop app agree
//! on: the shapes, the limits, and which paths a page's files can have.

use serde::{Deserialize, Serialize};

/// Most pages one channel can have. They're listed under "Sites", the
/// newest first and found by name, so a channel can have many. With the
/// versions each keeps, that's up to about 10 GB of files a channel at
/// worst; there's no budget across a workspace yet.
pub const MAX_PAGES_PER_CHANNEL: usize = 100;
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
/// its root, `{"requests": [{"secret", "url", "methods", "header" (and
/// "prefix") or "query"}]}`.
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

/// Headers a page's request may set, besides those its ask names: what it
/// accepts (but not in which charset), what it sends, and conditions.
pub const PAGE_FETCH_HEADERS: [&str; 9] = [
    "accept",
    "accept-language",
    "content-type",
    "if-match",
    "if-none-match",
    "if-modified-since",
    "if-unmodified-since",
    "idempotency-key",
    "prefer",
];

/// Headers no ask can name, for its secret or for a page to set: what asks
/// for part of an answer or another charset or encoding of it (so one with
/// a secret in it could be read some other way), what turns one method or
/// path into another, and the connection's own. Nor any starting `cf-`,
/// `proxy-`, `sec-` or `x-forwarded-`.
pub const PAGE_FETCH_NEVER_HEADERS: [&str; 22] = [
    "range",
    "if-range",
    "accept-charset",
    "accept-encoding",
    "te",
    "trailer",
    "host",
    "content-length",
    "transfer-encoding",
    "connection",
    "keep-alive",
    "upgrade",
    "expect",
    "cookie",
    "forwarded",
    "via",
    "x-real-ip",
    "x-http-method",
    "x-http-method-override",
    "x-method-override",
    "x-original-url",
    "x-rewrite-url",
];

/// One thing a page asks: to send one of the vault's secrets to addresses
/// starting with `url` (https, no query, written as it's read), with these
/// methods (GET, if none are said), in the header named `header` (after
/// `prefix`, as "Bearer "), or the query parameter named `query`. yaklet
/// puts it there; the page never names it, and can't put it anywhere else.
/// `allow_headers`: headers the page's requests may set besides
/// [`PAGE_FETCH_HEADERS`], as an API needs ("Notion-Version", say).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageAsk {
    pub secret: String,
    pub url: String,
    #[serde(default)]
    pub methods: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allow_headers: Vec<String>,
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
    /// The version these asks are of: what's allowed, if it's allowed.
    #[serde(default)]
    pub version: u32,
}

/// A request a page makes through yaklet. Its secret, if one of the asks
/// it matches has one, goes where that ask says; `secret` picks which ask,
/// if more than one match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageFetch {
    pub url: String,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub headers: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub secret: Option<String>,
}

/// What came back: its status, kind and body (text, or base64 if it isn't
/// text), with the secret sent taken out, as well as it can be.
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

/// A page's `yaklet.json` read: what it asks (each address as it's read,
/// which is what the bar shows and what requests are matched against), and
/// what's wrong with it. `local`: a development server, which may call this
/// computer over plain http.
pub fn read_page_asks(json: &[u8], local: bool) -> (Vec<PageAsk>, Vec<String>) {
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
            match page_ask_problem(&ask, local) {
                Some(problem) => problems.push(format!("{}: {problem}", ask.secret)),
                // As it's read: what the bar shows is where it goes.
                None => {
                    if let Ok(url) = url::Url::parse(&ask.url) {
                        ask.url = url.to_string();
                    }
                }
            }
            ask
        })
        .collect();
    (asks, problems)
}

/// What's wrong with an ask, if anything: a secret's name; an https
/// address written in plain ASCII (so a look-alike can't pass for another),
/// to a host on the internet, without a query, fragment or password;
/// methods a page may ask for; and one place for the secret, a header that
/// a request may have (with a prefix of one line) or a query parameter of a
/// plain name.
pub fn page_ask_problem(ask: &PageAsk, local: bool) -> Option<String> {
    if let Some(problem) = crate::api::secret_name_problem(&ask.secret) {
        return Some(problem.to_string());
    }
    if !ask.url.is_ascii()
        || ask
            .url
            .chars()
            .any(|c| c.is_ascii_whitespace() || c.is_ascii_control())
    {
        return Some("its url is written in plain letters, with no spaces.".to_string());
    }
    let Ok(url) = url::Url::parse(&ask.url) else {
        return Some("its url isn't a web address.".to_string());
    };
    if !secure_or_local(&url, local) {
        return Some("its url must be https, to a host on the internet.".to_string());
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
    if url
        .host_str()
        .is_none_or(|host| host.starts_with("xn--") || host.contains(".xn--"))
    {
        return Some("its url's host is written in plain letters.".to_string());
    }
    if let Some(problem) = path_problem(url.path()) {
        return Some(format!("its url {problem}"));
    }
    if let Some(method) = ask
        .methods
        .iter()
        .find(|method| !PAGE_FETCH_METHODS.contains(&method.as_str()))
    {
        return Some(format!("{method} isn't a method a page may ask for."));
    }
    match (&ask.header, &ask.query) {
        (Some(header), None) => {
            if !header_name(header) || never_header(header) {
                return Some(format!("{header} isn't a header its secret can go in."));
            }
            if ask.prefix.as_ref().is_some_and(|prefix| {
                prefix.len() > 64 || prefix.chars().any(|c| !(' '..='~').contains(&c))
            }) {
                return Some("its prefix is a little plain text, as \"Bearer \".".to_string());
            }
        }
        (None, Some(query)) => {
            let plain = !query.is_empty()
                && query.len() <= 64
                && query
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b));
            if !plain || ask.prefix.is_some() || query == "_method" {
                return Some(format!(
                    "{query} isn't a query parameter its secret can go in."
                ));
            }
        }
        _ => {
            return Some(
                "it says where its secret goes: \"header\" (and \"prefix\"), or \"query\"."
                    .to_string(),
            );
        }
    }
    if let Some(header) = ask
        .allow_headers
        .iter()
        .find(|header| !header_name(header) || never_header(header))
    {
        return Some(format!("{header} isn't a header a page may set."));
    }
    None
}

/// Whether a request from a page matches what it was allowed: an https
/// address on an ask's host whose path is the ask's or under it (by whole
/// segments, nothing encoded that could climb out), with one of its
/// methods, headers it may set, and nothing that turns it into another
/// method. Which ask (the first, or the one `secret` names), and the
/// address as it's read, to send to.
pub fn page_fetch_allowed(
    asks: &[PageAsk],
    fetch: &PageFetch,
    local: bool,
) -> Result<(usize, url::Url), String> {
    let method = fetch
        .method
        .as_deref()
        .unwrap_or("GET")
        .trim()
        .to_ascii_uppercase();
    if !PAGE_FETCH_METHODS.contains(&method.as_str()) {
        return Err(format!("{method} isn't a method a page may use."));
    }
    let Ok(mut url) = url::Url::parse(&fetch.url) else {
        return Err("That isn't a web address.".to_string());
    };
    if !secure_or_local(&url, local) || !url.username().is_empty() || url.password().is_some() {
        return Err("A page's requests go to https addresses, without a password.".to_string());
    }
    url.set_fragment(None);
    if let Some(problem) = path_problem(url.path()) {
        return Err(format!("That address {problem}"));
    }
    if url
        .query_pairs()
        .any(|(name, _)| name.eq_ignore_ascii_case("_method"))
    {
        return Err("A request can't say it's another method.".to_string());
    }
    if fetch.headers.len() > MAX_PAGE_FETCH_HEADERS {
        return Err(format!(
            "A request has up to {MAX_PAGE_FETCH_HEADERS} headers."
        ));
    }
    if let Some(body) = &fetch.body {
        if method == "GET" {
            return Err("A GET has no body.".to_string());
        }
        if body.len() > MAX_PAGE_FETCH_BODY_BYTES {
            return Err("A request's body is up to 256 KB.".to_string());
        }
        if body.to_ascii_lowercase().contains("_method") {
            return Err("A request can't say it's another method.".to_string());
        }
    }
    let matches = |ask: &PageAsk| {
        let Ok(allowed) = url::Url::parse(&ask.url) else {
            return false;
        };
        allowed.scheme() == url.scheme()
            && allowed.host() == url.host()
            && allowed.port_or_known_default() == url.port_or_known_default()
            && under(url.path(), allowed.path())
            && ask.methods.contains(&method)
            && fetch
                .secret
                .as_ref()
                .is_none_or(|secret| *secret == ask.secret)
    };
    let Some(index) = asks.iter().position(matches) else {
        return Err(format!(
            "This page wasn't allowed to {method} {}{}.",
            url.origin().ascii_serialization(),
            url.path()
        ));
    };
    let ask = &asks[index];
    for (name, value) in &fetch.headers {
        let shown: String = name.chars().take(40).collect();
        let allowed = header_name(name)
            && !never_header(name)
            && (PAGE_FETCH_HEADERS.contains(&name.to_ascii_lowercase().as_str())
                || ask
                    .allow_headers
                    .iter()
                    .any(|allowed| allowed.eq_ignore_ascii_case(name)));
        if !allowed {
            return Err(format!("A page's request can't set {shown}."));
        }
        if value.len() > MAX_PAGE_FETCH_HEADER_BYTES
            || value.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0)
        {
            return Err(format!("The header {shown} isn't one a request can have."));
        }
        // Not in another charset, which a secret said back in could pass
        // for something else.
        if name.eq_ignore_ascii_case("accept") && value.to_ascii_lowercase().contains("charset") {
            return Err("A request accepts its answer in UTF-8.".to_string());
        }
    }
    Ok((index, url))
}

/// Whether `path` is `prefix`, or under it by whole segments: `/v1/files`
/// has `/v1/files/a`, not `/v1/files_admin`.
fn under(path: &str, prefix: &str) -> bool {
    path == prefix
        || (prefix.ends_with('/') && path.starts_with(prefix))
        || path
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// What's wrong with a path a request goes to, if anything: something
/// encoded, or that some servers read as more than a segment of it (an
/// encoded slash or dot, a backslash, a `;`), which could climb out of
/// what's allowed on the server it goes to.
fn path_problem(path: &str) -> Option<&'static str> {
    let lower = path.to_ascii_lowercase();
    ["%2f", "%5c", "%2e", "%00", "%25", "%u", ";", "\\"]
        .iter()
        .any(|bad| lower.contains(bad))
        .then_some("has something encoded in its path, or a ;, that could lead elsewhere.")
}

/// Whether `name` is a header's name, as HTTP writes one.
fn header_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

/// Whether no ask can name the header `name` (see
/// [`PAGE_FETCH_NEVER_HEADERS`]).
fn never_header(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    PAGE_FETCH_NEVER_HEADERS.contains(&name.as_str())
        || ["cf-", "proxy-", "sec-", "x-forwarded-"]
            .iter()
            .any(|start| name.starts_with(start))
}

/// Whether a request may go to `url`: https, to a host on the internet (not
/// a private network's address, however written); or, on a development
/// server (`local`), http to this computer, for trying a page out against a
/// pretend service. A name that leads to a private address can't be told
/// from here: Cloudflare's network, which the server's requests go out
/// through, doesn't reach those.
fn secure_or_local(url: &url::Url, local: bool) -> bool {
    use std::net::{Ipv4Addr, Ipv6Addr};
    let private_v4 = |ip: Ipv4Addr| {
        let [a, b, ..] = ip.octets();
        ip.is_private()
            || ip.is_loopback()
            || ip.is_link_local()
            || ip.is_unspecified()
            || ip.is_broadcast()
            || ip.is_documentation()
            || a == 0
            || (a == 100 && (64..128).contains(&b))
            || (a == 198 && (b == 18 || b == 19))
            || a >= 240
    };
    // An IPv4 address written inside an IPv6 one (mapped, NAT64, 6to4).
    let inside = |ip: Ipv6Addr| -> Option<Ipv4Addr> {
        let s = ip.segments();
        let v4 = |hi: u16, lo: u16| Ipv4Addr::from(((hi as u32) << 16) | lo as u32);
        if let Some(mapped) = ip.to_ipv4_mapped() {
            return Some(mapped);
        }
        if s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
            return Some(v4(s[6], s[7]));
        }
        if s[0] == 0x2002 {
            return Some(v4(s[1], s[2]));
        }
        None
    };
    let this_computer = matches!(
        url.host(),
        Some(url::Host::Domain("localhost")) | Some(url::Host::Ipv4(Ipv4Addr::LOCALHOST))
    );
    let private = match url.host() {
        Some(url::Host::Ipv4(ip)) => private_v4(ip),
        Some(url::Host::Ipv6(ip)) => {
            inside(ip).is_none_or(private_v4)
                && (ip.is_loopback()
                    || ip.is_unspecified()
                    || (ip.segments()[0] & 0xfe00) == 0xfc00
                    || (ip.segments()[0] & 0xffc0) == 0xfe80
                    || (ip.segments()[0] & 0xffc0) == 0xfec0
                    || inside(ip).is_some())
        }
        Some(url::Host::Domain(host)) => {
            let host = host.trim_end_matches('.');
            host == "localhost" || host.ends_with(".localhost") || host.ends_with(".local")
        }
        None => true,
    };
    match url.scheme() {
        "https" => !private || (local && this_computer),
        "http" => local && this_computer,
        _ => false,
    }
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
        Some("A page needs a title, as the channel's list of sites shows.")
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
            br#"{"requests":[{"secret":"HUBSPOT_TOKEN","url":"https://api.hubapi.com/crm/v3/","header":"Authorization","prefix":"Bearer "},
                {"secret":"STRIPE_KEY","url":"https://api.stripe.com/v1/charges","methods":["get","post"],"query":"key"}]}"#,
            false,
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
            secret: None,
        }
    }

    #[test]
    fn a_page_says_what_it_asks() {
        let asks = hubspot();
        assert_eq!(asks[0].methods, vec!["GET"]);
        assert_eq!(asks[1].methods, vec!["GET", "POST"]);
        for (json, wrong) in [
            (
                r#"{"requests":[{"secret":"x","url":"https://a.com/","header":"X"}]}"#,
                "lowercase name",
            ),
            (
                r#"{"requests":[{"secret":"A_KEY","url":"http://a.com/","header":"X"}]}"#,
                "http",
            ),
            (
                r#"{"requests":[{"secret":"A_KEY","url":"https://a.com/?k=1","header":"X"}]}"#,
                "a query",
            ),
            (
                r#"{"requests":[{"secret":"A_KEY","url":"https://u:p@a.com/","header":"X"}]}"#,
                "a password",
            ),
            (
                r#"{"requests":[{"secret":"A_KEY","url":"https://a.com/","methods":["TRACE"],"header":"X"}]}"#,
                "TRACE",
            ),
            (
                r#"{"requests":[{"secret":"PATH","url":"https://a.com/","header":"X"}]}"#,
                "a name that steers tools",
            ),
            (
                r#"{"requests":[{"secret":"A_KEY","url":"https://a.com/"}]}"#,
                "nowhere for the secret",
            ),
            (
                r#"{"requests":[{"secret":"A_KEY","url":"https://a.com/","header":"X","query":"k"}]}"#,
                "two places",
            ),
            (
                r#"{"requests":[{"secret":"A_KEY","url":"https://a.com/","header":"Range"}]}"#,
                "a header a page may not set",
            ),
            (
                r#"{"requests":[{"secret":"A_KEY","url":"https://a.com/","header":"X","prefix":"a\nb"}]}"#,
                "a prefix of two lines",
            ),
            (
                r#"{"requests":[{"secret":"A_KEY","url":"https://a.com/","query":"a b"}]}"#,
                "a query name that isn't plain",
            ),
            (
                r#"{"requests":[{"secret":"A_KEY","url":"https://api.hubаpi.com/","header":"X"}]}"#,
                "a look-alike host",
            ),
            (
                r#"{"requests":[{"secret":"A_KEY","url":"https://xn--hubpi-6ve.com/","header":"X"}]}"#,
                "a look-alike, encoded",
            ),
            (
                r#"{"requests":[{"secret":"A_KEY","url":"https://api.hubapi.com	.evil.com/","header":"X"}]}"#,
                "a tab",
            ),
            (
                r#"{"requests":[{"secret":"A_KEY","url":"https://10.0.0.1/","header":"X"}]}"#,
                "a private network",
            ),
            (
                r#"{"requests":[{"secret":"A_KEY","url":"https://169.254.169.254/","header":"X"}]}"#,
                "a cloud's own",
            ),
            (
                r#"{"requests":[{"secret":"A_KEY","url":"https://[::1]/","header":"X"}]}"#,
                "this computer",
            ),
            (
                r#"{"requests":[{"secret":"A_KEY","url":"https://a.com/v1%2f..%2fadmin/","header":"X"}]}"#,
                "an encoded slash",
            ),
            ("not json", "not JSON"),
        ] {
            assert!(
                !read_page_asks(json.as_bytes(), false).1.is_empty(),
                "{wrong}"
            );
        }
        // Read as it's read: what the bar shows is where it goes.
        let (asks, _) = read_page_asks(
            br#"{"requests":[{"secret":"A_KEY","url":"https://API.Example.com:443/v1","header":"X"}]}"#,
            false,
        );
        assert_eq!(asks[0].url, "https://api.example.com/v1");
    }

    #[test]
    fn requests_go_only_where_and_as_allowed() {
        let asks = hubspot();
        let ok = |fetched: &PageFetch| {
            page_fetch_allowed(&asks, fetched, false).map(|(ask, url)| (ask, url.to_string()))
        };
        assert_eq!(
            ok(&fetch(
                "https://api.hubapi.com/crm/v3/objects/deals?limit=5#x",
                "GET",
                Some(("Accept", "application/json"))
            )),
            Ok((
                0,
                "https://api.hubapi.com/crm/v3/objects/deals?limit=5".to_string()
            ))
        );
        assert_eq!(
            ok(&fetch("https://api.stripe.com/v1/charges", "post", None)).map(|(ask, _)| ask),
            Ok(1)
        );
        assert_eq!(
            ok(&fetch(
                "https://api.stripe.com/v1/charges/ch_1",
                "GET",
                None
            ))
            .map(|(ask, _)| ask),
            Ok(1)
        );
        for (fetched, why) in [
            (
                fetch("https://api.hubapi.com/crm/v3/x", "DELETE", None),
                "a method not asked for",
            ),
            (
                fetch("https://api.hubapi.com/crm/v4/x", "GET", None),
                "another path",
            ),
            (
                fetch("https://api.stripe.com/v1/charges_admin", "GET", None),
                "a path that starts the same",
            ),
            (
                fetch("https://api.hubapi.com/crm/v3/../../oauth", "GET", None),
                "climbing out",
            ),
            (
                fetch(
                    "https://api.hubapi.com/crm/v3/%2e%2e/%2e%2e/oauth",
                    "GET",
                    None,
                ),
                "climbing out, encoded",
            ),
            (
                fetch("https://api.hubapi.com/crm/v3/..%2f..%2foauth", "GET", None),
                "an encoded slash",
            ),
            (
                fetch("https://api.hubapi.com/crm/v3/..;/oauth", "GET", None),
                "a ;",
            ),
            (
                fetch("https://api.hubapi.com/crm/v3/a%5c..", "GET", None),
                "an encoded backslash",
            ),
            (
                fetch("https://evil.com/crm/v3/", "GET", None),
                "another host",
            ),
            (
                fetch("https://api.hubapi.com.evil.com/crm/v3/", "GET", None),
                "a host that starts the same",
            ),
            (
                fetch("https://api.hubapi.com	.evil.com/crm/v3/", "GET", None),
                "a tab in the host",
            ),
            (
                fetch("https://api.hubapi.com:8443/crm/v3/", "GET", None),
                "another port",
            ),
            (fetch("http://api.hubapi.com/crm/v3/", "GET", None), "http"),
            (
                fetch("https://x@api.hubapi.com/crm/v3/", "GET", None),
                "a name",
            ),
            (
                fetch(
                    "https://api.hubapi.com/crm/v3/x",
                    "GET",
                    Some(("Range", "bytes=0-3")),
                ),
                "a range of the answer",
            ),
            (
                fetch(
                    "https://api.hubapi.com/crm/v3/x",
                    "GET",
                    Some(("Accept-Encoding", "gzip")),
                ),
                "an encoding",
            ),
            (
                fetch(
                    "https://api.stripe.com/v1/charges",
                    "POST",
                    Some(("X-HTTP-Method-Override", "DELETE")),
                ),
                "another method, said",
            ),
            (
                fetch(
                    "https://api.stripe.com/v1/charges?_method=DELETE",
                    "POST",
                    None,
                ),
                "another method, in the query",
            ),
            (
                fetch(
                    "https://api.hubapi.com/crm/v3/x",
                    "GET",
                    Some(("CF-Connecting-IP", "1.2.3.4")),
                ),
                "Cloudflare's own",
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
                fetch("https://api.hubapi.com/crm/v3/x", "TRACE", None),
                "TRACE",
            ),
            (
                fetch("https://example.com/", "GET", None),
                "nowhere asked for",
            ),
        ] {
            assert!(ok(&fetched).is_err(), "{why}");
        }
        let mut named = fetch("https://api.hubapi.com/crm/v3/x", "GET", None);
        named.secret = Some("STRIPE_KEY".to_string());
        assert!(ok(&named).is_err(), "another ask's secret, named");
        for (fetched, why) in [
            (
                fetch(
                    "https://api.hubapi.com/crm/v3/x",
                    "GET",
                    Some(("Accept-Charset", "utf-16")),
                ),
                "another charset",
            ),
            (
                fetch(
                    "https://api.hubapi.com/crm/v3/x",
                    "GET",
                    Some(("Accept", "application/json; charset=utf-16")),
                ),
                "another charset, in Accept",
            ),
            (
                fetch(
                    "https://api.hubapi.com/crm/v3/x",
                    "GET",
                    Some(("X-Original-URL", "/admin")),
                ),
                "another path, said",
            ),
            (
                fetch(
                    "https://api.hubapi.com/crm/v3/x",
                    "GET",
                    Some(("X-Rewrite-URL", "/admin")),
                ),
                "another path, said again",
            ),
            (
                fetch(
                    "https://api.hubapi.com/crm/v3/x",
                    "GET",
                    Some(("X-Forwarded-Prefix", "/admin")),
                ),
                "a forwarded prefix",
            ),
            (
                fetch(
                    "https://api.hubapi.com/crm/v3/x",
                    "GET",
                    Some(("Notion-Version", "1")),
                ),
                "a header no ask names",
            ),
            (
                fetch("https://api.hubapi.com/crm/v3/%252e%252e/x", "GET", None),
                "encoded twice",
            ),
            (
                fetch("https://api.hubapi.com/crm/v3/%u002e%u002e/x", "GET", None),
                "encoded IIS's way",
            ),
        ] {
            assert!(ok(&fetched).is_err(), "{why}");
        }
        let mut posted = fetch("https://api.stripe.com/v1/charges", "POST", None);
        posted.body = Some("amount=1&_method=DELETE".to_string());
        assert!(ok(&posted).is_err(), "another method, in the body");
        posted.body = Some(r#"{"_METHOD":"DELETE"}"#.to_string());
        assert!(ok(&posted).is_err(), "another method, in JSON");
        posted.body = Some("amount=1".to_string());
        assert!(ok(&posted).is_ok(), "a body, as allowed");
        let mut got = fetch("https://api.stripe.com/v1/charges", "GET", None);
        got.body = Some("x".to_string());
        assert!(ok(&got).is_err(), "a GET with a body");
        // A header an ask names, for an API that needs it.
        let (asks, _) = read_page_asks(
            br#"{"requests":[{"secret":"NOTION_KEY","url":"https://api.notion.com/v1/","header":"Authorization","prefix":"Bearer ","allow_headers":["Notion-Version"]}]}"#,
            false,
        );
        assert!(
            page_fetch_allowed(
                &asks,
                &fetch(
                    "https://api.notion.com/v1/pages",
                    "GET",
                    Some(("Notion-Version", "2022-06-28"))
                ),
                false
            )
            .is_ok()
        );
        let (_, problems) = read_page_asks(
            br#"{"requests":[{"secret":"NOTION_KEY","url":"https://api.notion.com/v1/","header":"X","allow_headers":["Accept-Charset"]}]}"#,
            false,
        );
        assert!(
            !problems.is_empty(),
            "an ask can't let a page set what no request may"
        );
        for url in [
            "https://[::ffff:127.0.0.1]/",
            "https://[64:ff9b::a9fe:a9fe]/",
            "https://[2002:a9fe:a9fe::]/",
            "https://[fec0::1]/",
            "https://100.64.0.1/",
            "https://0.1.2.3/",
            "https://198.18.0.1/",
            "https://localhost./",
        ] {
            let json =
                format!(r#"{{"requests":[{{"secret":"A_KEY","url":"{url}","header":"X"}}]}}"#);
            assert!(
                !read_page_asks(json.as_bytes(), false).1.is_empty(),
                "a private address: {url}"
            );
        }
    }

    #[test]
    fn plain_http_only_to_this_computer_and_only_while_developing() {
        let json =
            br#"{"requests":[{"secret":"A_KEY","url":"http://127.0.0.1:8799/api/","header":"X"}]}"#;
        assert!(
            !read_page_asks(json, false).1.is_empty(),
            "not on a server people use"
        );
        let (asks, problems) = read_page_asks(json, true);
        assert!(problems.is_empty(), "{problems:?}");
        assert!(
            page_fetch_allowed(
                &asks,
                &fetch("http://127.0.0.1:8799/api/x", "GET", None),
                true
            )
            .is_ok()
        );
        assert!(
            page_fetch_allowed(
                &asks,
                &fetch("http://127.0.0.1:8799/api/x", "GET", None),
                false
            )
            .is_err()
        );
        for url in [
            "http://localhost.evil.com/api/",
            "http://127.0.0.2/api/",
            "http://example.com/api/",
        ] {
            let json =
                format!(r#"{{"requests":[{{"secret":"A_KEY","url":"{url}","header":"X"}}]}}"#);
            assert!(!read_page_asks(json.as_bytes(), true).1.is_empty(), "{url}");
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
        // Whatever a page asks to fetch, what's allowed goes to an ask's
        // host, under its path by whole segments, with one of its methods,
        // and nothing in its path that could climb out.
        #[test]
        fn fuzzed_requests(
            path in "[a-z0-9./%;_\\\\-]{0,40}",
            query in "[a-z0-9=&_A-Z%]{0,30}",
            host in prop::sample::select(vec!["api.hubapi.com", "api.stripe.com", "evil.com", "api.hubapi.com.evil.com"]),
            method in prop::sample::select(vec!["GET", "POST", "DELETE", "get", "TRACE"]),
            header in prop::sample::select(vec!["Accept", "Range", "X-HTTP-Method-Override", "Authorization", "cf-ray", "Accept-Charset", "X-Original-URL", "Notion-Version"]),
        ) {
            let asks = hubspot();
            let fetched = fetch(&format!("https://{host}/{path}?{query}"), method, Some((header, "1")));
            if let Ok((ask, url)) = page_fetch_allowed(&asks, &fetched, false) {
                let allowed = url::Url::parse(&asks[ask].url).unwrap();
                prop_assert_eq!(allowed.host(), url.host());
                prop_assert!(under(url.path(), allowed.path()), "{} under {}", url.path(), allowed.path());
                prop_assert!(asks[ask].methods.contains(&method.to_ascii_uppercase()));
                prop_assert!(path_problem(url.path()).is_none());
                prop_assert!(!never_header(header));
                prop_assert!(PAGE_FETCH_HEADERS.contains(&header.to_ascii_lowercase().as_str()));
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

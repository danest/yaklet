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

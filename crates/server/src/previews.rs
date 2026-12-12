//! Previews of the links in messages: a page's title, description and
//! picture, or a linked picture or GIF itself.
//!
//! The workspace fetches them just after a message is sent, so sites see
//! the server, never the people reading. Each picture is copied into R2 next
//! to shared images and served the same way, to the same people.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::time::Duration;

use futures_util::StreamExt;
use futures_util::future::{Either, select};
use worker::*;
use yaklet_protocol::{IMAGE_TYPES, ImageInfo, LinkPreview, find_links, image_name, link_url};

use crate::http::random_hex;

/// Most links previewed in one message.
const MAX_LINKS: usize = 3;
/// How long one fetch may take, start to finish.
const TIMEOUT: Duration = Duration::from_secs(6);
/// How much of a page is read: enough for its `<head>`.
const MAX_PAGE_BYTES: usize = 512 * 1024;
/// Largest picture copied. Most pages' pictures are far less; a picture is
/// held in memory while it's copied, so this stays small.
const MAX_PICTURE_BYTES: usize = 5 * 1024 * 1024;
/// Redirects followed, each checked like the address it came from.
const MAX_REDIRECTS: usize = 5;
/// Widest or tallest picture kept, in pixels.
const MAX_PICTURE_SIDE: usize = 20_000;
const USER_AGENT: &str = "Mozilla/5.0 (compatible; yaklet link preview)";

/// Previews of the links in `body` that have something to show, in order.
/// One at a time, so a message's pictures are never all in memory at once.
pub async fn previews_for(bucket: &Bucket, workspace: &str, body: &str) -> Vec<LinkPreview> {
    let mut found = Vec::new();
    for url in links_to_preview(body) {
        if let Some(preview) = preview(bucket, workspace, &url).await {
            found.push(preview);
        }
    }
    found
}

/// The addresses in `body` worth previewing: the first few, once each.
fn links_to_preview(body: &str) -> Vec<String> {
    let mut urls: Vec<String> = Vec::new();
    for range in find_links(body) {
        let url = link_url(&body[range]);
        if !urls.contains(&url) && fetchable(&url) {
            urls.push(url);
        }
        if urls.len() == MAX_LINKS {
            break;
        }
    }
    urls
}

/// Only addresses on the internet: not this machine or a private network.
fn fetchable(url: &str) -> bool {
    let Ok(url) = Url::parse(url) else {
        return false;
    };
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    // "localhost." is localhost.
    let host = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.');
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => public_v4(ip),
        Ok(IpAddr::V6(ip)) => {
            let s = ip.segments();
            let octets = ip.octets();
            let embedded = Ipv4Addr::new(octets[12], octets[13], octets[14], octets[15]);
            if ip.is_loopback() || ip.is_unspecified() {
                false
            } else if let Some(v4) = ip.to_ipv4() {
                // ::ffff:127.0.0.1, and the older ::127.0.0.1, are 127.0.0.1.
                public_v4(v4)
            } else if s[0] == 0x64 && s[1] == 0xff9b {
                // NAT64 reaches the IPv4 address in the last 32 bits. The
                // local-use prefix, 64:ff9b:1::/48, puts it elsewhere.
                s[2..6] == [0; 4] && public_v4(embedded)
            } else {
                !(s[..4] == [0; 4]
                    || s[0] & 0xfe00 == 0xfc00 // unique local
                    || s[0] & 0xffc0 == 0xfe80 // link local
                    || s[0] & 0xffc0 == 0xfec0 // site local, from before
                    || s[0] & 0xff00 == 0xff00 // multicast
                    || s[0] == 0x2002 // 6to4, which wraps an IPv4 address
                    || (s[0] == 0x2001 && s[1] == 0) // Teredo, likewise
                    || (s[0] == 0x2001 && s[1] == 0x0db8)) // documentation
            }
        }
        Err(_) => {
            let host = host.to_ascii_lowercase();
            host.contains('.')
                && !["localhost", ".local", ".internal", ".lan", ".home.arpa"]
                    .iter()
                    .any(|private| {
                        host == private.trim_start_matches('.') || host.ends_with(private)
                    })
        }
    }
}

/// Whether an IPv4 address is out on the internet, not this machine, a
/// private or carrier network, or a range set aside.
fn public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_multicast()
        || a == 0
        || a >= 240
        || (a == 100 && (64..128).contains(&b))
        || (a == 192 && b == 0 && c == 0)
        || (a == 198 && (18..20).contains(&b)))
}

/// What `url` points to, or `None` if it can't be fetched in time or has
/// nothing to show.
async fn preview(bucket: &Bucket, workspace: &str, url: &str) -> Option<LinkPreview> {
    let fetched = fetch(url).await?;
    if fetched.is_picture() {
        let image = store(bucket, workspace, url, fetched).await?;
        return Some(LinkPreview {
            url: url.to_string(),
            site: None,
            title: None,
            description: None,
            image: Some(image),
        });
    }
    let page = Page::parse(&String::from_utf8_lossy(&fetched.bytes));
    let picture = page
        .image
        .as_deref()
        .and_then(|src| fetched.url.join(src).ok())
        .filter(|src| fetchable(src.as_str()));
    let image = match picture {
        Some(src) => match fetch(src.as_str()).await {
            Some(fetched) if fetched.is_picture() => {
                store(bucket, workspace, src.as_str(), fetched).await
            }
            _ => None,
        },
        None => None,
    };
    if page.title.is_none() && page.description.is_none() {
        return None;
    }
    Some(LinkPreview {
        url: url.to_string(),
        site: page.site,
        title: page.title,
        description: page.description,
        image,
    })
}

struct Fetched {
    content_type: String,
    bytes: Vec<u8>,
    /// Where it was fetched from in the end, after any redirects.
    url: Url,
}

impl Fetched {
    fn is_picture(&self) -> bool {
        IMAGE_TYPES.contains(&self.content_type.as_str())
    }
}

/// Fetches a page (the start of it) or a picture (all of it), giving up
/// after [`TIMEOUT`] or on anything else.
async fn fetch(url: &str) -> Option<Fetched> {
    let controller = AbortController::default();
    let signal = controller.signal();
    let work = async {
        let headers = Headers::new();
        headers.set("User-Agent", USER_AGENT).ok()?;
        headers
            .set(
                "Accept",
                "text/html,application/xhtml+xml,image/webp,image/*;q=0.8",
            )
            .ok()?;
        let mut init = RequestInit::new();
        init.with_headers(headers);
        // Each redirect is checked like the first address, so a public page
        // can't send the server on to a private one.
        init.with_redirect(RequestRedirect::Manual);
        let mut at = Url::parse(url).ok()?;
        let mut redirects = 0;
        let mut response = loop {
            let request = Request::new_with_init(at.as_str(), &init).ok()?;
            let response = Fetch::Request(request)
                .send_with_signal(&signal)
                .await
                .ok()?;
            if !(300..400).contains(&response.status_code()) {
                break response;
            }
            redirects += 1;
            let next = response.headers().get("Location").ok()??;
            at = at.join(&next).ok()?;
            if redirects > MAX_REDIRECTS || !fetchable(at.as_str()) {
                return None;
            }
        };
        if !(200..300).contains(&response.status_code()) {
            return None;
        }
        let content_type = response.headers().get("Content-Type").ok()??;
        let mut content_type = content_type.split(';').next()?.trim().to_ascii_lowercase();
        if content_type == "image/jpg" {
            content_type = "image/jpeg".to_string();
        }
        let picture = IMAGE_TYPES.contains(&content_type.as_str());
        let page = matches!(content_type.as_str(), "text/html" | "application/xhtml+xml");
        if !picture && !page {
            return None;
        }
        let limit = if picture {
            MAX_PICTURE_BYTES
        } else {
            MAX_PAGE_BYTES
        };
        let declared = response
            .headers()
            .get("Content-Length")
            .ok()
            .flatten()
            .and_then(|length| length.parse::<usize>().ok());
        if picture && declared.is_some_and(|length| length > limit) {
            return None;
        }
        let mut stream = response.stream().ok()?;
        let mut bytes = Vec::new();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.ok()?;
            let room = limit - bytes.len();
            if chunk.len() > room && picture {
                return None;
            }
            bytes.extend_from_slice(&chunk[..room.min(chunk.len())]);
            // For HTML only the head is needed. A picture must fit whole.
            if !picture && bytes.len() == limit {
                break;
            }
        }
        Some(Fetched {
            content_type,
            bytes,
            url: at,
        })
    };
    let work = std::pin::pin!(work);
    let timer = std::pin::pin!(Delay::from(TIMEOUT));
    let fetched = match select(work, timer).await {
        Either::Left((fetched, _)) => fetched,
        Either::Right(_) => None,
    };
    // Stop anything still coming: a page read only as far as its head, or
    // a fetch that ran out of time.
    controller.abort();
    fetched
}

/// Copies a fetched picture into R2, as `<workspace>/<id>` like a shared
/// image.
async fn store(bucket: &Bucket, workspace: &str, url: &str, fetched: Fetched) -> Option<ImageInfo> {
    let size = imagesize::blob_size(&fetched.bytes).ok()?;
    let sensible = 1..=MAX_PICTURE_SIDE;
    if !sensible.contains(&size.width) || !sensible.contains(&size.height) {
        return None;
    }
    let id = random_hex(16).ok()?;
    let length = fetched.bytes.len() as u64;
    bucket
        .put(format!("{workspace}/{id}"), fetched.bytes)
        .http_metadata(HttpMetadata {
            content_type: Some(fetched.content_type.clone()),
            ..Default::default()
        })
        .execute()
        .await
        .ok()?;
    let name = Url::parse(url)
        .ok()
        .and_then(|url| url.path_segments()?.next_back().map(percent_decode))
        .unwrap_or_default();
    Some(ImageInfo {
        id,
        name: image_name(&name),
        content_type: fetched.content_type,
        size: length,
        width: size.width as u32,
        height: size.height as u32,
    })
}

/// Turns `%28` and friends in a URL back into the characters they stand for.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What a page says about itself in its `<head>`: Open Graph and Twitter
/// tags, falling back to its title and description.
#[derive(Debug, Default, PartialEq)]
struct Page {
    site: Option<String>,
    title: Option<String>,
    description: Option<String>,
    /// Its picture's address, maybe relative to the page.
    image: Option<String>,
}

impl Page {
    fn parse(html: &str) -> Self {
        let lower = html.to_ascii_lowercase();
        let head_end = lower.find("</head>").unwrap_or(html.len());
        let (html, lower) = (&html[..head_end], &lower[..head_end]);

        let mut meta: HashMap<String, String> = HashMap::new();
        for tag in tags(html, lower, "meta") {
            let attributes = attributes(tag);
            let key = ["property", "name", "itemprop"]
                .iter()
                .find_map(|name| attributes.get(*name));
            if let (Some(key), Some(content)) = (key, attributes.get("content")) {
                meta.entry(key.to_ascii_lowercase())
                    .or_insert_with(|| content.clone());
            }
        }
        let title_tag = lower.find("<title").and_then(|start| {
            let open_end = start + lower[start..].find('>')? + 1;
            let close = open_end + lower[open_end..].find("</title")?;
            Some(html[open_end..close].to_string())
        });
        let pick = |keys: &[&str], fallback: Option<&String>, limit: usize| {
            keys.iter()
                .filter_map(|key| meta.get(*key))
                .chain(fallback)
                .map(|text| tidy(&decode_entities(text), limit))
                .find(|text| !text.is_empty())
        };
        Page {
            site: pick(&["og:site_name", "application-name"], None, 60),
            title: pick(&["og:title", "twitter:title"], title_tag.as_ref(), 200),
            description: pick(
                &["og:description", "twitter:description", "description"],
                None,
                300,
            ),
            image: [
                "og:image:secure_url",
                "og:image:url",
                "og:image",
                "twitter:image",
                "twitter:image:src",
            ]
            .iter()
            .filter_map(|key| meta.get(*key))
            .map(|src| decode_entities(src).trim().to_string())
            .find(|src| !src.is_empty()),
        }
    }
}

/// The insides of each `<name …>` tag, such as `meta property="og:title"
/// content="Hi"`. `lower` is `html` in lowercase, to find tags in any case.
fn tags<'a>(html: &'a str, lower: &str, name: &str) -> Vec<&'a str> {
    let open = format!("<{name}");
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = lower[from..].find(&open) {
        let start = from + at + open.len();
        // `<metadata>` isn't `<meta>`.
        if !lower[start..]
            .chars()
            .next()
            .is_some_and(|c| c.is_whitespace() || c == '/' || c == '>')
        {
            from = start;
            continue;
        }
        // To the closing `>`, which may not be inside quotes.
        let mut quote = None;
        let mut end = None;
        for (offset, c) in html[start..].char_indices() {
            match (quote, c) {
                (None, '"' | '\'') => quote = Some(c),
                (Some(q), c) if c == q => quote = None,
                (None, '>') => {
                    end = Some(start + offset);
                    break;
                }
                _ => {}
            }
        }
        let Some(end) = end else { break };
        found.push(&html[start..end]);
        from = end;
    }
    found
}

/// A tag's attributes, names in lowercase. Values may be in double quotes,
/// single quotes or none.
fn attributes(tag: &str) -> HashMap<String, String> {
    let mut found = HashMap::new();
    let mut rest = tag.trim_start_matches('/').trim_start();
    while !rest.is_empty() {
        let name_end = rest
            .find(|c: char| c.is_whitespace() || c == '=' || c == '/')
            .unwrap_or(rest.len());
        let name = rest[..name_end].to_ascii_lowercase();
        rest = rest[name_end..].trim_start();
        let mut value = String::new();
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start();
            let (text, remainder) = match after.chars().next() {
                Some(q @ ('"' | '\'')) => match after[1..].find(q) {
                    Some(close) => (&after[1..1 + close], &after[2 + close..]),
                    None => (&after[1..], ""),
                },
                _ => {
                    let end = after.find(char::is_whitespace).unwrap_or(after.len());
                    (&after[..end], &after[end..])
                }
            };
            value = text.to_string();
            rest = remainder;
        }
        if !name.is_empty() {
            found.entry(name).or_insert(value);
        }
        rest = rest.trim_start_matches('/').trim_start();
    }
    found
}

/// Turns `&amp;`, `&#39;`, `&#x2019;` and friends back into characters.
fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        // Only the next ten bytes can finish an entity. Searching the
        // entire suffix for each bare ampersand is quadratic.
        let decoded = rest
            .as_bytes()
            .iter()
            .take(11)
            .position(|&b| b == b';')
            .and_then(|end| {
                let entity = &rest[1..end];
                let c = match entity {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    "apos" => '\'',
                    "nbsp" => ' ',
                    _ => {
                        let number = entity.strip_prefix('#')?;
                        let code = match number.strip_prefix(['x', 'X']) {
                            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                            None => number.parse().ok()?,
                        };
                        char::from_u32(code)?
                    }
                };
                Some((c, end))
            });
        match decoded {
            Some((c, end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// One line, at most `limit` characters, ending in "…" when cut.
fn tidy(text: &str, limit: usize) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let line = words.join(" ");
    if line.chars().count() <= limit {
        return line;
    }
    let cut: String = line.chars().take(limit - 1).collect();
    format!("{}…", cut.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    proptest::proptest! {
        #[test]
        fn fuzzed_preview_fields_are_bounded(
            parts in proptest::collection::vec(
                "(?s).{0,16}|</?title>|<meta |og:title|description|content=|&amp;|&#x[a-f0-9]+;|[\"'=/>]+", 0..30
            )
        ) {
            let html = parts.concat();
            let page = Page::parse(&html);
            for (field, max) in [(page.site, 60), (page.title, 200), (page.description, 300)] {
                if let Some(text) = field {
                    proptest::prop_assert!(text.chars().count() <= max);
                    proptest::prop_assert!(!text.contains(['\r', '\n']));
                }
            }
            proptest::prop_assert!(decode_entities(&html).len() <= html.len());
        }
    }

    #[test]
    fn pages_describe_themselves() {
        let html = r#"<!doctype html><html><head>
            <title>Fallback title</title>
            <META property="og:title" content="Rust 1.100.0 is out">
            <meta name="description" content='The &quot;never&quot; type, &amp; more'>
            <meta property="og:site_name" content="Rust Blog" />
            <meta content="/images/rust.png" property="og:image">
            </head><body><meta property="og:title" content="not this"></body></html>"#;
        assert_eq!(
            Page::parse(html),
            Page {
                site: Some("Rust Blog".into()),
                title: Some("Rust 1.100.0 is out".into()),
                description: Some("The \"never\" type, & more".into()),
                image: Some("/images/rust.png".into()),
            }
        );
    }

    #[test]
    fn a_plain_page_falls_back_to_its_title() {
        let page = Page::parse("<html><head><title>\n  Lunch   menu &#8211; Café\n</title></head>");
        assert_eq!(page.title.as_deref(), Some("Lunch menu – Café"));
        assert_eq!(page.description, None);
        assert_eq!(
            Page::parse("<html><metadata>hi</metadata></html>"),
            Page::default()
        );
    }

    #[test]
    fn file_names_in_links_are_decoded() {
        assert_eq!(
            percent_decode("Rotating_earth_%28large%29.gif"),
            "Rotating_earth_(large).gif"
        );
        assert_eq!(percent_decode("caf%C3%A9.png"), "café.png");
        assert_eq!(percent_decode("100%.png"), "100%.png");
    }

    #[test]
    fn long_text_is_cut_short() {
        let long = "word ".repeat(100);
        let cut = tidy(&long, 20);
        assert_eq!(cut.chars().count(), 20);
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn only_public_web_addresses_are_fetched() {
        assert!(fetchable(
            "https://blog.rust-lang.org/2026/11/12/Rust-1.100.0/"
        ));
        assert!(fetchable("http://93.184.216.34/"));
        assert!(fetchable("http://[2606:4700:4700::1111]/"));
        assert!(fetchable("http://[64:ff9b::5db8:d822]/"));
        for private in [
            "http://localhost:8787/",
            "http://127.0.0.1/",
            "http://10.0.0.5/",
            "http://192.168.1.1/",
            "http://169.254.169.254/latest/meta-data",
            "http://[::1]/",
            "http://printer.local/",
            "http://intranet/",
            "ftp://example.com/",
            "http://localhost.:8787/dev/mail",
            "http://[::ffff:127.0.0.1]/",
            "http://[::ffff:169.254.169.254]/",
            "http://[64:ff9b::a00:1]/",
            "http://100.64.0.1/",
            "http://0.0.0.0/",
            "http://198.18.0.1/",
            "http://[ff02::1]/",
            "http://[::127.0.0.1]/",
            "http://[::ffff:0:7f00:1]/",
            "http://[2002:7f00:1::]/",
            "http://[fec0::1]/",
            "http://[64:ff9b:1::a00:1]/",
            "http://[2001:0:4136:e378::1]/",
        ] {
            assert!(!fetchable(private), "{private}");
        }
    }

    #[test]
    fn a_message_previews_a_few_links_once_each() {
        let body =
            "https://a.com https://a.com www.b.com http://localhost/ https://c.com https://d.com";
        assert_eq!(
            links_to_preview(body),
            ["https://a.com", "https://www.b.com", "https://c.com"]
        );
    }
}

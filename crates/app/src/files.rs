//! Files other than images: PDFs, documents, spreadsheets, anything. They're
//! sent as they are, shown in a message as a card, and opened in whichever
//! app the Mac picks for them.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use gpui::{RenderImage, SharedString};
use yaklet_protocol::{FileInfo, MAX_FILE_BYTES, file_name};

use crate::api::{self, Api};
use crate::{images, pdf};

/// How big a picture of a file sent with it is, across or down: twice the
/// most it's shown in a message, for Retina screens.
const PREVIEW_PIXELS: u32 = 720;
/// The same, for the picture shown when a file is opened in the app.
const VIEW_PIXELS: u32 = 1600;
/// The most text of a file shown in the app, in bytes.
const MAX_TEXT_SHOWN: usize = 100_000;
/// How long Quick Look gets to draw a file. It never finishes for some,
/// such as a damaged spreadsheet.
const QUICK_LOOK_TIME: Duration = Duration::from_secs(5);

/// Whether the file at `path` is a picture to show in the message rather
/// than a file to download: by what it starts with, not by its name.
/// Camera raw photos (DNG, NEF, CR2, ARW…) and many scans start like a TIFF
/// but are kept as they are, so only a .tif or .tiff counts.
pub fn is_image(path: &Path) -> bool {
    let mut head = Vec::new();
    let read = std::fs::File::open(path).and_then(|file| file.take(64).read_to_end(&mut head));
    if read.is_err() || !images::is_image(&head) {
        return false;
    }
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    !images::is_tiff(&head)
        || matches!(
            extension(&name.unwrap_or_default()).as_str(),
            "tif" | "tiff"
        )
}

/// A file found fit to send as it is.
#[derive(Clone)]
pub struct Checked {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
}

/// Whether the file at `path` can be sent: not a folder, not empty, and no
/// bigger than [`MAX_FILE_BYTES`].
pub fn check(path: &Path) -> std::result::Result<Checked, String> {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    match std::fs::metadata(path) {
        Ok(metadata) if metadata.is_dir() => Err(format!("{name} is a folder. Zip it to send it.")),
        Ok(metadata) if metadata.len() == 0 => Err(format!("{name} is empty.")),
        Ok(metadata) if metadata.len() > MAX_FILE_BYTES => Err(format!(
            "{name} is too big to send: files can be up to {}.",
            images::human_size(MAX_FILE_BYTES)
        )),
        Ok(metadata) => Ok(Checked {
            path: path.to_path_buf(),
            name,
            size: metadata.len(),
        }),
        Err(_) => Err(format!("Couldn’t open {name}.")),
    }
}

/// Quick Look's picture of the file at `path`, as macOS shows it in
/// Finder, at most `size` pixels across or down, as PNG bytes. `None` if it
/// can't draw one in time.
fn quick_look(path: &Path, size: u32) -> Option<Vec<u8>> {
    #[cfg(target_os = "macos")]
    {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let out = std::env::temp_dir().join(format!(
            "yaklet-quick-look-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&out).ok()?;
        let mut child = std::process::Command::new("/usr/bin/qlmanage")
            .arg("-t")
            .arg("-s")
            .arg(size.to_string())
            .arg("-o")
            .arg(&out)
            .arg(path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .ok()?;
        let deadline = Instant::now() + QUICK_LOOK_TIME;
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
            }
        }
        let name = path.file_name()?.to_string_lossy().into_owned();
        let png = std::fs::read(out.join(format!("{name}.png"))).ok();
        let _ = std::fs::remove_dir_all(&out);
        png
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (path, size);
        None
    }
}

/// Whether Quick Look draws what's in a file of this name, as opposed to
/// just an icon, or nothing at all. Plain and rich text are left out: Quick
/// Look draws them in Dark Mode's colours when the Mac is in it, which
/// everyone else would then see.
fn has_picture(name: &str) -> bool {
    matches!(
        extension(name).as_str(),
        "pdf"
            | "doc"
            | "docx"
            | "xls"
            | "xlsx"
            | "ppt"
            | "pptx"
            | "pages"
            | "numbers"
            | "key"
            | "odt"
            | "ods"
            | "odp"
            | "csv"
            | "html"
            | "htm"
            | "svg"
            | "eps"
            | "mp4"
            | "mov"
            | "m4v"
    )
}

/// A picture of a file to send with it, such as its first page, for its
/// card in the message. `None` for kinds there's no picture of.
pub fn preview_of(file: &Checked) -> Option<images::Upload> {
    if !has_picture(&file.name) {
        return None;
    }
    let png = quick_look(&file.path, PREVIEW_PIXELS)?;
    images::from_bytes(format!("{}.png", file.name), png).ok()
}

/// Whether a file of this name is text worth showing as it is.
fn is_text(name: &str) -> bool {
    matches!(
        extension(name).as_str(),
        "txt"
            | "md"
            | "csv"
            | "tsv"
            | "json"
            | "xml"
            | "log"
            | "yml"
            | "yaml"
            | "toml"
            | "ini"
            | "sql"
            | "sh"
            | "py"
            | "js"
            | "ts"
            | "rs"
            | "go"
            | "rb"
            | "java"
            | "c"
            | "h"
            | "css"
            | "eml"
            | "ics"
            | "vcf"
    )
}

/// What the app shows of a downloaded file when it's opened.
pub enum Viewable {
    /// A PDF, drawn a page at a time as it's read: the size of each page
    /// shown, up to [`pdf::MAX_PAGES`], and how many it has in all.
    Pdf(Vec<pdf::Page>, usize),
    /// Text, and whether there's more than is shown.
    Text(SharedString, bool),
    /// Quick Look's picture of it, such as a document's first page.
    Picture(Arc<RenderImage>),
    /// Nothing to show: it has to be opened in another app.
    Nothing,
}

/// Works out what to show of the downloaded file at `path`.
pub fn viewable(path: &Path, name: &str) -> Viewable {
    if extension(name) == "pdf"
        && let Some((pages, total)) = pdf::Document::open(path).and_then(|pdf| pdf.pages())
    {
        return Viewable::Pdf(pages, total);
    }
    if is_text(name)
        && let Some(text) = text_of(path)
    {
        return text;
    }
    if matches!(extension(name).as_str(), "rtf")
        && let Some(text) = rich_text_of(path)
    {
        return text;
    }
    if has_picture(name)
        && let Some(png) = quick_look(path, VIEW_PIXELS)
        && let Ok(picture) = images::decode(&png, "image/png", VIEW_PIXELS)
    {
        return Viewable::Picture(picture);
    }
    Viewable::Nothing
}

/// The start of a text file, if it is text.
fn text_of(path: &Path) -> Option<Viewable> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_TEXT_SHOWN as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    let more = bytes.len() > MAX_TEXT_SHOWN;
    bytes.truncate(MAX_TEXT_SHOWN);
    // Cut at the end of a character, then insist on the rest being text.
    let text = match std::str::from_utf8(&bytes) {
        Ok(text) => text,
        Err(error) if more && error.error_len().is_none() => {
            std::str::from_utf8(&bytes[..error.valid_up_to()]).ok()?
        }
        Err(_) => return None,
    };
    Some(Viewable::Text(text.to_string().into(), more))
}

/// The words of a rich text file, by way of macOS's `textutil`.
fn rich_text_of(path: &Path) -> Option<Viewable> {
    #[cfg(target_os = "macos")]
    {
        let output = std::process::Command::new("/usr/bin/textutil")
            .args(["-convert", "txt", "-stdout"])
            .arg(path)
            .stderr(std::process::Stdio::null())
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
        let more = text.len() > MAX_TEXT_SHOWN;
        if more {
            let mut end = MAX_TEXT_SHOWN;
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            text.truncate(end);
        }
        Some(Viewable::Text(text.into(), more))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        None
    }
}

/// Copies a downloaded file into the Downloads folder.
pub fn save_copy(path: &Path, name: &str) -> Option<PathBuf> {
    let mut from = std::fs::File::open(path).ok()?;
    images::save_new(&file_name(name), |to| {
        std::io::copy(&mut from, to).map(|_| ())
    })
}

/// The lowercase extension of `name`, if it has one.
fn extension(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => extension.to_ascii_lowercase(),
        _ => String::new(),
    }
}

/// What to tell the server a file is, from its name.
pub fn content_type(name: &str) -> &'static str {
    match extension(name).as_str() {
        "pdf" => "application/pdf",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "pages" => "application/vnd.apple.pages",
        "numbers" => "application/vnd.apple.numbers",
        "key" => "application/vnd.apple.keynote",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "rtf" => "application/rtf",
        "txt" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "json" => "application/json",
        "xml" => "application/xml",
        "html" | "htm" => "text/html",
        "ics" => "text/calendar",
        "vcf" => "text/vcard",
        "eml" => "message/rfc822",
        "zip" => "application/zip",
        "gz" => "application/gzip",
        "svg" => "image/svg+xml",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "wav" => "audio/wav",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        _ => "application/octet-stream",
    }
}

/// The kind of file, as its card says it: "PDF", "Word document", or its
/// extension.
pub fn kind(name: &str) -> String {
    let extension = extension(name);
    let known = match extension.as_str() {
        "pdf" => "PDF",
        "doc" | "docx" => "Word document",
        "xls" | "xlsx" => "Excel spreadsheet",
        "ppt" | "pptx" => "PowerPoint",
        "pages" => "Pages document",
        "numbers" => "Numbers spreadsheet",
        "key" => "Keynote",
        "csv" => "CSV",
        "txt" | "md" | "rtf" => "Text",
        "zip" | "gz" => "Archive",
        "mp3" | "m4a" | "wav" => "Audio",
        "mp4" | "mov" => "Video",
        "" => "File",
        _ => "",
    };
    if known.is_empty() {
        extension.to_ascii_uppercase()
    } else {
        known.to_string()
    }
}

/// The short label on a file's badge, such as "PDF", and the color family
/// it takes: documents blue, spreadsheets green, slides orange, PDFs red.
pub fn badge(name: &str) -> (String, Tint) {
    let extension = extension(name);
    let tint = match extension.as_str() {
        "pdf" => Tint::Red,
        "doc" | "docx" | "pages" | "odt" | "rtf" | "txt" | "md" => Tint::Blue,
        "xls" | "xlsx" | "numbers" | "ods" | "csv" => Tint::Green,
        "ppt" | "pptx" | "key" => Tint::Orange,
        _ => Tint::Slate,
    };
    let label: String = extension
        .chars()
        .take(4)
        .collect::<String>()
        .to_ascii_uppercase();
    (
        if label.is_empty() {
            "FILE".into()
        } else {
            label
        },
        tint,
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tint {
    Red,
    Blue,
    Green,
    Orange,
    Slate,
}

/// Downloads a file for another app to open, under its own name in a
/// folder of its own, and marks it as downloaded so macOS checks it as it
/// would anything from the internet. A file never changes once shared, so
/// one already downloaded is opened again as it is.
pub fn copy_for_opening(api: &Api, workspace: &str, file: &FileInfo) -> api::Result<PathBuf> {
    // The id becomes part of a path, so only plain ones.
    if file.id.is_empty() || !file.id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("That file can’t be opened.".to_string());
    }
    let folder = images::open_folder().join(&file.id);
    let path = folder.join(file_name(&file.name));
    if path.exists() {
        return Ok(path);
    }
    std::fs::create_dir_all(&folder).map_err(|_| "Couldn’t make room to open it.".to_string())?;
    // Its own name, as it may be downloading twice at once (two windows).
    static PARTIALS: AtomicUsize = AtomicUsize::new(0);
    let partial = folder.join(format!(
        ".partial-{}",
        PARTIALS.fetch_add(1, Ordering::Relaxed)
    ));
    let downloaded = std::fs::File::create(&partial)
        .map_err(|_| "Couldn’t make room to open it.".to_string())
        .and_then(|mut out| {
            // Marked before it has its name, so it's never there unmarked.
            images::quarantine(&partial);
            api.download_file(workspace, &file.id, &mut out)
        })
        .and_then(|_| {
            std::fs::rename(&partial, &path).map_err(|_| "Couldn’t open it.".to_string())
        });
    match downloaded {
        Ok(()) => Ok(path),
        // The other download got there first.
        Err(_) if path.exists() => {
            let _ = std::fs::remove_file(&partial);
            Ok(path)
        }
        Err(problem) => {
            let _ = std::fs::remove_file(&partial);
            Err(problem)
        }
    }
}

/// Downloads a file into the Downloads folder, numbering its name if one
/// like it is there already.
pub fn save_to_downloads(api: &Api, workspace: &str, file: &FileInfo) -> api::Result<PathBuf> {
    let mut problem = None;
    let saved = images::save_new(&file_name(&file.name), |out| {
        api.download_file(workspace, &file.id, out)
            .map(|_| ())
            .map_err(|error| {
                problem = Some(error);
                std::io::Error::other("download failed")
            })
    });
    saved.ok_or_else(|| problem.unwrap_or_else(|| "Couldn’t save it to Downloads.".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_described_by_their_extension() {
        assert_eq!(content_type("Invoice 1042.PDF"), "application/pdf");
        assert_eq!(content_type("notes"), "application/octet-stream");
        assert_eq!(content_type(".bashrc"), "application/octet-stream");
        assert_eq!(kind("contract.docx"), "Word document");
        assert_eq!(kind("data.parquet"), "PARQUET");
        assert_eq!(kind("README"), "File");
        assert_eq!(badge("q3.xlsx"), ("XLSX".to_string(), Tint::Green));
        assert_eq!(badge("archive.tar.gz"), ("GZ".to_string(), Tint::Slate));
        assert_eq!(badge("Makefile"), ("FILE".to_string(), Tint::Slate));
    }

    #[test]
    fn images_are_told_apart_by_their_bytes() {
        let folder = std::env::temp_dir().join(format!("yaklet-files-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let png = folder.join("not-really.pdf");
        std::fs::write(&png, b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR").unwrap();
        let pdf = folder.join("looks-like.png");
        std::fs::write(&pdf, b"%PDF-1.7\n").unwrap();
        assert!(is_image(&png));
        assert!(!is_image(&pdf));
        // A camera raw starts like a TIFF, but goes as it is.
        let tiff = b"II*\0\x08\0\0\0";
        let scan = folder.join("scan.tif");
        std::fs::write(&scan, tiff).unwrap();
        let raw = folder.join("IMG_1042.NEF");
        std::fs::write(&raw, tiff).unwrap();
        assert!(is_image(&scan));
        assert!(!is_image(&raw));
        assert!(!is_image(&folder.join("missing")));
        let _ = std::fs::remove_dir_all(&folder);
    }
}

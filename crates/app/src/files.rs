//! Files other than images: PDFs, documents, spreadsheets, anything. They're
//! sent as they are, shown in a message as a card, and opened in whichever
//! app the Mac picks for them.

use std::io::Read;
use std::path::{Path, PathBuf};

use yaklet_protocol::{FileInfo, MAX_FILE_BYTES, file_name};

use crate::api::{self, Api};
use crate::images;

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
    let partial = folder.join(".partial");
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
    if let Err(problem) = downloaded {
        let _ = std::fs::remove_file(&partial);
        return Err(problem);
    }
    Ok(path)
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

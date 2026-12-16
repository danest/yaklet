//! Shared images: getting one ready to send, decoding one to show, and
//! keeping fetched ones on disk.
//!
//! The server keeps PNG, JPEG, GIF and WebP (see `IMAGE_TYPES`), which every
//! browser can show as well. Other images are converted before sending:
//! HEIC and AVIF photos, which iPhones and Macs make, become JPEG through
//! macOS's own `sips`; TIFF, BMP and ICO become PNG, losing nothing.

use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use gpui::RenderImage;
use image::codecs::gif::GifDecoder;
use image::codecs::webp::WebPDecoder;
use image::metadata::Orientation;
use image::{
    AnimationDecoder, DynamicImage, Frame, ImageDecoder, ImageFormat, ImageReader, imageops,
};
use yaklet_protocol::{MAX_IMAGE_BYTES, MAX_PICTURE_SIDE};

/// An error message that is safe to show the person.
pub type Result<T> = std::result::Result<T, String>;

/// An image ready to upload.
pub struct Upload {
    pub name: String,
    /// One of `IMAGE_TYPES`.
    pub content_type: &'static str,
    pub bytes: Vec<u8>,
    /// The right way up (see `ImageInfo`).
    pub width: u32,
    pub height: u32,
}

/// Reads an image file and gets it ready to send.
pub fn from_path(path: &Path) -> Result<Upload> {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "image".to_string());
    let size = std::fs::metadata(path)
        .map_err(|_| format!("Couldn’t open {name}."))?
        .len();
    // Converting often shrinks a photo a lot, so allow for that here and
    // check the size that will actually be sent below.
    if size > MAX_IMAGE_BYTES * 4 {
        return Err(too_big(&name));
    }
    let bytes = std::fs::read(path).map_err(|_| format!("Couldn’t open {name}."))?;
    prepare(name, bytes)
}

/// Pixels across a picture of someone: sharp at the biggest it's shown,
/// on a Retina screen, and small to send.
pub const PICTURE_PIXELS: u32 = 512;

/// Reads an image file and makes a picture of someone from it: its middle
/// square, at most [`PICTURE_PIXELS`] across, as a JPEG, or a PNG if it
/// has see-through parts, as a logo might.
pub fn picture_from_path(path: &Path) -> Result<Upload> {
    picture_from(&from_path(path)?)
}

fn picture_from(upload: &Upload) -> Result<Upload> {
    let failed = |_| unreadable(&upload.name);
    let format =
        ImageFormat::from_mime_type(upload.content_type).ok_or_else(|| unreadable(&upload.name))?;
    // An animation gives its first frame.
    let mut decoder = ImageReader::with_format(Cursor::new(&upload.bytes), format)
        .into_decoder()
        .map_err(failed)?;
    check_size(decoder.dimensions(), MAX_STILL_PIXELS)?;
    decoder.set_limits(decoding_limits()).map_err(failed)?;
    let image = upright(decoder).map_err(failed)?;
    let side = image.width().min(image.height());
    let square = image.crop_imm(
        (image.width() - side) / 2,
        (image.height() - side) / 2,
        side,
        side,
    );
    let square = if side > PICTURE_PIXELS {
        square.resize_exact(
            PICTURE_PIXELS,
            PICTURE_PIXELS,
            imageops::FilterType::Lanczos3,
        )
    } else {
        square
    };
    let see_through =
        square.color().has_alpha() && square.to_rgba8().pixels().any(|pixel| pixel[3] < 255);
    let mut bytes = Vec::new();
    let (content_type, extension) = if see_through {
        square
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .map_err(failed)?;
        ("image/png", "png")
    } else {
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 88);
        square
            .to_rgb8()
            .write_with_encoder(encoder)
            .map_err(failed)?;
        ("image/jpeg", "jpg")
    };
    Ok(Upload {
        name: renamed(&upload.name, extension),
        content_type,
        width: square.width(),
        height: square.height(),
        bytes,
    })
}

/// Gets an image made in memory ready to send, such as a picture of a file.
pub fn from_bytes(name: String, bytes: Vec<u8>) -> Result<Upload> {
    prepare(name, bytes)
}

/// Gets a pasted image ready to send.
pub fn from_clipboard(image: &gpui::Image) -> Result<Upload> {
    let name = format!("Pasted image.{}", image.format.extension());
    prepare(name, image.bytes.clone())
}

fn prepare(name: String, bytes: Vec<u8>) -> Result<Upload> {
    let upload = match kind(&bytes) {
        Some(Kind::Shared(format)) => {
            let (width, height) = measure(&bytes, format).ok_or_else(|| unreadable(&name))?;
            Upload {
                content_type: content_type(format),
                name,
                bytes,
                width,
                height,
            }
        }
        Some(Kind::Lossless(format)) => to_png(&name, &bytes, format)?,
        Some(Kind::Photo) => to_jpeg(&name, &bytes)?,
        None => return Err(format!("{name} isn’t an image yaklet can share.")),
    };
    if upload.bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err(too_big(&upload.name));
    }
    Ok(upload)
}

enum Kind {
    /// Sent as it is.
    Shared(ImageFormat),
    /// Converted to PNG.
    Lossless(ImageFormat),
    /// HEIC or AVIF, converted to JPEG.
    Photo,
}

/// Whether bytes starting like `head` are an image yaklet can share,
/// perhaps after converting it: a few dozen bytes are enough to tell.
pub fn is_image(head: &[u8]) -> bool {
    kind(head).is_some()
}

/// Whether bytes starting like `head` are laid out as a TIFF, as camera raw
/// photos and many scans are too.
pub fn is_tiff(head: &[u8]) -> bool {
    image::guess_format(head).ok() == Some(ImageFormat::Tiff)
}

/// What an image is, from its first bytes rather than its name.
fn kind(bytes: &[u8]) -> Option<Kind> {
    // HEIC and AVIF are both in an ISO media file: "ftyp" and a brand.
    if bytes.get(4..8) == Some(b"ftyp".as_slice()) {
        let brand = bytes.get(8..12)?;
        let photo: [&[u8]; 9] = [
            b"heic", b"heix", b"hevc", b"hevx", b"heim", b"heis", b"mif1", b"msf1", b"avif",
        ];
        return photo.contains(&brand).then_some(Kind::Photo);
    }
    match image::guess_format(bytes).ok()? {
        format @ (ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Gif | ImageFormat::WebP) => {
            Some(Kind::Shared(format))
        }
        format @ (ImageFormat::Tiff | ImageFormat::Bmp | ImageFormat::Ico) => {
            Some(Kind::Lossless(format))
        }
        ImageFormat::Avif => Some(Kind::Photo),
        _ => None,
    }
}

fn content_type(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Png => "image/png",
        ImageFormat::Gif => "image/gif",
        ImageFormat::WebP => "image/webp",
        _ => "image/jpeg",
    }
}

/// Width and height the right way up, read from the header alone.
fn measure(bytes: &[u8], format: ImageFormat) -> Option<(u32, u32)> {
    let mut decoder = ImageReader::with_format(Cursor::new(bytes), format)
        .into_decoder()
        .ok()?;
    let (width, height) = decoder.dimensions();
    let sideways = matches!(
        decoder.orientation().ok()?,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    );
    (width > 0 && height > 0).then_some(if sideways {
        (height, width)
    } else {
        (width, height)
    })
}

fn to_png(name: &str, bytes: &[u8], format: ImageFormat) -> Result<Upload> {
    let decoder = ImageReader::with_format(Cursor::new(bytes), format)
        .into_decoder()
        .map_err(|_| unreadable(name))?;
    let image = upright(decoder).map_err(|_| unreadable(name))?;
    let mut png = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .map_err(|_| unreadable(name))?;
    Ok(Upload {
        name: renamed(name, "png"),
        content_type: "image/png",
        width: image.width(),
        height: image.height(),
        bytes: png,
    })
}

#[cfg(target_os = "macos")]
fn to_jpeg(name: &str, bytes: &[u8]) -> Result<Upload> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let folder = std::env::temp_dir().join(format!(
        "yaklet-convert-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let converted = (|| {
        std::fs::create_dir_all(&folder).ok()?;
        let (input, output) = (folder.join("photo"), folder.join("photo.jpg"));
        std::fs::write(&input, bytes).ok()?;
        let status = std::process::Command::new("/usr/bin/sips")
            .args(["-s", "format", "jpeg", "-s", "formatOptions", "85"])
            .arg(&input)
            .arg("--out")
            .arg(&output)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .ok()?;
        if !status.success() {
            return None;
        }
        std::fs::read(&output).ok()
    })();
    let _ = std::fs::remove_dir_all(&folder);

    let jpeg = converted.ok_or_else(|| unreadable(name))?;
    let (width, height) = measure(&jpeg, ImageFormat::Jpeg).ok_or_else(|| unreadable(name))?;
    Ok(Upload {
        name: renamed(name, "jpg"),
        content_type: "image/jpeg",
        bytes: jpeg,
        width,
        height,
    })
}

#[cfg(not(target_os = "macos"))]
fn to_jpeg(name: &str, _: &[u8]) -> Result<Upload> {
    Err(format!(
        "{name} is a HEIC or AVIF photo, which yaklet can only convert on a Mac so far."
    ))
}

/// "IMG_0042.HEIC" becomes "IMG_0042.jpg".
fn renamed(name: &str, extension: &str) -> String {
    Path::new(name)
        .with_extension(extension)
        .to_string_lossy()
        .into_owned()
}

fn unreadable(name: &str) -> String {
    format!("Couldn’t read {name} as an image.")
}

fn too_big(name: &str) -> String {
    format!(
        "{name} is too big to share. Images can be up to {} MB.",
        MAX_IMAGE_BYTES / 1024 / 1024
    )
}

/// Decodes an image to show it at most `max` pixels across or down, so a
/// 12-megapixel photo shown small doesn't hold 48 MB. Animated GIFs and WebPs
/// keep every frame.
pub fn decode(bytes: &[u8], content_type: &str, max: u32) -> Result<Arc<RenderImage>> {
    let failed = |_| "Couldn’t show this image.".to_string();
    // A big picture takes hundreds of megabytes while it's decoded; one at a
    // time, so a message of several can't take gigabytes at once.
    let big = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()
        .and_then(|reader| reader.into_dimensions().ok())
        .is_some_and(|(width, height)| u64::from(width) * u64::from(height) > BIG_PIXELS);
    let _turn = big.then(|| {
        BIG_DECODE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    });
    let format = ImageFormat::from_mime_type(content_type)
        .or_else(|| image::guess_format(bytes).ok())
        .ok_or("Couldn’t show this image.")?;
    let mut frames: Vec<Frame> = match format {
        ImageFormat::Gif => {
            let mut decoder = GifDecoder::new(Cursor::new(bytes)).map_err(failed)?;
            check_size(decoder.dimensions(), MAX_ANIMATION_PIXELS)?;
            decoder.set_limits(decoding_limits()).map_err(failed)?;
            fit_frames(decoder.into_frames(), max)?
        }
        ImageFormat::WebP => {
            let mut decoder = WebPDecoder::new(Cursor::new(bytes)).map_err(failed)?;
            if decoder.has_animation() {
                check_size(decoder.dimensions(), MAX_ANIMATION_PIXELS)?;
                decoder.set_limits(decoding_limits()).map_err(failed)?;
                let _ = decoder.set_background_color(image::Rgba([0, 0, 0, 0]));
                fit_frames(decoder.into_frames(), max)?
            } else {
                check_size(decoder.dimensions(), MAX_STILL_PIXELS)?;
                decoder.set_limits(decoding_limits()).map_err(failed)?;
                vec![Frame::new(
                    fit(upright(decoder).map_err(failed)?, max).into_rgba8(),
                )]
            }
        }
        format => {
            let mut decoder = ImageReader::with_format(Cursor::new(bytes), format)
                .into_decoder()
                .map_err(failed)?;
            check_size(decoder.dimensions(), MAX_STILL_PIXELS)?;
            decoder.set_limits(decoding_limits()).map_err(failed)?;
            vec![Frame::new(
                fit(upright(decoder).map_err(failed)?, max).into_rgba8(),
            )]
        }
    };
    // gpui draws BGRA.
    for frame in &mut frames {
        for pixel in frame.buffer_mut().as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
    }
    Ok(Arc::new(RenderImage::new(frames)))
}

/// Decodes someone's picture to show it at most `max` pixels across. Only
/// a PNG or a JPEG of at most [`MAX_PICTURE_SIDE`] each way, whatever it
/// claims to be: anyone can upload one, and every app decodes it.
pub fn decode_picture(bytes: &[u8], max: u32) -> Result<Arc<RenderImage>> {
    let refused = || "Couldn’t show this picture.".to_string();
    let (format, content_type) = match image::guess_format(bytes) {
        Ok(ImageFormat::Png) => (ImageFormat::Png, "image/png"),
        Ok(ImageFormat::Jpeg) => (ImageFormat::Jpeg, "image/jpeg"),
        _ => return Err(refused()),
    };
    let (width, height) = ImageReader::with_format(Cursor::new(bytes), format)
        .into_dimensions()
        .map_err(|_| refused())?;
    if !(1..=MAX_PICTURE_SIDE).contains(&width) || !(1..=MAX_PICTURE_SIDE).contains(&height) {
        return Err(refused());
    }
    decode(bytes, content_type, max)
}

/// The most pixels a still image may have: 64 megapixels, more than any
/// phone camera. Decoding takes four bytes a pixel, so this caps it at
/// 256 MB, however small the file.
const MAX_STILL_PIXELS: u64 = 64_000_000;
/// The most pixels one frame of an animation may have. Every frame is
/// drawn at this size before it's shrunk.
const MAX_ANIMATION_PIXELS: u64 = 4096 * 4096;
/// Frames of an animation kept, and the most memory they may take once
/// shrunk. A longer animation stops early rather than taking more.
const MAX_FRAMES: usize = 500;
const MAX_FRAME_BYTES: usize = 200 * 1024 * 1024;

/// Refuses an image too big to decode safely, before any of it is decoded:
/// a tiny file can claim a huge picture.
fn check_size((width, height): (u32, u32), max_pixels: u64) -> Result<()> {
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > max_pixels {
        Err("This image is too big to show.".to_string())
    } else {
        Ok(())
    }
}

/// Limits for the decoders themselves, which otherwise trust the file.
fn decoding_limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(20_000);
    limits.max_image_height = Some(20_000);
    limits.max_alloc = Some(MAX_STILL_PIXELS * 4 + 64 * 1024 * 1024);
    limits
}

/// Decodes a still image the way its camera meant it to be seen.
fn upright(decoder: impl ImageDecoder) -> image::ImageResult<DynamicImage> {
    let mut decoder = decoder;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(image)
}

fn fit(image: DynamicImage, max: u32) -> DynamicImage {
    if image.width() > max || image.height() > max {
        image.thumbnail(max, max)
    } else {
        image
    }
}

/// Shrinks an animation's frames as each is decoded, so only one is ever
/// full size, and stops at [`MAX_FRAMES`] or [`MAX_FRAME_BYTES`].
fn fit_frames(frames: image::Frames<'_>, max: u32) -> Result<Vec<Frame>> {
    let mut kept = Vec::new();
    let mut bytes = 0;
    for frame in frames {
        let frame = frame.map_err(|_| "Couldn’t show this image.".to_string())?;
        let (width, height) = frame.buffer().dimensions();
        let frame = if width <= max && height <= max {
            frame
        } else {
            let scale = max as f32 / width.max(height) as f32;
            let (left, top, delay) = (frame.left(), frame.top(), frame.delay());
            let buffer = imageops::thumbnail(
                frame.buffer(),
                ((width as f32 * scale) as u32).max(1),
                ((height as f32 * scale) as u32).max(1),
            );
            Frame::from_parts(buffer, left, top, delay)
        };
        bytes += frame.buffer().len();
        kept.push(frame);
        if kept.len() >= MAX_FRAMES || bytes >= MAX_FRAME_BYTES {
            break;
        }
    }
    if kept.is_empty() {
        return Err("Couldn’t show this image.".to_string());
    }
    Ok(kept)
}

/// gpui's name for an image type, for putting one on the clipboard.
pub fn gpui_format(content_type: &str) -> Option<gpui::ImageFormat> {
    gpui::ImageFormat::from_mime_type(content_type)
}

/// Pictures bigger than this decode one at a time; see [`decode`].
const BIG_PIXELS: u64 = 16_000_000;
static BIG_DECODE: std::sync::Mutex<()> = std::sync::Mutex::new(());

// --- Keeping fetched images ---

/// Kept images not shown for this long are deleted when the app starts.
const CACHE_UNUSED_FOR: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// The most kept images take up; those shown longest ago go first.
const CACHE_MAX_BYTES: u64 = 1024 * 1024 * 1024;

fn cache_folder() -> Option<PathBuf> {
    Some(dirs::cache_dir()?.join("yaklet").join("images"))
}

/// Where a fetched image is kept. Image ids are random and an image never
/// changes, so a kept one never goes stale.
fn cache_path(id: &str) -> Option<PathBuf> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    Some(cache_folder()?.join(id))
}

/// The image's bytes, if they were kept. Marks it as just used, so it's
/// kept longest.
pub fn cached(id: &str) -> Option<Vec<u8>> {
    let mut file = std::fs::File::options()
        .read(true)
        .write(true)
        .open(cache_path(id)?)
        .ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    let _ = file.set_modified(SystemTime::now());
    Some(bytes)
}

/// Deletes kept images not shown in a month, and those shown longest ago
/// while they take more than [`CACHE_MAX_BYTES`]. Run at startup, off the
/// main thread.
pub fn tidy_cache() {
    let Some(entries) = cache_folder().and_then(|folder| std::fs::read_dir(folder).ok()) else {
        return;
    };
    let now = SystemTime::now();
    let mut kept = Vec::new();
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let path = entry.path();
        let used = meta.modified().unwrap_or(now);
        let unused_for = now.duration_since(used).unwrap_or_default();
        // A partial file an hour old was left by a write that never finished.
        let abandoned = path
            .extension()
            .is_some_and(|ext| ext.to_string_lossy().starts_with("partial"))
            && unused_for > Duration::from_secs(60 * 60);
        if abandoned || unused_for > CACHE_UNUSED_FOR {
            let _ = std::fs::remove_file(&path);
        } else {
            kept.push((used, meta.len(), path));
        }
    }
    kept.sort_by_key(|(used, ..)| std::cmp::Reverse(*used));
    let mut total = 0;
    for (_, size, path) in kept {
        total += size;
        if total > CACHE_MAX_BYTES {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Deletes every kept image, and the copies made for opening in other
/// apps, as when signing out.
pub fn clear_cache() {
    CACHE_CLEARED.fetch_add(1, Ordering::SeqCst);
    if let Some(folder) = cache_folder() {
        let _ = std::fs::remove_dir_all(folder);
    }
    let _ = std::fs::remove_dir_all(open_folder());
}

/// Where copies made for opening in other apps go.
pub fn open_folder() -> PathBuf {
    std::env::temp_dir().join("yaklet-open")
}

/// Forgets a kept copy, as when it turns out not to decode.
pub fn forget(id: &str) {
    if let Some(path) = cache_path(id) {
        let _ = std::fs::remove_file(path);
    }
}

/// Counts the times the cache was cleared, so a fetch that started before
/// signing out doesn't put its image back afterwards.
static CACHE_CLEARED: AtomicUsize = AtomicUsize::new(0);
/// Tells apart files being written at once.
static PARTIALS: AtomicUsize = AtomicUsize::new(0);

/// What to pass [`keep`]: taken before fetching.
pub fn cache_generation() -> usize {
    CACHE_CLEARED.load(Ordering::SeqCst)
}

/// Keeps an image's bytes for next time, unless the cache was cleared since
/// `generation`. Best effort: a failure only means fetching it again.
pub fn keep(id: &str, bytes: &[u8], generation: usize) {
    if cache_generation() != generation {
        return;
    }
    let Some(path) = cache_path(id) else {
        return;
    };
    let Some(folder) = path.parent() else {
        return;
    };
    // Written beside it and renamed, so a half-written file is never read;
    // each under its own name, as two windows may fetch it at once.
    let partial = path.with_extension(format!(
        "partial-{}-{}",
        std::process::id(),
        PARTIALS.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::create_dir_all(folder)
        .and_then(|_| std::fs::write(&partial, bytes))
        .and_then(|_| std::fs::rename(&partial, &path));
}

/// The name to give a shared image's file: its name, with the extension
/// its type calls for, whatever the uploader called it. A file named
/// "invoice.terminal" would otherwise open in Terminal, not as a picture.
fn file_name(name: &str, content_type: &str) -> Option<String> {
    let extension = match content_type {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        _ => return None,
    };
    let name = yaklet_protocol::image_name(name);
    let stem = match name.rsplit_once('.') {
        Some((stem, _)) => stem.trim(),
        None => name.trim(),
    };
    let stem = if stem.is_empty() { "image" } else { stem };
    Some(format!("{stem}.{extension}"))
}

/// A kept image's bytes, if they really are the type it was shared as.
fn kept_as(id: &str, content_type: &str) -> Option<Vec<u8>> {
    let bytes = cached(id)?;
    let format = image::guess_format(&bytes).ok()?;
    (ImageFormat::from_mime_type(content_type) == Some(format)).then_some(bytes)
}

/// Marks a file as downloaded, so macOS treats it as it would any file from
/// the internet.
pub fn quarantine(path: &Path) {
    #[cfg(target_os = "macos")]
    {
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let _ = std::process::Command::new("/usr/bin/xattr")
            .arg("-w")
            .arg("com.apple.quarantine")
            .arg(format!("0081;{seconds:x};yaklet;"))
            .arg(path)
            .status();
    }
    #[cfg(not(target_os = "macos"))]
    let _ = path;
}

/// A copy of a kept image under its own name, for another app to open.
pub fn copy_for_opening(id: &str, name: &str, content_type: &str) -> Option<PathBuf> {
    // Checked before it's part of a path.
    cache_path(id)?;
    let bytes = kept_as(id, content_type)?;
    let folder = open_folder().join(id);
    std::fs::create_dir_all(&folder).ok()?;
    let path = folder.join(file_name(name, content_type)?);
    if !path.exists() {
        std::fs::write(&path, bytes).ok()?;
        quarantine(&path);
    }
    Some(path)
}

/// Saves a kept image to the Downloads folder without replacing anything
/// there, numbering the name as Finder does: "cat.gif", "cat 2.gif", ….
pub fn save_to_downloads(id: &str, name: &str, content_type: &str) -> Option<PathBuf> {
    let name = file_name(name, content_type)?;
    let bytes = kept_as(id, content_type)?;
    save_new(&name, |file| std::io::Write::write_all(file, &bytes))
}

/// Writes a new file in the Downloads folder with `write`, without
/// replacing anything there: "cat.gif", then "cat 2.gif" and so on, as
/// Finder numbers them. Marks it as downloaded.
pub fn save_new(
    name: &str,
    write: impl FnOnce(&mut std::fs::File) -> std::io::Result<()>,
) -> Option<PathBuf> {
    let folder = dirs::download_dir()?;
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, format!(".{extension}")),
        _ => (name, String::new()),
    };
    for n in 1..1000 {
        let candidate = if n == 1 {
            folder.join(name)
        } else {
            folder.join(format!("{stem} {n}{extension}"))
        };
        let mut file = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => file,
            // Taken: try the next number.
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return None,
        };
        // Marked before anything's in it, so it's never there unmarked.
        quarantine(&candidate);
        // A full disk, say: don't leave half a file, or try 999 more.
        if write(&mut file).is_err() {
            let _ = std::fs::remove_file(&candidate);
            return None;
        }
        return Some(candidate);
    }
    None
}

/// "840 KB", "3.2 MB".
pub fn human_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{} KB", (bytes + 512) / 1024)
    } else {
        format!("{:.1} MB", bytes as f64 / 1024. / 1024.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

    /// How big images in the message list are decoded.
    const LIST_PIXELS: u32 = 720;

    fn png(image: &DynamicImage) -> Vec<u8> {
        let mut bytes = Vec::new();
        image
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .unwrap();
        bytes
    }

    #[test]
    fn pictures_are_the_middle_square_made_small() {
        // A wide photo, red with a blue middle third: the square from its
        // middle is all blue.
        let wide = ImageBuffer::from_fn(1500, 1000, |x, _| {
            if (500..1000).contains(&x) {
                Rgba([0, 0, 255, 255])
            } else {
                Rgba([255, 0, 0, 255])
            }
        });
        let wide = DynamicImage::ImageRgba8(wide);
        let picture = picture_from(&from_bytes("wide.png".into(), png(&wide)).unwrap()).unwrap();
        assert_eq!(picture.content_type, "image/jpeg");
        assert_eq!(picture.name, "wide.jpg");
        assert_eq!((picture.width, picture.height), (512, 512));
        let decoded = image::load_from_memory(&picture.bytes).unwrap().to_rgb8();
        assert_eq!(decoded.dimensions(), (512, 512));
        let middle = decoded.get_pixel(256, 256);
        assert!(middle[2] > 200 && middle[0] < 60, "{middle:?}");

        // A small logo with see-through parts stays its size, as a PNG.
        let logo = ImageBuffer::from_fn(80, 120, |x, _| {
            Rgba([0, 0, 0, if x < 40 { 0 } else { 255 }])
        });
        let logo = DynamicImage::ImageRgba8(logo);
        let picture = picture_from(&from_bytes("logo.png".into(), png(&logo)).unwrap()).unwrap();
        assert_eq!(picture.content_type, "image/png");
        assert_eq!((picture.width, picture.height), (80, 80));

        // Shown only if it's a PNG or JPEG of a sensible size.
        assert!(decode_picture(&picture.bytes, 80).is_ok());
        assert!(decode_picture(b"GIF89a....", 80).is_err());
        let huge = DynamicImage::ImageRgba8(ImageBuffer::new(MAX_PICTURE_SIDE + 1, 1));
        assert!(decode_picture(&png(&huge), 80).is_err());

        assert!(
            picture_from(&Upload {
                name: "broken.png".into(),
                content_type: "image/png",
                bytes: b"not a png".to_vec(),
                width: 1,
                height: 1,
            })
            .is_err()
        );
    }

    /// A GIF of `frames` one-pixel frames on a canvas of any size: a few
    /// dozen bytes that claim a picture as big as they like.
    fn tiny_gif(width: u16, height: u16, frames: usize) -> Vec<u8> {
        let mut gif = b"GIF89a".to_vec();
        gif.extend(width.to_le_bytes());
        gif.extend(height.to_le_bytes());
        // A two-color palette: black and white.
        gif.extend([0x80, 0, 0, 0, 0, 0, 255, 255, 255]);
        for _ in 0..frames {
            gif.extend([0x21, 0xF9, 4, 0, 10, 0, 0, 0]);
            gif.extend([0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0]);
            gif.extend([2, 2, 0x44, 0x01, 0]);
        }
        gif.push(0x3B);
        gif
    }

    #[test]
    fn a_tiny_file_claiming_a_huge_picture_is_refused() {
        let bomb = tiny_gif(65535, 65535, 1);
        assert!(bomb.len() < 100);
        assert!(decode(&bomb, "image/gif", LIST_PIXELS).is_err());
    }

    #[test]
    fn big_animations_are_shrunk_frame_by_frame() {
        // Each frame is drawn 1500 x 1500 before shrinking: 9 MB apiece, kept
        // only until it's shrunk.
        let image = decode(&tiny_gif(1500, 1500, 8), "image/gif", LIST_PIXELS).unwrap();
        assert_eq!(image.frame_count(), 8);
        for frame in 0..image.frame_count() {
            let size = image.size(frame);
            assert!(size.width.0 <= LIST_PIXELS as i32 && size.height.0 <= LIST_PIXELS as i32);
        }
    }

    #[test]
    fn saved_images_get_the_extension_their_type_calls_for() {
        assert_eq!(
            file_name("Invoice.terminal", "image/png").unwrap(),
            "Invoice.png"
        );
        assert_eq!(file_name("../../cat.gif", "image/gif").unwrap(), "cat.gif");
        assert_eq!(file_name("photo", "image/jpeg").unwrap(), "photo.jpg");
        assert_eq!(file_name(".webp", "image/webp").unwrap(), "image.webp");
        assert!(file_name("x.png", "text/html").is_none());
    }

    fn encoded(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
        let image = DynamicImage::ImageRgba8(ImageBuffer::from_pixel(
            width,
            height,
            Rgba([200, 40, 40, 255]),
        ));
        let mut bytes = Vec::new();
        let image = if format == ImageFormat::Jpeg || format == ImageFormat::Bmp {
            DynamicImage::ImageRgb8(image.into_rgb8())
        } else {
            image
        };
        image
            .write_to(&mut Cursor::new(&mut bytes), format)
            .unwrap();
        bytes
    }

    #[test]
    fn shareable_images_are_sent_as_they_are() {
        let png = encoded(30, 20, ImageFormat::Png);
        let upload = prepare("dot.png".into(), png.clone()).unwrap();
        assert_eq!(upload.content_type, "image/png");
        assert_eq!((upload.width, upload.height), (30, 20));
        assert_eq!(upload.bytes, png);
        assert_eq!(upload.name, "dot.png");

        // The bytes decide the type, not the name.
        let upload = prepare("not-really.png".into(), encoded(4, 4, ImageFormat::Gif)).unwrap();
        assert_eq!(upload.content_type, "image/gif");
    }

    #[test]
    fn other_images_become_png() {
        for format in [ImageFormat::Tiff, ImageFormat::Bmp] {
            let upload = prepare("scan.tif".into(), encoded(12, 9, format)).unwrap();
            assert_eq!(upload.content_type, "image/png");
            assert_eq!(upload.name, "scan.png");
            assert_eq!((upload.width, upload.height), (12, 9));
            assert_eq!(
                image::guess_format(&upload.bytes).unwrap(),
                ImageFormat::Png
            );
        }
    }

    #[test]
    fn photos_from_an_iphone_are_recognised() {
        let mut heic = vec![0, 0, 0, 24];
        heic.extend_from_slice(b"ftypheic");
        assert!(matches!(kind(&heic), Some(Kind::Photo)));
        assert!(kind(b"%PDF-1.7 not an image").is_none());
        assert!(prepare("notes.txt".into(), b"hello".to_vec()).is_err());
    }

    #[test]
    fn decoding_shrinks_big_images_but_not_small_ones() {
        let big = decode(&encoded(400, 100, ImageFormat::Png), "image/png", 200).unwrap();
        assert_eq!(big.size(0).width.0, 200);
        assert_eq!(big.size(0).height.0, 50);
        let small = decode(&encoded(40, 10, ImageFormat::Png), "image/png", 200).unwrap();
        assert_eq!(small.size(0).width.0, 40);
    }

    #[test]
    fn sizes_read_naturally() {
        assert_eq!(human_size(76), "76 B");
        assert_eq!(human_size(1023), "1023 B");
        assert_eq!(human_size(1025), "1 KB");
        assert_eq!(human_size(1536), "2 KB");
        assert_eq!(human_size(2_000), "2 KB");
        assert_eq!(human_size(3_355_443), "3.2 MB");
        assert_eq!(renamed("IMG_0042.HEIC", "jpg"), "IMG_0042.jpg");
    }
}

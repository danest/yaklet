//! Shared images: getting one ready to send, decoding one to show, and
//! keeping fetched ones on disk.
//!
//! The server keeps PNG, JPEG, GIF and WebP (see `IMAGE_TYPES`), which every
//! browser can show as well. Other images are converted before sending:
//! HEIC and AVIF photos, which iPhones and Macs make, become JPEG through
//! macOS's own `sips`; TIFF, BMP and ICO become PNG, losing nothing.

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use gpui::RenderImage;
use image::codecs::gif::GifDecoder;
use image::codecs::webp::WebPDecoder;
use image::metadata::Orientation;
use image::{
    AnimationDecoder, DynamicImage, Frame, ImageDecoder, ImageFormat, ImageReader, imageops,
};
use yaklet_protocol::MAX_IMAGE_BYTES;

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
    let format = ImageFormat::from_mime_type(content_type)
        .or_else(|| image::guess_format(bytes).ok())
        .ok_or("Couldn’t show this image.")?;
    let mut frames: Vec<Frame> = match format {
        ImageFormat::Gif => {
            let decoder = GifDecoder::new(Cursor::new(bytes)).map_err(failed)?;
            fit_frames(decoder.into_frames().collect_frames().map_err(failed)?, max)
        }
        ImageFormat::WebP => {
            let mut decoder = WebPDecoder::new(Cursor::new(bytes)).map_err(failed)?;
            if decoder.has_animation() {
                let _ = decoder.set_background_color(image::Rgba([0, 0, 0, 0]));
                fit_frames(decoder.into_frames().collect_frames().map_err(failed)?, max)
            } else {
                vec![Frame::new(
                    fit(upright(decoder).map_err(failed)?, max).into_rgba8(),
                )]
            }
        }
        format => {
            let decoder = ImageReader::with_format(Cursor::new(bytes), format)
                .into_decoder()
                .map_err(failed)?;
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

fn fit_frames(frames: Vec<Frame>, max: u32) -> Vec<Frame> {
    frames
        .into_iter()
        .map(|frame| {
            let (width, height) = frame.buffer().dimensions();
            if width <= max && height <= max {
                return frame;
            }
            let scale = max as f32 / width.max(height) as f32;
            let (left, top, delay) = (frame.left(), frame.top(), frame.delay());
            let buffer = imageops::thumbnail(
                frame.buffer(),
                ((width as f32 * scale) as u32).max(1),
                ((height as f32 * scale) as u32).max(1),
            );
            Frame::from_parts(buffer, left, top, delay)
        })
        .collect()
}

/// gpui's name for an image type, for putting one on the clipboard.
pub fn gpui_format(content_type: &str) -> Option<gpui::ImageFormat> {
    gpui::ImageFormat::from_mime_type(content_type)
}

// --- Keeping fetched images ---

/// Where a fetched image is kept. Image ids are random and an image never
/// changes, so a kept one never goes stale.
fn cache_path(id: &str) -> Option<PathBuf> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    Some(dirs::cache_dir()?.join("yaklet").join("images").join(id))
}

/// The image's bytes, if they were kept.
pub fn cached(id: &str) -> Option<Vec<u8>> {
    std::fs::read(cache_path(id)?).ok()
}

/// Keeps an image's bytes for next time. Best effort: a failure only means
/// fetching it again.
pub fn keep(id: &str, bytes: &[u8]) {
    let Some(path) = cache_path(id) else {
        return;
    };
    let Some(folder) = path.parent() else {
        return;
    };
    // Written beside it and renamed, so a half-written file is never read.
    let partial = path.with_extension("partial");
    let _ = std::fs::create_dir_all(folder)
        .and_then(|_| std::fs::write(&partial, bytes))
        .and_then(|_| std::fs::rename(&partial, &path));
}

/// A copy of a kept image under its own name, for another app to open.
pub fn copy_for_opening(id: &str, name: &str) -> Option<PathBuf> {
    let folder = std::env::temp_dir().join("yaklet-open").join(id);
    std::fs::create_dir_all(&folder).ok()?;
    let path = folder.join(yaklet_protocol::image_name(name));
    if !path.exists() {
        std::fs::write(&path, cached(id)?).ok()?;
    }
    Some(path)
}

/// Saves a kept image to the Downloads folder without replacing anything
/// there, numbering the name as Finder does: "cat.gif", "cat 2.gif", ….
pub fn save_to_downloads(id: &str, name: &str) -> Option<PathBuf> {
    let folder = dirs::download_dir()?;
    let name = yaklet_protocol::image_name(name);
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem.to_string(), format!(".{extension}")),
        _ => (name.clone(), String::new()),
    };
    let bytes = cached(id)?;
    (1..1000).find_map(|n| {
        let candidate = if n == 1 {
            folder.join(&name)
        } else {
            folder.join(format!("{stem} {n}{extension}"))
        };
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
            .ok()
            .and_then(|mut file| std::io::Write::write_all(&mut file, &bytes).ok())
            .map(|_| candidate)
    })
}

/// "840 KB", "3.2 MB".
pub fn human_size(bytes: u64) -> String {
    if bytes < 1024 * 1024 {
        format!("{} KB", bytes.div_ceil(1024))
    } else {
        format!("{:.1} MB", bytes as f64 / 1024. / 1024.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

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
        assert_eq!(human_size(2_000), "2 KB");
        assert_eq!(human_size(3_355_443), "3.2 MB");
        assert_eq!(renamed("IMG_0042.HEIC", "jpg"), "IMG_0042.jpg");
    }
}

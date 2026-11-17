//! A PDF's pages, drawn by macOS (Core Graphics), to read a shared PDF in
//! the app. The document is opened once and each page drawn when it comes
//! into view, so a long document never has to fit in memory at once.

use std::path::Path;
use std::sync::Arc;

use gpui::RenderImage;

/// Most pages shown in the app. Past this, open it in Preview.
pub const MAX_PAGES: usize = 500;
/// How wide pages are drawn, in pixels: twice the most they're shown
/// across, for Retina screens.
pub const PIXELS_ACROSS: u32 = 1520;
/// The tallest a drawn page may be, in pixels. A very long receipt shows
/// its top rather than taking a great deal of memory.
const MAX_PIXELS_DOWN: u32 = 12_000;

/// A page's size the right way up, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Page {
    pub width: f32,
    pub height: f32,
}

impl Page {
    /// How tall the page is drawn for its width: its own shape, unless
    /// it's so long that only its top is drawn.
    pub fn shown_height(&self, width: f32) -> f32 {
        let tallest = MAX_PIXELS_DOWN as f32 / PIXELS_ACROSS as f32;
        width * (self.height / self.width).min(tallest)
    }
}

/// An open PDF. Core Graphics documents aren't for sharing between
/// threads, so it stays on the one that opened it.
pub struct Document {
    #[cfg(target_os = "macos")]
    inner: objc2_core_foundation::CFRetained<objc2_core_graphics::CGPDFDocument>,
}

impl Document {
    /// Opens the PDF at `path`, if macOS can read it without a password.
    pub fn open(path: &Path) -> Option<Document> {
        #[cfg(target_os = "macos")]
        return macos::open(path).map(|inner| Document { inner });
        #[cfg(not(target_os = "macos"))]
        {
            let _ = path;
            None
        }
    }

    /// Each page's size, up to [`MAX_PAGES`], and how many it has in all.
    pub fn pages(&self) -> Option<(Vec<Page>, usize)> {
        #[cfg(target_os = "macos")]
        return macos::pages(&self.inner);
        #[cfg(not(target_os = "macos"))]
        None
    }

    /// Page `index` (from 0), drawn [`PIXELS_ACROSS`] pixels across on
    /// white, ready to show.
    pub fn draw(&self, index: usize) -> Option<Arc<RenderImage>> {
        #[cfg(target_os = "macos")]
        return macos::draw(&self.inner, index, PIXELS_ACROSS);
        #[cfg(not(target_os = "macos"))]
        {
            let _ = index;
            None
        }
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::f64::consts::FRAC_PI_2;
    use std::path::Path;
    use std::sync::Arc;

    use gpui::RenderImage;
    use objc2_core_foundation::{
        CFRetained, CFString, CFURL, CFURLPathStyle, CGPoint, CGRect, CGSize,
    };
    use objc2_core_graphics::{
        CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo, CGImageByteOrderInfo,
        CGPDFBox, CGPDFDocument, CGPDFPage,
    };

    use super::{MAX_PAGES, MAX_PIXELS_DOWN, Page};

    pub fn open(path: &Path) -> Option<CFRetained<CGPDFDocument>> {
        let path = CFString::from_str(path.to_str()?);
        let url = CFURL::with_file_system_path(
            None,
            Some(&path),
            CFURLPathStyle::CFURLPOSIXPathStyle,
            false,
        )?;
        let document = CGPDFDocument::with_url(Some(&url))?;
        // An encrypted one needs a password, which there's nowhere to give.
        CGPDFDocument::is_unlocked(Some(&document)).then_some(document)
    }

    /// A page's box, how far it's turned (0, 90, 180 or 270 degrees,
    /// clockwise), and its width and height once turned the right way up.
    fn upright(page: &CGPDFPage) -> (CGRect, i32, f64, f64) {
        let rect = CGPDFPage::box_rect(Some(page), CGPDFBox::CropBox);
        let angle = CGPDFPage::rotation_angle(Some(page)).rem_euclid(360);
        let (width, height) = if angle % 180 == 0 {
            (rect.size.width, rect.size.height)
        } else {
            (rect.size.height, rect.size.width)
        };
        (rect, angle, width, height)
    }

    pub fn pages(document: &CGPDFDocument) -> Option<(Vec<Page>, usize)> {
        let total = CGPDFDocument::number_of_pages(Some(document));
        if total == 0 {
            return None;
        }
        let pages = (1..=total.min(MAX_PAGES))
            .map(|number| {
                let page = CGPDFDocument::page(Some(document), number)?;
                let (_, _, width, height) = upright(&page);
                (width > 0. && height > 0.).then_some(Page {
                    width: width as f32,
                    height: height as f32,
                })
            })
            .collect::<Option<Vec<Page>>>()?;
        Some((pages, total))
    }

    pub fn draw(document: &CGPDFDocument, index: usize, width: u32) -> Option<Arc<RenderImage>> {
        let page = CGPDFDocument::page(Some(document), index + 1)?;
        let (rect, angle, page_width, page_height) = upright(&page);
        if page_width <= 0. || page_height <= 0. || width == 0 {
            return None;
        }
        let scale = f64::from(width) / page_width;
        let whole = page_height * scale;
        let height = (whole.round() as u32).clamp(1, MAX_PIXELS_DOWN);
        let (w, h) = (width as usize, height as usize);

        // Drawn straight into memory of our own, four bytes a pixel laid
        // out blue, green, red, alpha: the order gpui draws.
        let mut pixels = vec![0u8; w * h * 4];
        {
            let space = CGColorSpace::new_device_rgb()?;
            let info =
                CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0;
            // SAFETY: `pixels` is `h` rows of `w * 4` bytes, and outlives
            // the context, which is dropped at the end of this block.
            let context = unsafe {
                CGBitmapContextCreate(
                    pixels.as_mut_ptr().cast(),
                    w,
                    h,
                    8,
                    w * 4,
                    Some(&space),
                    info,
                )
            }?;
            let c = Some(&*context);
            CGContext::set_rgb_fill_color(c, 1., 1., 1., 1.);
            CGContext::fill_rect(
                c,
                CGRect::new(CGPoint::new(0., 0.), CGSize::new(w as f64, h as f64)),
            );
            // A page too long to draw whole shows its top: Core Graphics
            // measures up from the bottom, so the rest goes below.
            CGContext::translate_ctm(c, 0., h as f64 - whole);
            // Turn the page the right way up (Core Graphics turns
            // anticlockwise, about the bottom left), then fit its box to
            // the width.
            let (w, whole_height) = (w as f64, whole);
            match angle {
                90 => {
                    CGContext::translate_ctm(c, 0., whole_height);
                    CGContext::rotate_ctm(c, -FRAC_PI_2);
                }
                180 => {
                    CGContext::translate_ctm(c, w, whole_height);
                    CGContext::rotate_ctm(c, 2. * FRAC_PI_2);
                }
                270 => {
                    CGContext::translate_ctm(c, w, 0.);
                    CGContext::rotate_ctm(c, FRAC_PI_2);
                }
                _ => {}
            }
            CGContext::scale_ctm(c, scale, scale);
            CGContext::translate_ctm(c, -rect.origin.x, -rect.origin.y);
            CGContext::draw_pdf_page(c, Some(&page));
        }
        let buffer = image::RgbaImage::from_raw(width, height, pixels)?;
        Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    /// A one-page PDF, `width` by `height` points, turned `rotate`
    /// degrees, with a black square in its bottom left corner.
    fn pdf(width: u32, height: u32, rotate: u32) -> Vec<u8> {
        let content = "0 0 0 rg 0 0 40 40 re f";
        let mut pdf = String::from("%PDF-1.4\n");
        let mut offsets = Vec::new();
        let objects = [
            "<</Type/Catalog/Pages 2 0 R>>".to_string(),
            "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_string(),
            format!(
                "<</Type/Page/Parent 2 0 R/MediaBox[0 0 {width} {height}]/Rotate {rotate}/Contents 4 0 R>>"
            ),
            format!(
                "<</Length {}>>\nstream\n{content}\nendstream",
                content.len()
            ),
        ];
        for (ix, object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.push_str(&format!("{} 0 obj{object}endobj\n", ix + 1));
        }
        let xref = pdf.len();
        pdf.push_str(&format!(
            "xref\n0 {}\n0000000000 65535 f \n",
            objects.len() + 1
        ));
        for offset in offsets {
            pdf.push_str(&format!("{offset:010} 00000 n \n"));
        }
        pdf.push_str(&format!(
            "trailer<</Size {}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        ));
        pdf.into_bytes()
    }

    fn pixel(image: &RenderImage, x: usize, y: usize) -> Vec<u8> {
        let bytes = image.as_bytes(0).unwrap();
        let width = image.size(0).width.0 as usize;
        bytes[(y * width + x) * 4..][..3].to_vec()
    }

    fn size(image: &RenderImage) -> (i32, i32) {
        let size = image.size(0);
        (size.width.0, size.height.0)
    }

    #[test]
    fn pages_are_measured_and_drawn_the_right_way_up() {
        let folder = std::env::temp_dir().join(format!("yaklet-pdf-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let open = |name: &str, bytes: Vec<u8>| {
            let path = folder.join(name);
            std::fs::write(&path, bytes).unwrap();
            Document::open(&path).unwrap()
        };
        let flat = open("flat.pdf", pdf(760, 380, 0));
        let turned = open("turned.pdf", pdf(380, 760, 90));
        assert_eq!(
            flat.pages(),
            Some((
                vec![Page {
                    width: 760.,
                    height: 380.
                }],
                1
            ))
        );
        assert_eq!(
            turned.pages(),
            Some((
                vec![Page {
                    width: 760.,
                    height: 380.
                }],
                1
            ))
        );

        // Drawn at twice its size. The square is in the bottom left, so the
        // top left is white and the bottom left black.
        let drawn = flat.draw(0).unwrap();
        assert_eq!(size(&drawn), (1520, 760));
        assert_eq!(pixel(&drawn, 5, 5), [255, 255, 255]);
        assert_eq!(pixel(&drawn, 5, 755), [0, 0, 0]);
        // Turned a quarter clockwise, its bottom left corner is at the top
        // left.
        let drawn = turned.draw(0).unwrap();
        assert_eq!(size(&drawn), (1520, 760));
        assert_eq!(pixel(&drawn, 5, 5), [0, 0, 0]);
        assert_eq!(pixel(&drawn, 5, 755), [255, 255, 255]);
        assert!(flat.draw(1).is_none());

        // A page too long to draw whole shows its top, at its own shape.
        let long = open("long.pdf", pdf(100, 2000, 0));
        let (pages, _) = long.pages().unwrap();
        assert_eq!(pages[0].shown_height(760.), 760. * 12_000. / 1520.);
        let drawn = long.draw(0).unwrap();
        assert_eq!(size(&drawn), (1520, 12_000));
        // The square at the bottom of the page is cut off.
        assert_eq!(pixel(&drawn, 5, 11_995), [255, 255, 255]);

        assert!(Document::open(&folder.join("missing.pdf")).is_none());
        let _ = std::fs::remove_dir_all(&folder);
    }
}

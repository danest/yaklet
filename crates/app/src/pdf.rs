//! A PDF's pages, drawn by macOS (Core Graphics), to read a shared PDF in
//! the app. Each page is drawn when it comes into view, on its own, so a
//! long document never has to fit in memory at once.

use std::path::Path;
use std::sync::Arc;

use gpui::RenderImage;

/// Most pages shown in the app. Past this, open it in Preview.
pub const MAX_PAGES: usize = 500;

/// A page's size the right way up, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Page {
    pub width: f32,
    pub height: f32,
}

/// The size of each page of the PDF at `path`, up to [`MAX_PAGES`], or
/// `None` if it isn't one macOS can read, or needs a password.
pub fn pages(path: &Path) -> Option<Vec<Page>> {
    #[cfg(target_os = "macos")]
    return macos::pages(path);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        None
    }
}

/// Page `index` (from 0) of the PDF at `path`, drawn `width` pixels
/// across on white, ready to show.
pub fn draw(path: &Path, index: usize, width: u32) -> Option<Arc<RenderImage>> {
    #[cfg(target_os = "macos")]
    return macos::draw(path, index, width);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (path, index, width);
        None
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
        CGBitmapContextCreate, CGBitmapContextGetData, CGColorSpace, CGContext, CGImageAlphaInfo,
        CGImageByteOrderInfo, CGPDFBox, CGPDFDocument, CGPDFPage,
    };

    use super::{MAX_PAGES, Page};

    /// The tallest a drawn page may be, in pixels: a very long receipt is
    /// cut off rather than taking a great deal of memory.
    const MAX_HEIGHT: usize = 16_000;

    fn open(path: &Path) -> Option<CFRetained<CGPDFDocument>> {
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

    pub fn pages(path: &Path) -> Option<Vec<Page>> {
        let document = open(path)?;
        let count = CGPDFDocument::number_of_pages(Some(&document)).min(MAX_PAGES);
        if count == 0 {
            return None;
        }
        (1..=count)
            .map(|number| {
                let page = CGPDFDocument::page(Some(&document), number)?;
                let (_, _, width, height) = upright(&page);
                (width > 0. && height > 0.).then_some(Page {
                    width: width as f32,
                    height: height as f32,
                })
            })
            .collect()
    }

    pub fn draw(path: &Path, index: usize, width: u32) -> Option<Arc<RenderImage>> {
        let document = open(path)?;
        let page = CGPDFDocument::page(Some(&document), index + 1)?;
        let (rect, angle, page_width, page_height) = upright(&page);
        if page_width <= 0. || page_height <= 0. || width == 0 {
            return None;
        }
        let scale = f64::from(width) / page_width;
        let width = width as usize;
        let height = ((page_height * scale).round() as usize).clamp(1, MAX_HEIGHT);

        let space = CGColorSpace::new_device_rgb()?;
        // Four bytes a pixel, laid out blue, green, red, alpha in memory:
        // the order gpui draws.
        let info = CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0;
        // SAFETY: a null buffer asks Core Graphics to make its own, which
        // lives as long as the context.
        let context = unsafe {
            CGBitmapContextCreate(
                std::ptr::null_mut(),
                width,
                height,
                8,
                width * 4,
                Some(&space),
                info,
            )
        }?;
        let c = Some(&*context);
        CGContext::set_rgb_fill_color(c, 1., 1., 1., 1.);
        CGContext::fill_rect(
            c,
            CGRect::new(
                CGPoint::new(0., 0.),
                CGSize::new(width as f64, height as f64),
            ),
        );
        // Turn the page the right way up (Core Graphics turns
        // anticlockwise, from the bottom left), then fit its box to the
        // width.
        let (w, h) = (width as f64, height as f64);
        match angle {
            90 => {
                CGContext::translate_ctm(c, 0., h);
                CGContext::rotate_ctm(c, -FRAC_PI_2);
            }
            180 => {
                CGContext::translate_ctm(c, w, h);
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

        let data = CGBitmapContextGetData(c) as *const u8;
        if data.is_null() {
            return None;
        }
        // SAFETY: the context's buffer is `height` rows of `width * 4`
        // bytes, as asked for, and outlives this copy.
        let bytes = unsafe { std::slice::from_raw_parts(data, width * height * 4) }.to_vec();
        let buffer = image::RgbaImage::from_raw(width as u32, height as u32, bytes)?;
        Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    /// A one-page PDF, 200 by 100 points, turned `rotate` degrees, with a
    /// black square in its bottom left corner.
    fn pdf(rotate: u32) -> Vec<u8> {
        let content = "0 0 0 rg 0 0 40 40 re f";
        let mut pdf = String::from("%PDF-1.4\n");
        let mut offsets = Vec::new();
        let objects = [
            "<</Type/Catalog/Pages 2 0 R>>".to_string(),
            "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_string(),
            format!(
                "<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 100]/Rotate {rotate}/Contents 4 0 R>>"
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

    #[test]
    fn pages_are_measured_and_drawn_the_right_way_up() {
        let folder = std::env::temp_dir().join(format!("yaklet-pdf-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let flat = folder.join("flat.pdf");
        std::fs::write(&flat, pdf(0)).unwrap();
        let turned = folder.join("turned.pdf");
        std::fs::write(&turned, pdf(90)).unwrap();

        assert_eq!(
            pages(&flat),
            Some(vec![Page {
                width: 200.,
                height: 100.
            }])
        );
        assert_eq!(
            pages(&turned),
            Some(vec![Page {
                width: 100.,
                height: 200.
            }])
        );

        // Drawn 400 pixels across: twice its size. The square is in the
        // bottom left, so the top left is white and the bottom left black.
        let drawn = draw(&flat, 0, 400).unwrap();
        let size = drawn.size(0);
        assert_eq!((size.width.0, size.height.0), (400, 200));
        let pixel = |image: &RenderImage, x: usize, y: usize| {
            let bytes = image.as_bytes(0).unwrap();
            let width = image.size(0).width.0 as usize;
            bytes[(y * width + x) * 4..][..3].to_vec()
        };
        assert_eq!(pixel(&drawn, 5, 5), [255, 255, 255]);
        assert_eq!(pixel(&drawn, 5, 195), [0, 0, 0]);
        // Turned a quarter clockwise, the bottom left corner is at the top
        // left.
        let drawn = draw(&turned, 0, 200).unwrap();
        let size = drawn.size(0);
        assert_eq!((size.width.0, size.height.0), (200, 400));
        assert_eq!(pixel(&drawn, 5, 5), [0, 0, 0]);
        assert_eq!(pixel(&drawn, 5, 395), [255, 255, 255]);

        assert_eq!(pages(&folder.join("missing.pdf")), None);
        assert!(draw(&flat, 1, 400).is_none());
        let _ = std::fs::remove_dir_all(&folder);
    }
}

use std::{path::Path, sync::OnceLock};

use image::{Frame, RgbaImage};
use pdfium_render::prelude::*;

use crate::{SelectionBounds, bitmap_dimensions};

fn library() -> Result<&'static Pdfium, String> {
    static PDFIUM: OnceLock<Result<Pdfium, String>> = OnceLock::new();
    PDFIUM
        .get_or_init(|| {
            let library = std::env::var_os("PDFIUM_LIBRARY_PATH").map(std::path::PathBuf::from);
            let bindings = if let Some(path) = library {
                Pdfium::bind_to_library(path)
            } else if let Some(path) = std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(Pdfium::pdfium_platform_library_name_at_path))
                .filter(|path| path.is_file())
            {
                Pdfium::bind_to_library(path)
            } else {
                Pdfium::bind_to_system_library()
            };
            bindings.map(Pdfium::new).map_err(|error| {
                format!(
                    "PDFium unavailable: {error}. Set PDFIUM_LIBRARY_PATH to the PDFium shared library and restart."
                )
            })
        })
        .as_ref()
        .map_err(Clone::clone)
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
pub struct Document {
    inner: PdfDocument<'static>,
    pub page_count: usize,
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
impl Document {
    pub fn open(path: &Path) -> Result<Self, String> {
        let path = path
            .canonicalize()
            .map_err(|error| format!("{}: {error}", path.display()))?;
        if !path.is_file() {
            return Err("The PDF path must point to a file.".into());
        }
        let inner = library()?
            .load_pdf_from_file(&path, None)
            .map_err(|error| format!("PDFium could not open the PDF: {error}"))?;
        let page_count = usize::try_from(inner.pages().len())
            .map_err(|_| "This PDF has an invalid page count.")?;
        if page_count == 0 {
            return Err("This PDF has no pages.".into());
        }
        Ok(Self { inner, page_count })
    }

    fn page(&self, number: usize) -> Result<PdfPage<'_>, String> {
        let index = number
            .checked_sub(1)
            .and_then(|index| index.try_into().ok())
            .ok_or("Page does not exist.")?;
        self.inner
            .pages()
            .get(index)
            .map_err(|error| format!("PDFium could not open page {number}: {error}"))
    }

    pub fn dimensions(&self, number: usize) -> Result<(f64, f64), String> {
        let page = self.page(number)?;
        let dimensions = (
            f64::from(page.width().value),
            f64::from(page.height().value),
        );
        bitmap_dimensions(dimensions.0, dimensions.1, 1)?;
        Ok(dimensions)
    }

    pub fn page_text(&self, number: usize) -> Result<String, String> {
        let page = self.page(number)?;
        let bounds = page
            .boundaries()
            .bounding()
            .map_err(|error| format!("PDFium could not read page {number} bounds: {error}"))?;
        page.text()
            .map(|text| text.inside_rect(bounds.bounds))
            .map_err(|error| format!("PDFium could not extract page {number} text: {error}"))
    }

    pub fn render_file(path: &Path, number: usize, width: u32) -> Result<Frame, String> {
        render(path, number, width)
    }

    pub fn selection_bounds(
        &self,
        number: usize,
        start: (f32, f32),
        end: (f32, f32),
    ) -> Vec<SelectionBounds> {
        self.select(number, start, end).unwrap_or_default()
    }

    fn select(
        &self,
        number: usize,
        start: (f32, f32),
        end: (f32, f32),
    ) -> Option<Vec<SelectionBounds>> {
        if ![start.0, start.1, end.0, end.1]
            .into_iter()
            .all(f32::is_finite)
        {
            return None;
        }
        let page = self.page(number).ok()?;
        let text = page.text().ok()?;
        let chars = text.chars();
        let (w, h) = bitmap_dimensions(
            f64::from(page.width().value),
            f64::from(page.height().value),
            4096,
        )
        .ok()?;
        let config = render_config(w, h);
        let endpoint = |(x, y): (f32, f32)| {
            let (x, y) = page
                .pixels_to_points(
                    (x.clamp(0., 1.) * w as f32).round() as i32,
                    (y.clamp(0., 1.) * h as f32).round() as i32,
                    &config,
                )
                .ok()?;
            chars
                .get_char_near_point(x, PdfPoints::new(24.), y, PdfPoints::new(24.))
                .map(|ch| ch.index())
        };
        let a = endpoint(start)?;
        let b = endpoint(end)?;
        let (mut first, mut last) = (a.min(b), a.max(b));
        let word = |index| {
            chars
                .get(index)
                .ok()
                .and_then(|ch| ch.unicode_char())
                .is_some_and(|ch| ch.is_alphanumeric() || ch == '_' || ch == '\'')
        };
        while first > 0 && word(first) && word(first - 1) {
            first -= 1;
        }
        while last + 1 < chars.len() && word(last) && word(last + 1) {
            last += 1;
        }
        let mut result = Vec::new();
        for segment in text.segments_subset(first, last - first + 1).iter() {
            let rect = segment.bounds();
            let (x1, y1) = page
                .points_to_pixels(rect.left(), rect.top(), &config)
                .ok()?;
            let (x2, y2) = page
                .points_to_pixels(rect.right(), rect.bottom(), &config)
                .ok()?;
            if let Some(rect) = (SelectionBounds {
                x: x1.min(x2) as f32 / w as f32,
                y: y1.min(y2) as f32 / h as f32,
                width: x2.abs_diff(x1) as f32 / w as f32,
                height: y2.abs_diff(y1) as f32 / h as f32,
            })
            .clipped()
            {
                result.push(rect);
            }
        }
        Some(result)
    }
}

fn render_config(width: u32, height: u32) -> PdfRenderConfig {
    PdfRenderConfig::new()
        .set_target_size(width as i32, height as i32)
        .set_format(PdfBitmapFormat::BGRA)
        .set_reverse_byte_order(false)
        .clear_before_rendering(true)
        .set_clear_color(PdfColor::WHITE)
        .render_form_data(false)
        .render_annotations(false)
}

pub fn render(path: &Path, number: usize, width: u32) -> Result<Frame, String> {
    let document = Document::open(path)?;
    let page = document.page(number)?;
    let (width, height) = bitmap_dimensions(
        f64::from(page.width().value),
        f64::from(page.height().value),
        width,
    )?;
    let bitmap = page
        .render_with_config(&render_config(width, height))
        .map_err(|error| format!("PDFium could not render page {number}: {error}"))?;
    RgbaImage::from_raw(
        bitmap.width() as u32,
        bitmap.height() as u32,
        bitmap.as_raw_bytes(),
    )
    .map(Frame::new)
    .ok_or_else(|| "Invalid PDFium bitmap size.".into())
}

#[cfg(test)]
#[path = "../tests/support/mod.rs"]
mod support;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires the external PDFium runtime"]
    fn pdfium_metadata_render_and_selection_follow_crop_rotation() {
        for rotation in [0, 90, 180, 270] {
            let fixture = support::fixture(rotation);
            let document = Document::open(&fixture.0).unwrap();
            assert_eq!(document.page_count, 1);
            let expected = if rotation % 180 == 0 {
                (100., 200.)
            } else {
                (200., 100.)
            };
            assert_eq!(document.dimensions(1).unwrap(), expected);
            assert!(document.dimensions(0).is_err());
            assert!(document.dimensions(2).is_err());
            let text = document.page_text(1).unwrap();
            assert!(
                text.contains("First line") && text.contains("Second line"),
                "{text:?}"
            );
            assert!(document.page_text(0).is_err());
            assert!(document.page_text(2).is_err());
            let frame = Document::render_file(&fixture.0, 1, 300).unwrap();
            let bitmap = frame.buffer();
            let display = |(x, y): (f32, f32)| match rotation {
                90 => (1. - y, x),
                180 => (1. - x, 1. - y),
                270 => (y, 1. - x),
                _ => (x, y),
            };
            let a = display((0.16, 0.28));
            let b = display((0.72, 0.40));
            for (a, b) in [(a, b), (b, a)] {
                let rects = document.selection_bounds(1, a, b);
                assert_eq!(rects.len(), 2, "rotation {rotation}: {rects:?}");
                for rect in rects {
                    assert!(
                        bitmap.enumerate_pixels().any(|(x, y, pixel)| {
                            (rect.x..rect.x + rect.width)
                                .contains(&(x as f32 / bitmap.width() as f32))
                                && (rect.y..rect.y + rect.height)
                                    .contains(&(y as f32 / bitmap.height() as f32))
                                && pixel.0[..3].iter().all(|channel| *channel < 80)
                        }),
                        "rotation {rotation}: {rect:?} missed text"
                    );
                }
            }
            assert!(document.selection_bounds(0, a, b).is_empty());
            assert!(document.selection_bounds(1, (f32::NAN, 0.), b).is_empty());
        }
    }

    #[test]
    #[ignore = "requires the external PDFium runtime"]
    fn pdfium_word_selection_and_bgra() {
        let fixture = support::fixture(0);
        let document = Document::open(&fixture.0).unwrap();
        let bounds = document.selection_bounds(1, (0.24, 0.28), (0.31, 0.28));
        assert_eq!(bounds.len(), 1, "{bounds:?}");
        assert!(bounds[0].x < 0.20, "{bounds:?}");
        assert!(bounds[0].x + bounds[0].width > 0.34, "{bounds:?}");
        let frame = render(&fixture.0, 1, 100).unwrap();
        assert_eq!(frame.buffer().get_pixel(50, 5).0, [0, 0, 255, 255]);
        assert_eq!(frame.buffer().get_pixel(50, 195).0, [255, 0, 0, 255]);
    }
}

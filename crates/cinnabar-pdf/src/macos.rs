use std::path::Path;

use crate::{SelectionBounds, bitmap_dimensions};
use image::{Frame, RgbaImage};
use objc2::{AnyThread, rc::Retained};
use objc2_core_foundation::{CFRetained, CFURL, CGPoint, CGRect, CGSize};
use objc2_core_graphics::*;
use objc2_foundation::{NSString, NSURL};
use objc2_pdf_kit::{PDFDocument, PDFSelectionGranularity};

pub struct Document {
    inner: CFRetained<CGPDFDocument>,
    pdfkit: Retained<PDFDocument>,
    pub page_count: usize,
}

impl Document {
    pub fn open(path: &Path) -> Result<Self, String> {
        let path = path
            .canonicalize()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if !path.is_file() {
            return Err("The PDF path must point to a file.".into());
        }
        let inner = Self::open_core(&path)?;
        let page_count = CGPDFDocument::number_of_pages(Some(&inner));
        let pdfkit_url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
        // SAFETY: The allocated receiver and file URL are valid PDFKit objects.
        let pdfkit = unsafe { PDFDocument::initWithURL(PDFDocument::alloc(), &pdfkit_url) }
            .ok_or("PDFKit could not open this file for text selection.")?;
        Ok(Self {
            inner,
            pdfkit,
            page_count,
        })
    }

    fn open_core(path: &Path) -> Result<CFRetained<CGPDFDocument>, String> {
        let url = CFURL::from_file_path(path).ok_or("Could not create a file URL.")?;
        let inner =
            CGPDFDocument::with_url(Some(&url)).ok_or("Could not open this file as a PDF.")?;
        if !CGPDFDocument::is_unlocked(Some(&inner)) {
            return Err("This PDF requires a password. Open an unlocked copy.".into());
        }
        let page_count = CGPDFDocument::number_of_pages(Some(&inner));
        if page_count == 0 {
            return Err("This PDF has no pages.".into());
        }
        Ok(inner)
    }

    /// Both pointer coordinates and returned rectangles use the displayed crop box,
    /// normalized to 0–1 with the origin at the upper left.
    pub fn selection_bounds(
        &self,
        number: usize,
        start: (f32, f32),
        end: (f32, f32),
    ) -> Vec<SelectionBounds> {
        if ![start.0, start.1, end.0, end.1]
            .into_iter()
            .all(f32::is_finite)
        {
            return Vec::new();
        }
        let Some(index) = number.checked_sub(1) else {
            return Vec::new();
        };
        let Some(render_page) = CGPDFDocument::page(Some(&self.inner), number) else {
            return Vec::new();
        };
        let Ok((w, h)) = Self::page_dimensions(&render_page) else {
            return Vec::new();
        };
        let transform = Self::drawing_transform(&render_page, w, h);
        let to_pdf = |(x, y): (f32, f32)| {
            CGPointApplyAffineTransform(
                CGPoint::new(f64::from(x) * w, (1. - f64::from(y)) * h),
                CGAffineTransformInvert(transform),
            )
        };
        // SAFETY: The index comes from a valid Core Graphics page of the same file.
        let Some(page) = (unsafe { self.pdfkit.pageAtIndex(index) }) else {
            return Vec::new();
        };
        // SAFETY: Both positions are finite points in this page's coordinate space.
        let Some(selection) = (unsafe {
            self.pdfkit
                .selectionFromPage_atPoint_toPage_atPoint_withGranularity(
                    &page,
                    to_pdf(start),
                    &page,
                    to_pdf(end),
                    PDFSelectionGranularity::Word,
                )
        }) else {
            return Vec::new();
        };
        // SAFETY: These selections belong to the same live document and page.
        unsafe { selection.selectionsByLine() }
            .iter()
            .filter_map(|line| {
                let rect =
                    CGRectApplyAffineTransform(unsafe { line.boundsForPage(&page) }, transform);
                let left = (rect.origin.x / w).max(0.);
                let right = ((rect.origin.x + rect.size.width) / w).min(1.);
                let top = (1. - (rect.origin.y + rect.size.height) / h).max(0.);
                let bottom = (1. - rect.origin.y / h).min(1.);
                (right > left && bottom > top).then_some(SelectionBounds {
                    x: left as f32,
                    y: top as f32,
                    width: (right - left) as f32,
                    height: (bottom - top) as f32,
                })
            })
            .collect()
    }

    pub fn dimensions(&self, number: usize) -> Result<(f64, f64), String> {
        let page = CGPDFDocument::page(Some(&self.inner), number).ok_or("Page does not exist.")?;
        Self::page_dimensions(&page)
    }

    pub fn page_text(&self, number: usize) -> Result<String, String> {
        let index = number.checked_sub(1).ok_or("Page does not exist.")?;
        let page = unsafe { self.pdfkit.pageAtIndex(index) }.ok_or("Page does not exist.")?;
        Ok(unsafe { page.string() }
            .map(|text| text.to_string())
            .unwrap_or_default())
    }

    fn page_dimensions(page: &CGPDFPage) -> Result<(f64, f64), String> {
        let rect = CGPDFPage::box_rect(Some(page), CGPDFBox::CropBox);
        let (mut w, mut h) = (rect.size.width, rect.size.height);
        if CGPDFPage::rotation_angle(Some(page)).rem_euclid(180) == 90 {
            std::mem::swap(&mut w, &mut h);
        }
        if !w.is_finite() || !h.is_finite() || w <= 0. || h <= 0. {
            return Err("This page has invalid dimensions.".into());
        }
        Ok((w, h))
    }

    fn drawing_transform(
        page: &CGPDFPage,
        width: f64,
        height: f64,
    ) -> objc2_core_foundation::CGAffineTransform {
        let rect = CGRect::new(CGPoint::new(0., 0.), CGSize::new(width, height));
        CGPDFPage::drawing_transform(Some(page), CGPDFBox::CropBox, rect, 0, true)
    }

    pub fn render_file(path: &Path, number: usize, width: u32) -> Result<Frame, String> {
        let document = Self::open_core(path)?;
        Self::render(&document, number, width)
    }

    fn render(
        document: &CGPDFDocument,
        number: usize,
        requested_width: u32,
    ) -> Result<Frame, String> {
        let page = CGPDFDocument::page(Some(document), number).ok_or("Page does not exist.")?;
        let (w, h) = Self::page_dimensions(&page)?;
        let (width, height) = bitmap_dimensions(w, h, requested_width)?;
        let space = CGColorSpace::new_device_rgb().ok_or("Could not create color space.")?;
        let mut pixels = vec![255u8; width as usize * height as usize * 4];
        // SAFETY: pixels owns width * height * 4 bytes, has a matching row stride,
        // and stays alive until the context is dropped before moving the buffer.
        let context = unsafe {
            CGBitmapContextCreate(
                pixels.as_mut_ptr().cast(),
                width as usize,
                height as usize,
                8,
                width as usize * 4,
                Some(&space),
                CGImageByteOrderInfo::Order32Little.0 | CGImageAlphaInfo::PremultipliedFirst.0,
            )
        }
        .ok_or("Could not allocate a page bitmap.")?;
        let rect = CGRect::new(
            CGPoint::new(0., 0.),
            CGSize::new(width as f64, height as f64),
        );
        CGContext::set_rgb_fill_color(Some(&context), 1., 1., 1., 1.);
        CGContext::fill_rect(Some(&context), rect);
        CGContext::scale_ctm(Some(&context), f64::from(width) / w, f64::from(height) / h);
        let transform = Self::drawing_transform(&page, w, h);
        CGContext::concat_ctm(Some(&context), transform);
        CGContext::draw_pdf_page(Some(&context), Some(&page));
        drop(context);
        // Core Graphics produces top-down BGRA, the format GPUI expects.
        let bitmap = RgbaImage::from_raw(width, height, pixels).ok_or("Invalid bitmap size.")?;
        Ok(Frame::new(bitmap))
    }
}

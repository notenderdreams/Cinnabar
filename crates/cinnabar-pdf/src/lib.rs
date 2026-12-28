//! Desktop PDF metadata, normalized text selection, and bounded BGRA rendering.
//!
//! Page numbers are one-based. Frames contain opaque BGRA bytes for GPUI, despite
//! using `image::RgbaImage` as their storage container. macOS uses PDFKit/Core
//! Graphics; other desktop platforms require an external PDFium runtime.

use image::{Frame, RgbaImage};
mod export;
pub use export::{PageHighlight, export_annotations, export_highlights};
mod drawing;
pub use drawing::{PageStroke, composite_strokes};
mod filter;
pub use filter::{ReadingFilter, ReadingTheme, apply_reading_filter};

#[cfg(target_os = "macos")]
mod macos;
mod pdfium;

#[cfg(target_os = "macos")]
pub use macos::Document;
#[cfg(not(target_os = "macos"))]
pub use pdfium::Document;
pub use pdfium::render as render_pdfium;

/// A rectangle in the displayed crop box, normalized to 0–1, origin upper left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelectionBounds {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl SelectionBounds {
    fn clipped(self) -> Option<Self> {
        if ![self.x, self.y, self.width, self.height]
            .into_iter()
            .all(f32::is_finite)
            || self.width <= 0.
            || self.height <= 0.
        {
            return None;
        }
        let left = self.x.max(0.);
        let top = self.y.max(0.);
        let right = (self.x + self.width).min(1.);
        let bottom = (self.y + self.height).min(1.);
        (right > left && bottom > top).then_some(Self {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
        })
    }
}

/// Fits a bitmap within an 8192-pixel edge and a 16-million-pixel budget.
pub fn bitmap_dimensions(w: f64, h: f64, requested_width: u32) -> Result<(u32, u32), String> {
    if !w.is_finite() || !h.is_finite() || w <= 0. || h <= 0. {
        return Err("This page has invalid dimensions.".into());
    }
    let aspect = h / w;
    if !aspect.is_finite() || aspect <= 0. {
        return Err("This page has invalid dimensions.".into());
    }
    let width = f64::from(requested_width.max(1))
        .min(8192.)
        .min(8192. / aspect)
        .min((16_000_000. / aspect).sqrt())
        .floor()
        .max(1.) as u32;
    let height = (f64::from(width) * aspect)
        .round()
        .clamp(1., 8192.)
        .min(f64::from(16_000_000 / width)) as u32;
    Ok((width, height))
}

/// Multiplies RGBA (`0xRRGGBBAA`) highlights over an opaque, top-down BGRA bitmap.
pub fn multiply_highlights(
    pixels: Vec<u8>,
    width: u32,
    height: u32,
    highlights: &[(Vec<SelectionBounds>, u32)],
) -> Option<Frame> {
    blend_highlights(pixels, width, height, highlights, false)
}

pub fn screen_highlights(
    pixels: Vec<u8>,
    width: u32,
    height: u32,
    highlights: &[(Vec<SelectionBounds>, u32)],
) -> Option<Frame> {
    blend_highlights(pixels, width, height, highlights, true)
}

fn blend_highlights(
    mut pixels: Vec<u8>,
    width: u32,
    height: u32,
    highlights: &[(Vec<SelectionBounds>, u32)],
    screen: bool,
) -> Option<Frame> {
    let stride = (width as usize).checked_mul(4)?;
    if width == 0 || height == 0 || pixels.len() != stride.checked_mul(height as usize)? {
        return None;
    }
    for (rects, color) in highlights {
        let [r, g, b, a] = color.to_be_bytes();
        for rect in rects.iter().filter_map(|rect| rect.clipped()) {
            let left = (rect.x * width as f32).floor() as u32;
            let top = (rect.y * height as f32).floor() as u32;
            let right = ((rect.x + rect.width) * width as f32)
                .ceil()
                .min(width as f32) as u32;
            let bottom = ((rect.y + rect.height) * height as f32)
                .ceil()
                .min(height as f32) as u32;
            for y in top..bottom {
                for x in left..right {
                    let offset = y as usize * stride + x as usize * 4;
                    for (channel, tint) in [b, g, r].into_iter().enumerate() {
                        let value = u32::from(pixels[offset + channel]);
                        pixels[offset + channel] = if screen {
                            (value
                                + ((255 - value) * u32::from(a) * u32::from(tint) + 32512) / 65025)
                                as u8
                        } else {
                            let factor =
                                255 * (255 - u32::from(a)) + u32::from(a) * u32::from(tint);
                            ((value * factor + 32512) / 65025) as u8
                        };
                    }
                }
            }
        }
    }
    Some(Frame::new(RgbaImage::from_raw(width, height, pixels)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_highlights_tint_dark_paper_without_obscuring_light_ink() {
        let rect = SelectionBounds {
            x: 0.,
            y: 0.,
            width: 1.,
            height: 1.,
        };
        let frame = screen_highlights(
            vec![0, 0, 0, 255, 255, 255, 255, 255],
            2,
            1,
            &[(vec![rect], 0xff000080)],
        )
        .unwrap();
        assert_eq!(frame.buffer().get_pixel(0, 0).0, [0, 0, 128, 255]);
        assert_eq!(frame.buffer().get_pixel(1, 0).0, [255, 255, 255, 255]);
    }

    #[test]
    fn bitmap_limits_cover_extreme_aspects_and_requests() {
        for (w, h) in [(100., 200.), (200., 100.), (1e-100, 1e100), (1e100, 1e-100)] {
            for request in [0, 1, 100, u32::MAX] {
                let (w, h) = bitmap_dimensions(w, h, request).unwrap();
                assert!(w > 0 && h > 0 && w <= 8192 && h <= 8192);
                assert!(u64::from(w) * u64::from(h) <= 16_000_000);
            }
        }
        assert_eq!(bitmap_dimensions(100., 200., 100).unwrap(), (100, 200));
        for value in [0., -1., f64::NAN, f64::INFINITY] {
            assert!(bitmap_dimensions(value, 100., 100).is_err());
            assert!(bitmap_dimensions(100., value, 100).is_err());
        }
    }

    #[test]
    fn bounds_clip_without_accepting_nonfinite_or_empty_geometry() {
        let rect = SelectionBounds {
            x: -0.5,
            y: 0.5,
            width: 1.,
            height: 1.,
        };
        assert_eq!(
            rect.clipped(),
            Some(SelectionBounds {
                x: 0.,
                y: 0.5,
                width: 0.5,
                height: 0.5
            })
        );
        for rect in [
            SelectionBounds {
                x: f32::NAN,
                ..rect
            },
            SelectionBounds { width: -1., ..rect },
            SelectionBounds { x: 2., ..rect },
        ] {
            assert_eq!(rect.clipped(), None);
        }
    }

    #[test]
    fn multiply_uses_top_down_bgra_alpha_and_preserves_ink() {
        let rect = SelectionBounds {
            x: 0.,
            y: 0.,
            width: 1.,
            height: 0.5,
        };
        let pixels = [
            255, 255, 255, 255, 0, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255,
        ]
        .to_vec();
        let frame = multiply_highlights(pixels, 2, 2, &[(vec![rect], 0xff000080)]).unwrap();
        assert_eq!(frame.buffer().get_pixel(0, 0).0, [127, 127, 255, 255]);
        assert_eq!(frame.buffer().get_pixel(1, 0).0, [0, 0, 0, 255]);
        assert_eq!(frame.buffer().get_pixel(0, 1).0, [255; 4]);
        assert!(multiply_highlights(vec![0; 3], 1, 1, &[]).is_none());
        assert!(multiply_highlights(vec![], 0, 0, &[]).is_none());
        assert!(multiply_highlights(vec![], u32::MAX, u32::MAX, &[]).is_none());
    }
}

use image::{Frame, RgbaImage};
use tiny_skia::{
    BlendMode, FillRule, IntSize, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform,
};

#[derive(Clone, Debug, PartialEq)]
pub struct PageStroke {
    pub page: u32,
    pub points: Vec<(f32, f32)>,
    pub color: u32,
    pub stroke_width: f32,
    pub highlighter: bool,
}

impl PageStroke {
    pub(crate) fn valid(&self) -> bool {
        self.page > 0
            && !self.points.is_empty()
            && self.points.len() <= 65_536
            && self.stroke_width.is_finite()
            && self.stroke_width > 0.
            && self.stroke_width <= 200.
            && self.points.iter().all(|&(x, y)| {
                x.is_finite() && y.is_finite() && (0. ..=1.).contains(&x) && (0. ..=1.).contains(&y)
            })
    }
}

pub fn composite_strokes(
    pixels: Vec<u8>,
    width: u32,
    height: u32,
    page_width: f32,
    strokes: &[PageStroke],
    inverted: bool,
) -> Option<Frame> {
    if !page_width.is_finite()
        || page_width <= 0.
        || width > 8192
        || height > 8192
        || u64::from(width) * u64::from(height) > 16_000_000
        || strokes.iter().any(|stroke| !stroke.valid())
    {
        return None;
    }
    let mut pixmap = Pixmap::from_vec(pixels, IntSize::from_wh(width, height)?)?;
    for stroke in strokes
        .iter()
        .filter(|stroke| stroke.highlighter)
        .chain(strokes.iter().filter(|stroke| !stroke.highlighter))
    {
        let [r, g, b, a] = stroke.color.to_be_bytes();
        let mut paint = Paint::default();
        paint.set_color_rgba8(b, g, r, a);
        paint.blend_mode = if stroke.highlighter {
            if inverted {
                BlendMode::Screen
            } else {
                BlendMode::Multiply
            }
        } else {
            BlendMode::SourceOver
        };
        let thickness = stroke.stroke_width * width as f32 / page_width;
        let (x, y) = stroke.points[0];
        if stroke.points.iter().all(|&point| point == (x, y)) {
            let path =
                PathBuilder::from_circle(x * width as f32, y * height as f32, thickness / 2.)?;
            pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        } else {
            let mut path = PathBuilder::new();
            path.move_to(x * width as f32, y * height as f32);
            for &(x, y) in &stroke.points[1..] {
                path.line_to(x * width as f32, y * height as f32);
            }
            pixmap.stroke_path(
                &path.finish()?,
                &paint,
                &Stroke {
                    width: thickness,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Stroke::default()
                },
                Transform::identity(),
                None,
            );
        }
    }
    Some(Frame::new(RgbaImage::from_raw(
        width,
        height,
        pixmap.take(),
    )?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(highlighter: bool) -> PageStroke {
        PageStroke {
            page: 1,
            points: vec![(0.2, 0.5), (0.5, 0.5), (0.8, 0.5)],
            color: if highlighter { 0xffda4280 } else { 0x2364e8ff },
            stroke_width: 8.,
            highlighter,
        }
    }

    #[test]
    fn highlighter_preserves_ink_and_does_not_dark_stack_at_joins() {
        let mut pixels = vec![255; 100 * 100 * 4];
        pixels[(50 * 100 + 50) * 4..(50 * 100 + 50) * 4 + 4].copy_from_slice(&[0, 0, 0, 255]);
        let frame = composite_strokes(pixels, 100, 100, 100., &[stroke(true)], false).unwrap();
        assert_eq!(frame.buffer().get_pixel(50, 50).0, [0, 0, 0, 255]);
        assert_eq!(
            frame.buffer().get_pixel(35, 50),
            frame.buffer().get_pixel(65, 50)
        );
        let pixels = [0, 0, 0, 255].repeat(100 * 100);
        let frame = composite_strokes(pixels, 100, 100, 100., &[stroke(true)], true).unwrap();
        assert!(frame.buffer().get_pixel(50, 50).0[2] > 100);
    }

    #[test]
    fn pen_is_opaque_above_highlighter_and_round_dots_are_supported() {
        let pen = stroke(false);
        let mut highlighter = stroke(true);
        highlighter.points = vec![(0.5, 0.5)];
        let frame = composite_strokes(
            vec![255; 100 * 100 * 4],
            100,
            100,
            100.,
            &[pen, highlighter],
            false,
        )
        .unwrap();
        assert_eq!(frame.buffer().get_pixel(50, 50).0, [232, 100, 35, 255]);
        let dot = PageStroke {
            points: vec![(0.5, 0.5)],
            ..stroke(false)
        };
        let frame =
            composite_strokes(vec![255; 100 * 100 * 4], 100, 100, 100., &[dot], false).unwrap();
        assert_eq!(frame.buffer().get_pixel(50, 50).0, [232, 100, 35, 255]);
        assert_eq!(frame.buffer().get_pixel(44, 44).0, [255; 4]);
    }

    #[test]
    fn invalid_stroke_buffers_and_geometry_are_rejected() {
        assert!(composite_strokes(vec![], 100, 100, 100., &[], false).is_none());
        assert!(composite_strokes(vec![255; 400], 10, 10, f32::NAN, &[], false).is_none());
        for invalid in [
            PageStroke {
                points: vec![],
                ..stroke(false)
            },
            PageStroke {
                points: vec![(f32::NAN, 0.5)],
                ..stroke(false)
            },
            PageStroke {
                stroke_width: -1.,
                ..stroke(false)
            },
            PageStroke {
                points: vec![(1.1, 0.5)],
                ..stroke(false)
            },
        ] {
            assert!(composite_strokes(vec![255; 400], 10, 10, 100., &[invalid], false).is_none());
        }
    }
}

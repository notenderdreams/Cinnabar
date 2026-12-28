use cinnabar_pdf::*;
use std::path::Path;
mod support;
use support::fixture;
#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "requires the external PDFium runtime"
)]
fn opens_and_renders_pdf_upright_in_bgra() {
    let fixture = fixture(0);
    let document = Document::open(&fixture.0).unwrap();
    assert_eq!(document.page_count, 1);
    assert_eq!(document.dimensions(1).unwrap(), (100., 200.));
    let text = document.page_text(1).unwrap();
    assert!(
        text.contains("First line") && text.contains("Second line"),
        "{text:?}"
    );
    assert!(document.page_text(0).is_err());
    assert!(document.page_text(2).is_err());
    let frame = Document::render_file(&fixture.0, 1, 100).unwrap();
    let bitmap = frame.buffer();
    assert_eq!(bitmap.dimensions(), (100, 200));
    assert_eq!(
        bitmap.get_pixel(50, 5).0,
        [0, 0, 255, 255],
        "top should be red in BGRA"
    );
    assert_eq!(
        bitmap.get_pixel(50, 195).0,
        [255, 0, 0, 255],
        "bottom should be blue in BGRA"
    );
    assert_eq!(bitmap.get_pixel(50, 100).0, [255; 4]);
    assert!(Document::render_file(&fixture.0, 2, 100).is_err());
}

#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "requires the external PDFium runtime"
)]
fn honors_page_rotation_and_limits_bitmap_size() {
    let fixture = fixture(90);
    let document = Document::open(&fixture.0).unwrap();
    assert_eq!(document.dimensions(1).unwrap(), (200., 100.));
    assert_eq!(
        Document::render_file(&fixture.0, 1, 200)
            .unwrap()
            .buffer()
            .dimensions(),
        (200, 100)
    );
    let frame = Document::render_file(&fixture.0, 1, 100_000).unwrap();
    let (w, h) = frame.buffer().dimensions();
    assert!(w <= 8192 && h <= 8192 && u64::from(w) * u64::from(h) <= 16_010_000);
}

#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "requires the external PDFium runtime"
)]
fn multiline_highlights_match_rendered_text_on_cropped_and_rotated_pages() {
    for rotation in [0, 90, 180, 270] {
        let fixture = fixture(rotation);
        let document = Document::open(&fixture.0).unwrap();
        // Endpoints surround two lines in the unrotated cropped page.
        let display = |(x, y): (f32, f32)| match rotation {
            90 => (1. - y, x),
            180 => (1. - x, 1. - y),
            270 => (y, 1. - x),
            _ => (x, y),
        };
        let start = display((0.16, 0.28));
        let end = display((0.72, 0.40));
        let frame = Document::render_file(&fixture.0, 1, 300).unwrap();
        let bitmap = frame.buffer();
        for (start, end) in [(start, end), (end, start)] {
            let rects = document.selection_bounds(1, start, end);
            assert_eq!(rects.len(), 2, "rotation {rotation}: {rects:?}");
            for rect in rects {
                let w = bitmap.width() as f32;
                let h = bitmap.height() as f32;
                assert!(
                    bitmap.enumerate_pixels().any(|(x, y, pixel)| {
                        (rect.x..rect.x + rect.width).contains(&(x as f32 / w))
                            && (rect.y..rect.y + rect.height).contains(&(y as f32 / h))
                            && pixel.0[..3].iter().all(|channel| *channel < 80)
                    }),
                    "rotation {rotation}: highlight {rect:?} missed rendered text"
                );
            }
        }
    }
}

#[test]
fn highlight_colors_paper_and_preserves_black_ink() {
    let pixels = [0, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255].to_vec();
    let area = SelectionBounds {
        x: 0.,
        y: 0.,
        width: 2. / 3.,
        height: 1.,
    };
    let frame = multiply_highlights(pixels, 3, 1, &[(vec![area], 0xffc542cc)]).unwrap();
    let bitmap = frame.buffer();
    assert_eq!(bitmap.get_pixel(0, 0).0, [0, 0, 0, 255]);
    let [blue, green, red, _] = bitmap.get_pixel(1, 0).0;
    assert!(red > green && green > blue);
    assert_eq!(bitmap.get_pixel(2, 0).0, [255; 4]);
}

#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "requires the external PDFium runtime"
)]
fn drag_inside_a_word_highlights_the_whole_word() {
    let fixture = fixture(0);
    let document = Document::open(&fixture.0).unwrap();
    let bounds = document.selection_bounds(1, (0.24, 0.28), (0.31, 0.28));
    assert_eq!(bounds.len(), 1, "{bounds:?}");
    assert!(bounds[0].x < 0.20, "{bounds:?}");
    assert!(bounds[0].x + bounds[0].width > 0.34, "{bounds:?}");
}

#[test]
#[ignore = "requires the external PDFium runtime"]
fn pdfium_matches_native_crop_rotation_and_bgra() {
    for rotation in [0, 90, 180, 270] {
        let file = fixture(rotation);
        let native = Document::render_file(&file.0, 1, 200).unwrap();
        let pdfium = render_pdfium(&file.0, 1, 200).unwrap();
        assert_eq!(native.buffer().dimensions(), pdfium.buffer().dimensions());
        let (w, h) = native.buffer().dimensions();
        for (x, y) in [(w / 2, 2), (w / 2, h - 3), (2, h / 2), (w - 3, h / 2)] {
            assert_eq!(
                native.buffer().get_pixel(x, y),
                pdfium.buffer().get_pixel(x, y),
                "rotation {rotation} at {x},{y}"
            );
        }
    }
}

#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "requires the external PDFium runtime"
)]
fn rejects_invalid_files() {
    let fixture = fixture(0);
    std::fs::write(&fixture.0, "not a PDF").unwrap();
    assert!(Document::open(&fixture.0).is_err());
    assert!(Document::open(Path::new("/nonexistent/reader-test.pdf")).is_err());
}

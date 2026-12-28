use cinnabar_pdf::{PageStroke, export_annotations};

mod support;

fn stroke() -> PageStroke {
    PageStroke {
        page: 1,
        points: vec![(0.5, 0.5), (0.7, 0.6)],
        color: 0x2364e8ff,
        stroke_width: 4.,
        highlighter: false,
    }
}

#[test]
fn invalid_drawing_export_preserves_source_and_destination() {
    let source = support::fixture(0);
    let original = std::fs::read(&source.0).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("export.pdf");
    std::fs::write(&destination, b"keep").unwrap();
    for invalid in [
        PageStroke {
            page: 2,
            ..stroke()
        },
        PageStroke {
            stroke_width: f32::NAN,
            ..stroke()
        },
        PageStroke {
            points: vec![(0.1, -0.1)],
            ..stroke()
        },
    ] {
        assert!(export_annotations(&source.0, &destination, &[], &[invalid]).is_err());
    }
    assert_eq!(std::fs::read(&source.0).unwrap(), original);
    assert_eq!(std::fs::read(&destination).unwrap(), b"keep");
}

#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "requires the external PDFium runtime"
)]
fn drawing_export_matches_cropped_rotated_display_coordinates_and_round_dots() {
    for rotation in [0, 90, 180, 270] {
        for dot in [false, true] {
            let source = support::fixture(rotation);
            let directory = tempfile::tempdir().unwrap();
            let destination = directory.path().join("export.pdf");
            let mut drawing = stroke();
            if dot {
                drawing.points.truncate(1);
            }
            export_annotations(&source.0, &destination, &[], &[drawing]).unwrap();
            let frame = cinnabar_pdf::Document::render_file(&destination, 1, 200).unwrap();
            let (width, height) = frame.buffer().dimensions();
            let pixel = frame.buffer().get_pixel(width / 2, height / 2).0;
            for (actual, expected) in pixel.into_iter().zip([232, 100, 35, 255]) {
                assert!(
                    actual.abs_diff(expected) <= 2,
                    "rotation {rotation}, dot {dot}: {pixel:?}"
                );
            }
        }
    }
}

use std::path::{Path, PathBuf};

pub fn multipage_pdf(directory: &Path) -> PathBuf {
    let path = directory.join("three-pages.pdf");
    let stream = "BT /F1 16 Tf 24 240 Td (Native reader fixture) Tj ET\n";
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>".to_owned(),
    ];
    for _ in 0..3 {
        objects.push(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 240 320] \
             /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> \
             /Contents 6 0 R >>"
                .into(),
        );
    }
    objects.push(format!(
        "<< /Length {} >>\nstream\n{stream}endstream",
        stream.len()
    ));
    let mut pdf = "%PDF-1.4\n".to_owned();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index + 1));
    }
    let xref = pdf.len();
    pdf.push_str("xref\n0 7\n0000000000 65535 f \n");
    for offset in offsets {
        pdf.push_str(&format!("{offset:010} 00000 n \n"));
    }
    pdf.push_str(&format!(
        "trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n"
    ));
    std::fs::write(&path, pdf).unwrap();
    path
}

#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "requires the external PDFium runtime"
)]
fn erased_strokes_stay_absent_after_reopening_and_native_pdf_export() {
    use cinnabar_core::annotations::{
        AnnotationDocument, DrawingStroke, NormalizedPoint, StrokeKind,
    };
    use cinnabar_pdf::{Document, PageStroke};

    let directory = tempfile::tempdir().unwrap();
    let source = multipage_pdf(directory.path());
    let original = std::fs::read(&source).unwrap();
    let annotations = AnnotationDocument::open(directory.path(), &source).unwrap();
    for page in [2, 3] {
        annotations
            .add_stroke(
                DrawingStroke {
                    page,
                    points: vec![
                        NormalizedPoint { x: 0.2, y: 0.7 },
                        NormalizedPoint { x: 0.8, y: 0.7 },
                    ],
                    color: 0x2364e8ff,
                    stroke_width: 3.,
                    kind: StrokeKind::Pen,
                },
                3,
            )
            .unwrap();
    }
    let id = annotations
        .rendered_annotations(3)
        .unwrap()
        .into_iter()
        .find(|(_, annotation)| annotation.page() == 2)
        .unwrap()
        .0;
    assert_eq!(annotations.remove_annotations(&[id]).unwrap(), 1);
    drop(annotations);
    let annotations = AnnotationDocument::open(directory.path(), &source).unwrap();
    let (highlights, strokes) = annotations.export_annotations(3).unwrap();
    assert!(highlights.is_empty());
    let strokes: Vec<_> = strokes
        .iter()
        .map(|stroke| PageStroke {
            page: stroke.page,
            points: stroke
                .points
                .iter()
                .map(|point| (point.x, point.y))
                .collect(),
            color: stroke.color,
            stroke_width: stroke.stroke_width,
            highlighter: stroke.kind == StrokeKind::Highlighter,
        })
        .collect();
    let destination = directory.path().join("after-erasing.pdf");
    cinnabar_pdf::export_annotations(&source, &destination, &[], &strokes).unwrap();
    let erased_page = Document::render_file(&destination, 2, 240).unwrap();
    let kept_page = Document::render_file(&destination, 3, 240).unwrap();
    assert_eq!(erased_page.buffer().get_pixel(120, 224).0, [255; 4]);
    for (actual, expected) in kept_page
        .buffer()
        .get_pixel(120, 224)
        .0
        .into_iter()
        .zip([232, 100, 35, 255])
    {
        assert!(actual.abs_diff(expected) <= 2);
    }
    assert_eq!(std::fs::read(&source).unwrap(), original);
}

#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "requires the external PDFium runtime"
)]
fn mixed_native_annotations_survive_reopen_render_and_pdf_export() {
    use cinnabar_core::annotations::{
        AnnotationDocument, DrawingStroke, NormalizedPoint, NormalizedRect, StrokeKind,
        TextHighlight,
    };
    use cinnabar_pdf::{Document, PageHighlight, PageStroke, SelectionBounds};

    let directory = tempfile::tempdir().unwrap();
    let source = multipage_pdf(directory.path());
    let original = std::fs::read(&source).unwrap();
    let annotations = AnnotationDocument::open(directory.path(), &source).unwrap();
    let rect = NormalizedRect {
        x: 0.1,
        y: 0.4,
        width: 0.3,
        height: 0.15,
    };
    annotations
        .add_highlight(
            TextHighlight {
                page: 1,
                rects: vec![rect],
                color: 0xffda42c0,
                text: "Existing line highlight".into(),
            },
            3,
        )
        .unwrap();
    annotations
        .add_area_highlight(3, rect, 0xffda42c0, 3)
        .unwrap();
    for (kind, y, color, stroke_width) in [
        (StrokeKind::Highlighter, 0.45, 0xffda4273, 7.5),
        (StrokeKind::Pen, 0.7, 0x2364e8ff, 3.),
    ] {
        annotations
            .add_stroke(
                DrawingStroke {
                    page: 2,
                    points: vec![NormalizedPoint { x: 0.2, y }, NormalizedPoint { x: 0.8, y }],
                    color,
                    stroke_width,
                    kind,
                },
                3,
            )
            .unwrap();
    }
    drop(annotations);
    let annotations = AnnotationDocument::open(directory.path(), &source).unwrap();
    assert_eq!(annotations.count().unwrap(), 4);
    let (highlights, strokes) = annotations.export_annotations(3).unwrap();
    assert_eq!(highlights.len(), 2);
    assert_eq!(strokes.len(), 2);
    assert_eq!(strokes[0].stroke_width, 7.5);
    assert_eq!(strokes[1].stroke_width, 3.);
    let highlights: Vec<_> = highlights
        .into_iter()
        .map(|highlight| PageHighlight {
            page: highlight.page,
            rects: highlight
                .rects
                .into_iter()
                .map(|rect| SelectionBounds {
                    x: rect.x,
                    y: rect.y,
                    width: rect.width,
                    height: rect.height,
                })
                .collect(),
            color: highlight.color,
        })
        .collect();
    let strokes: Vec<_> = strokes
        .into_iter()
        .map(|stroke| PageStroke {
            page: stroke.page,
            points: stroke
                .points
                .into_iter()
                .map(|point| (point.x, point.y))
                .collect(),
            color: stroke.color,
            stroke_width: stroke.stroke_width,
            highlighter: matches!(stroke.kind, StrokeKind::Highlighter),
        })
        .collect();
    let base = Document::render_file(&source, 2, 240).unwrap();
    let composited = cinnabar_pdf::composite_strokes(
        base.buffer().as_raw().clone(),
        240,
        320,
        240.,
        &strokes,
        false,
    )
    .unwrap();
    assert_ne!(
        composited.buffer().get_pixel(120, 144),
        base.buffer().get_pixel(120, 144)
    );
    assert_eq!(
        composited.buffer().get_pixel(120, 224).0,
        [232, 100, 35, 255]
    );
    let destination = directory.path().join("mixed-annotations.pdf");
    cinnabar_pdf::export_annotations(&source, &destination, &highlights, &strokes).unwrap();
    assert_eq!(std::fs::read(&source).unwrap(), original);
    let exported = Document::open(&destination).unwrap();
    assert_eq!(exported.page_count, 3);
    for page in 1..=3 {
        assert!(
            exported
                .page_text(page)
                .unwrap()
                .contains("Native reader fixture")
        );
    }
    let rendered = Document::render_file(&destination, 2, 240).unwrap();
    assert_ne!(
        rendered.buffer().get_pixel(120, 144),
        base.buffer().get_pixel(120, 144)
    );
    for (actual, expected) in rendered
        .buffer()
        .get_pixel(120, 224)
        .0
        .into_iter()
        .zip([232, 100, 35, 255])
    {
        assert!(actual.abs_diff(expected) <= 2);
    }
    annotations
        .import_json(
            r##"[{"id":"future","type":"sticky-note","pageNumber":1,"text":"Keep"}]"##,
            3,
        )
        .unwrap();
    assert!(annotations.export_annotations(3).is_err());
}

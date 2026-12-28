use cinnabar_pdf::{PageHighlight, SelectionBounds, export_highlights};
use lopdf::{Document, Object, dictionary};

mod support;

fn highlight(page: u32) -> PageHighlight {
    PageHighlight {
        page,
        rects: vec![SelectionBounds {
            x: 0.2,
            y: 0.5,
            width: 0.3,
            height: 0.1,
        }],
        color: 0xff000080,
    }
}

#[test]
fn incremental_export_preserves_source_bytes_pages_and_existing_annotations() {
    let source = support::fixture(0);
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("export.pdf");
    let mut original = Document::load(&source.0).unwrap();
    let page_id = original.get_pages()[&1];
    let annotation = original.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Text", "Rect" => vec![0.into(),0.into(),10.into(),10.into()], "Contents" => Object::string_literal("preserved") });
    original
        .get_dictionary_mut(page_id)
        .unwrap()
        .set("Annots", vec![annotation.into()]);
    let second_page = original.add_object(original.get_dictionary(page_id).unwrap().clone());
    let parent = original
        .get_dictionary(page_id)
        .unwrap()
        .get(b"Parent")
        .unwrap()
        .as_reference()
        .unwrap();
    original
        .get_dictionary_mut(parent)
        .unwrap()
        .set("Kids", vec![page_id.into(), second_page.into()]);
    original.get_dictionary_mut(parent).unwrap().set("Count", 2);
    original.save(&source.0).unwrap();
    let bytes = std::fs::read(&source.0).unwrap();
    export_highlights(&source.0, &destination, &[highlight(1), highlight(2)]).unwrap();
    let exported = std::fs::read(&destination).unwrap();
    assert!(exported.starts_with(&bytes));
    assert_eq!(std::fs::read(&source.0).unwrap(), bytes);
    let loaded = Document::load(&destination).unwrap();
    assert_eq!(loaded.get_pages().len(), 2);
    assert_eq!(loaded.get_page_annotations(page_id).unwrap().len(), 1);
    assert_eq!(
        loaded.get_page_annotations(page_id).unwrap()[0]
            .get(b"Contents")
            .unwrap()
            .as_str()
            .unwrap(),
        b"preserved"
    );
    for page in loaded.get_pages().values() {
        let content = String::from_utf8(loaded.get_page_content(*page)).unwrap();
        assert!(content.contains("First line"));
        assert!(content.contains("CinnabarHighlight"));
    }
}

#[test]
fn export_rejects_invalid_input_without_touching_source_or_destination() {
    let source = support::fixture(0);
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("export.pdf");
    std::fs::write(&destination, b"keep destination").unwrap();
    let bytes = std::fs::read(&source.0).unwrap();
    assert!(export_highlights(&source.0, &destination, &[highlight(99)]).is_err());
    let mut invalid = highlight(1);
    invalid.rects[0].x = f32::NAN;
    assert!(export_highlights(&source.0, &destination, &[invalid]).is_err());
    assert!(export_highlights(&source.0, &source.0, &[highlight(1)]).is_err());
    assert_eq!(std::fs::read(&source.0).unwrap(), bytes);
    assert_eq!(std::fs::read(&destination).unwrap(), b"keep destination");
}

#[test]
fn signed_documents_are_not_rewritten() {
    let source = support::fixture(0);
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("export.pdf");
    let mut original = Document::load(&source.0).unwrap();
    original.add_object(
        dictionary! { "Type" => "Sig", "ByteRange" => vec![0.into(),1.into(),2.into(),3.into()] },
    );
    original.save(&source.0).unwrap();
    std::fs::write(&destination, b"keep destination").unwrap();
    assert!(
        export_highlights(&source.0, &destination, &[highlight(1)])
            .unwrap_err()
            .contains("signed")
    );
    assert_eq!(std::fs::read(&destination).unwrap(), b"keep destination");
}

#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "requires the external PDFium runtime"
)]
fn crop_and_rotation_exports_match_normalized_display_bounds() {
    for rotation in [0, 90, 180, 270] {
        let source = support::fixture(rotation);
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("export.pdf");
        let baseline = cinnabar_pdf::Document::render_file(&source.0, 1, 200)
            .unwrap()
            .into_buffer();
        export_highlights(&source.0, &destination, &[highlight(1)]).unwrap();
        let rendered = cinnabar_pdf::Document::render_file(&destination, 1, 200)
            .unwrap()
            .into_buffer();
        assert_eq!(baseline.dimensions(), rendered.dimensions());
        let (width, height) = baseline.dimensions();
        let mut colored = 0;
        for y in 0..height {
            for x in 0..width {
                let u = (x as f32 + 0.5) / width as f32;
                let v = (y as f32 + 0.5) / height as f32;
                let original = baseline.get_pixel(x, y).0;
                let pixel = rendered.get_pixel(x, y).0;
                if (0.22..0.48).contains(&u)
                    && (0.52..0.58).contains(&v)
                    && original[..3].iter().all(|value| *value >= 250)
                {
                    assert!(
                        pixel[0] < 150 && pixel[1] < 150 && pixel[2] >= 250,
                        "rotation {rotation}, pixel {pixel:?}"
                    );
                    colored += 1;
                } else if !(0.19..0.51).contains(&u) || !(0.49..0.61).contains(&v) {
                    assert!(
                        pixel
                            .iter()
                            .zip(original)
                            .all(|(value, original)| value.abs_diff(original) <= 1),
                        "outside overlay at rotation {rotation}: {pixel:?} versus {original:?}"
                    );
                }
            }
        }
        assert!(colored > 50, "no colored pixels at rotation {rotation}");
    }
}

#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "requires the external PDFium runtime"
)]
fn inherited_resources_and_boxes_remain_renderable_after_repeated_exports() {
    let source = support::fixture(90);
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("export.pdf");
    let again = directory.path().join("again.pdf");
    let mut original = Document::load(&source.0).unwrap();
    let page = original.get_pages()[&1];
    let parent = original
        .get_dictionary(page)
        .unwrap()
        .get(b"Parent")
        .unwrap()
        .as_reference()
        .unwrap();
    for key in [b"Resources".as_slice(), b"MediaBox", b"CropBox", b"Rotate"] {
        let value = original
            .get_dictionary_mut(page)
            .unwrap()
            .remove(key)
            .unwrap();
        original.get_dictionary_mut(parent).unwrap().set(key, value);
    }
    original.save(&source.0).unwrap();
    export_highlights(&source.0, &destination, &[highlight(1)]).unwrap();
    export_highlights(&destination, &again, &[highlight(1)]).unwrap();
    let document = cinnabar_pdf::Document::open(&again).unwrap();
    assert!(document.page_text(1).unwrap().contains("First line"));
    let frame = cinnabar_pdf::Document::render_file(&again, 1, 200).unwrap();
    assert_eq!(frame.buffer().dimensions(), (200, 100));
}

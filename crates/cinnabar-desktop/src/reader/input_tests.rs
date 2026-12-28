use super::{PanDrag, Reader};
use gpui::{
    KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton, TestAppContext, point, px,
};

#[gpui::test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "requires the external PDFium runtime"
)]
fn toolbar_clicks_select_tools_instead_of_starting_pan(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let path = crate::test_support::multipage_pdf(directory.path());
    let document = cinnabar_pdf::Document::open(&path).unwrap();
    cx.update(|cx| {
        gpui_component::init(cx);
        cx.set_global(crate::preferences::Preferences::load(
            directory.path().to_path_buf(),
        ));
        super::controls::change_theme(gpui_component::ThemeMode::Dark, None, cx);
    });
    let (reader, cx) = cx.add_window_view(|window, cx| Reader::new(path, document, window, cx));
    for (label, expected) in [
        ("Pen", 4),
        ("Eraser", 9),
        ("Line Highlight", 1),
        ("Freehand", 2),
        ("Area Box", 3),
        ("Pointer", 0),
    ] {
        let bounds = cx.debug_bounds(label).expect(label);
        cx.simulate_mouse_down(bounds.center(), MouseButton::Left, Modifiers::default());
        cx.update(|_, cx| {
            assert!(
                reader.read(cx).pan_drag.is_none(),
                "{label} started panning"
            )
        });
        cx.simulate_mouse_up(bounds.center(), MouseButton::Left, Modifiers::default());
        cx.update(|_, cx| {
            assert_eq!(
                reader.read(cx).dock_selection.index,
                expected,
                "{label} did not select"
            )
        });
    }
    let pen = cx.debug_bounds("Pen").unwrap().center();
    cx.update(|_, cx| {
        reader.update(cx, |reader, _| {
            reader.pan_drag = Some(PanDrag {
                button: MouseButton::Left,
                position: pen,
            });
            reader.pan_space_held = true;
        });
    });
    cx.simulate_click(pen, Modifiers::default());
    cx.update(|_, cx| {
        let reader = reader.read(cx);
        assert_eq!(reader.dock_selection.index, 4);
        assert!(reader.pan_drag.is_none());
        assert!(!reader.pan_space_held);
    });
    cx.simulate_mouse_down(pen, MouseButton::Middle, Modifiers::default());
    cx.update(|_, cx| assert!(reader.read(cx).pan_drag.is_none()));
    cx.simulate_mouse_up(pen, MouseButton::Middle, Modifiers::default());

    let viewport = cx.debug_bounds("reader-viewport").unwrap();
    let background = viewport.origin + point(px(5.), px(5.));
    for button in [MouseButton::Left, MouseButton::Middle] {
        cx.simulate_mouse_down(background, button, Modifiers::default());
        cx.update(|_, cx| assert_eq!(reader.read(cx).pan_drag.as_ref().unwrap().button, button));
        let moved = background - point(px(0.), px(25.));
        cx.simulate_mouse_move(moved, button, Modifiers::default());
        cx.update(|_, cx| {
            assert_eq!(reader.read(cx).pan_drag.as_ref().unwrap().position, moved);
            assert!(reader.read(cx).page_list.scroll_px_offset_for_scrollbar().y < px(0.));
        });
        cx.simulate_mouse_up(moved, button, Modifiers::default());
        cx.update(|_, cx| assert!(reader.read(cx).pan_drag.is_none()));
    }

    let page = cx.debug_bounds("pdf-page-1").unwrap().center();
    cx.simulate_event(KeyDownEvent {
        keystroke: Keystroke::parse("space").unwrap(),
        is_held: false,
    });
    cx.update(|_, cx| assert!(reader.read(cx).pan_space_held));
    cx.simulate_mouse_down(page, MouseButton::Left, Modifiers::default());
    cx.update(|_, cx| {
        let reader = reader.read(cx);
        assert!(reader.pan_drag.is_some());
        assert!(reader.live_stroke.is_none());
    });
    cx.simulate_mouse_up(page, MouseButton::Left, Modifiers::default());
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("space").unwrap(),
    });
    cx.update(|_, cx| {
        let reader = reader.read(cx);
        assert!(!reader.pan_space_held);
        assert!(reader.pan_drag.is_none());
    });
}

#[gpui::test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "requires the external PDFium runtime"
)]
fn snip_copies_the_annotated_region_and_cancelled_drags_preserve_the_clipboard(
    cx: &mut TestAppContext,
) {
    use cinnabar_core::annotations::{
        AnnotationDocument, DrawingStroke, NormalizedPoint, StrokeKind,
    };
    use cinnabar_pdf::{PageStroke, SelectionBounds};
    use gpui::{ClipboardEntry, ClipboardItem, RenderImage};
    use std::sync::Arc;

    let directory = tempfile::tempdir().unwrap();
    let path = crate::test_support::multipage_pdf(directory.path());
    let source = std::fs::read(&path).unwrap();
    let annotations = AnnotationDocument::open(directory.path(), &path).unwrap();
    let document = cinnabar_pdf::Document::open(&path).unwrap();
    cx.update(|cx| {
        gpui_component::init(cx);
        cx.set_global(crate::preferences::Preferences::load(
            directory.path().to_path_buf(),
        ));
        super::controls::change_theme(gpui_component::ThemeMode::Dark, None, cx);
        cx.write_to_clipboard(ClipboardItem::new_string("unchanged".into()));
    });
    let (reader, cx) =
        cx.add_window_view(|window, cx| Reader::new(path.clone(), document, window, cx));
    cx.simulate_resize(gpui::size(px(1024.), px(1400.)));
    cx.run_until_parked();
    cx.update(|_, cx| {
        reader.update(cx, |reader, cx| {
            reader.attach_annotations(annotations.clone(), cx);
            reader.renders.get_mut(&1).unwrap().image =
                Some(Arc::new(RenderImage::new(vec![image::Frame::new(
                    image::RgbaImage::from_pixel(100, 100, image::Rgba([255; 4])),
                )])));
            reader.highlights.insert(
                1,
                vec![(
                    vec![SelectionBounds {
                        x: 0.,
                        y: 0.,
                        width: 1.,
                        height: 1.,
                    }],
                    0xffff00ff,
                )],
            );
            reader.strokes.insert(
                1,
                vec![PageStroke {
                    page: 1,
                    points: vec![(0.5, 0.1), (0.5, 0.9)],
                    color: 0x0000ffff,
                    stroke_width: 40.,
                    highlighter: false,
                }],
            );
            reader.pending_strokes.push_back(DrawingStroke {
                page: 1,
                points: vec![
                    NormalizedPoint { x: 0.7, y: 0.1 },
                    NormalizedPoint { x: 0.7, y: 0.9 },
                ],
                color: 0xff0000ff,
                stroke_width: 40.,
                kind: StrokeKind::Pen,
            });
            cx.notify();
        });
    });
    let snip = cx.debug_bounds("Snip").unwrap().center();
    cx.simulate_click(snip, Modifiers::default());
    cx.update(|_, cx| {
        assert_eq!(reader.read(cx).dock_selection.index, 5);
        assert!(reader.read(cx).pan_drag.is_none());
    });
    let page = cx.debug_bounds("pdf-page-1").unwrap();
    let from = page.origin + point(page.size.width * 0.8, page.size.height * 0.8);
    let to = page.origin + point(page.size.width * 0.2, page.size.height * 0.2);
    let tiny = to + point(px(3.), px(3.));
    cx.simulate_mouse_down(to, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(tiny, MouseButton::Left, Modifiers::default());
    cx.update(|_, cx| {
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().as_deref(),
            Some("unchanged")
        );
        assert_eq!(reader.read(cx).dock_selection.index, 5);
        assert!(reader.read(cx).drag_start.is_none());
    });
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.update(|_, cx| assert!(!reader.read(cx).live_selection.is_empty()));
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.update(|_, cx| {
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().as_deref(),
            Some("unchanged")
        );
        assert!(reader.read(cx).drag_start.is_none());
        assert!(reader.read(cx).copy_task.is_none());
    });
    cx.simulate_keystrokes("c");
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.update(|_, cx| {
        let item = cx.read_from_clipboard().unwrap();
        let ClipboardEntry::Image(image) = &item.entries()[0] else {
            panic!("snip did not copy an image");
        };
        let crop = image::load_from_memory(&image.bytes).unwrap().into_rgba8();
        let region = super::annotations::area_bounds(
            Reader::page_point(page, from),
            Reader::page_point(page, to),
            page.size,
        )
        .unwrap();
        let left = (region.x * 100.).floor() as u32;
        let top = (region.y * 100.).floor() as u32;
        assert_eq!(
            crop.width(),
            ((region.x + region.width) * 100.).ceil() as u32 - left
        );
        assert_eq!(
            crop.height(),
            ((region.y + region.height) * 100.).ceil() as u32 - top
        );
        assert_eq!(crop.get_pixel(0, 0).0, [255, 255, 0, 255]);
        assert_eq!(crop.get_pixel(50 - left, 50 - top).0, [0, 0, 255, 255]);
        assert_eq!(crop.get_pixel(70 - left, 50 - top).0, [255, 0, 0, 255]);
        let reader = reader.read(cx);
        assert_eq!(reader.dock_selection.index, 0);
        assert!(reader.drag_start.is_none());
        assert!(reader.pan_drag.is_none());
        assert!(reader.ai_job.is_none());
        assert!(reader.ai_messages.is_empty());
        assert!(reader.annotation_task.is_none());
        assert_eq!(reader.pending_strokes.len(), 1);
        assert!(reader.error.is_none(), "{:?}", reader.error);
    });
    cx.update(|window, cx| {
        reader.update(cx, |reader, cx| {
            reader.reading_filter.theme = cinnabar_pdf::ReadingTheme::Oled;
            reader.render_generation = reader.render_generation.wrapping_add(1);
            reader.release_images(window);
            reader.highlights.insert(
                2,
                vec![(
                    vec![SelectionBounds {
                        x: 0.,
                        y: 0.,
                        width: 0.5,
                        height: 1.,
                    }],
                    0x00ff00ff,
                )],
            );
            reader.go(2, window, cx);
        });
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("c");
    let page = cx.debug_bounds("pdf-page-2").unwrap();
    let from = page.origin + point(page.size.width * 0.2, page.size.height * 0.4);
    let to = page.origin + point(page.size.width * 0.8, page.size.height * 0.8);
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.update(|_, cx| {
        let item = cx.read_from_clipboard().unwrap();
        let ClipboardEntry::Image(image) = &item.entries()[0] else {
            panic!("second page did not copy an image");
        };
        let crop = image::load_from_memory(&image.bytes).unwrap().into_rgba8();
        assert_eq!(crop.get_pixel(0, 0).0, [0, 255, 0, 255]);
        assert_eq!(crop.get_pixel(crop.width() - 1, 0).0, [0, 0, 0, 255]);
        assert_eq!(reader.read(cx).dock_selection.index, 0);
        assert!(reader.read(cx).copy_task.is_none());
        assert!(reader.read(cx).error.is_none());
    });
    assert_eq!(annotations.count().unwrap(), 0);
    assert_eq!(std::fs::read(path).unwrap(), source);
}

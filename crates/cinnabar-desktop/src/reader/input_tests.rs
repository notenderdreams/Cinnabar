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

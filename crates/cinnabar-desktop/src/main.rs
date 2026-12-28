mod ai;
mod library;
#[cfg(target_os = "macos")]
mod mac_input;
mod preferences;
mod reader;
#[cfg(test)]
mod test_support;
mod ui;
mod workspace;

use gpui::*;
use gpui_component::Root;
use reader::Reader;
use std::path::PathBuf;

actions!(
    reader,
    [
        Quit,
        OpenDocument,
        ShowLibrary,
        ImportAnnotations,
        ExportAnnotations,
        ExportPdf,
        NextPage,
        PreviousPage,
        FirstPage,
        LastPage,
        ZoomIn,
        ZoomOut,
        FitWidth,
        ToggleSidebar,
        ToggleAssistant,
        ToggleTheme
    ]
);

fn main() {
    let mut args = std::env::args_os().skip(1);
    let path = args.next();
    if path.as_deref() == Some(std::ffi::OsStr::new("--help"))
        || path.as_deref() == Some(std::ffi::OsStr::new("-h"))
    {
        println!(
            "Usage: cinnabar-desktop [path-to.pdf]\n\nNative Cinnabar reader. PDFKit on macOS; PDFium on Windows/Linux."
        );
        return;
    }
    if args.next().is_some() {
        eprintln!("Expected at most one PDF path. Quote paths containing spaces.");
        std::process::exit(2);
    }
    Application::new()
        .with_assets(ui::Assets)
        .run(move |cx: &mut App| {
            #[cfg(target_os = "macos")]
            mac_input::register_middle_drag();
            gpui_component::init(cx);
            cx.set_global(preferences::Preferences::default());
            reader::controls::change_theme(gpui_component::ThemeMode::Dark, None, cx);
            let modifier = if cfg!(target_os = "macos") {
                "cmd"
            } else {
                "ctrl"
            };
            cx.bind_keys([
                KeyBinding::new(&format!("{modifier}-q"), Quit, None),
                KeyBinding::new(&format!("{modifier}-o"), OpenDocument, None),
                KeyBinding::new(&format!("{modifier}-s"), ExportPdf, Some("Reader")),
                KeyBinding::new("pagedown", NextPage, Some("Reader")),
                KeyBinding::new("pageup", PreviousPage, Some("Reader")),
                KeyBinding::new(&format!("{modifier}-home"), FirstPage, Some("Reader")),
                KeyBinding::new(&format!("{modifier}-end"), LastPage, Some("Reader")),
                KeyBinding::new(&format!("{modifier}-="), ZoomIn, Some("Reader")),
                KeyBinding::new(&format!("{modifier}-+"), ZoomIn, Some("Reader")),
                KeyBinding::new(&format!("{modifier}--"), ZoomOut, Some("Reader")),
                KeyBinding::new(&format!("{modifier}-0"), FitWidth, Some("Reader")),
                KeyBinding::new(&format!("{modifier}-j"), ToggleAssistant, Some("Reader")),
                KeyBinding::new(&format!("{modifier}-b"), ToggleSidebar, Some("Reader")),
                KeyBinding::new(&format!("{modifier}-i"), ToggleTheme, Some("Reader")),
            ]);
            cx.on_action(|_: &Quit, cx| cx.quit());
            cx.set_menus(vec![
                Menu {
                    name: "Cinnabar".into(),
                    items: vec![MenuItem::action("Quit Cinnabar", Quit)],
                },
                Menu {
                    name: "File".into(),
                    items: vec![
                        MenuItem::action("Open PDF…", OpenDocument),
                        MenuItem::separator(),
                        MenuItem::action("Import Annotations…", ImportAnnotations),
                        MenuItem::action("Export Annotations…", ExportAnnotations),
                        MenuItem::action("Save Annotated PDF…", ExportPdf),
                    ],
                },
            ]);
            cx.on_window_closed(|cx| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            let bounds = Bounds::centered(None, size(px(1240.), px(820.)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(760.), px(480.))),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Cinnabar".into()),
                        appears_transparent: true,
                        traffic_light_position: Some(point(px(12.), px(12.))),
                    }),
                    ..Default::default()
                },
                move |window, cx| {
                    let view =
                        cx.new(|cx| workspace::Workspace::new(path.map(PathBuf::from), window, cx));
                    cx.new(|cx| Root::new(view, window, cx))
                },
            )
            .expect("Could not open Cinnabar");
            cx.activate(true);
        });
}

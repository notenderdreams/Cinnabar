use super::*;
use cinnabar_pdf::Document;
use gpui::prelude::*;

pub struct Workspace {
    reader: Option<Entity<Reader>>,
    error: Option<String>,
    focus: FocusHandle,
    dialog: Option<Task<()>>,
}

impl Workspace {
    pub fn new(path: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window);
        let mut workspace = Self {
            reader: None,
            error: None,
            focus,
            dialog: None,
        };
        if let Some(path) = path {
            workspace.open(path, window, cx);
        }
        workspace
    }

    fn open(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        match Document::open(&path) {
            Ok(document) => {
                let next = cx.new(|cx| Reader::new(path, document, window, cx));
                if let Some(previous) = self.reader.replace(next) {
                    previous.update(cx, |reader, _| reader.release_images(window));
                }
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
        cx.notify();
    }

    fn choose_document(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            return;
        }
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open PDF".into()),
        });
        self.dialog = Some(cx.spawn_in(window, async move |this, cx| {
            let result = paths.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.dialog = None;
                match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            this.open(path, window, cx);
                        }
                    }
                    Ok(Ok(None)) => {}
                    Ok(Err(error)) => this.error = Some(error.to_string()),
                    Err(error) => this.error = Some(error.to_string()),
                }
                cx.notify();
            });
        }));
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = reader::controls::palette(cx);
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_action(
                cx.listener(|this, _: &OpenDocument, window, cx| this.choose_document(window, cx)),
            )
            .bg(rgb(ui.canvas))
            .text_color(rgb(ui.bright))
            .font_family(crate::ui::font_family())
            .when_some(self.reader.clone(), |view, reader| view.child(reader))
            .when(self.reader.is_none(), |view| {
                view.child(
                    div()
                        .size_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap_4()
                        .child("Cinnabar")
                        .child(ui.primary("Open PDF", "File").on_click(
                            cx.listener(|this, _, window, cx| this.choose_document(window, cx)),
                        )),
                )
            })
            .when_some(self.error.clone(), |view, error| {
                view.child(
                    div()
                        .absolute()
                        .bottom_4()
                        .left_4()
                        .right_4()
                        .p_3()
                        .bg(rgb(ui.surface))
                        .child(error),
                )
            })
    }
}

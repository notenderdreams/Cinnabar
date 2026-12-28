use super::*;
use cinnabar_core::library::{LibraryDocument, LibraryState};
use cinnabar_pdf::Document;
use gpui::prelude::*;
use std::sync::Arc;

pub struct Workspace {
    reader: Option<Entity<Reader>>,
    error: Option<String>,
    focus: FocusHandle,
    dialog: Option<Task<()>>,
    library_task: Option<Task<()>>,
    library: Option<LibraryState>,
    documents: Arc<Vec<LibraryDocument>>,
    show_library: bool,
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
            library_task: None,
            library: None,
            documents: Arc::new(Vec::new()),
            show_library: true,
        };
        let work = cx.background_executor().spawn(async {
            let library = crate::library::open()?;
            let snapshot = library.snapshot().map_err(|error| error.to_string())?;
            Ok::<_, String>((library, snapshot.documents))
        });
        workspace.library_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.library_task = None;
                match result {
                    Ok((library, documents)) => {
                        this.library = Some(library);
                        this.documents = Arc::new(documents);
                    }
                    Err(error) => this.error = Some(format!("Library unavailable: {error}")),
                }
                if let Some(path) = path {
                    this.open(path, window, cx);
                }
                cx.notify();
            });
        }));
        workspace
    }

    fn open(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() || self.library_task.is_some() {
            return;
        }
        if let Some(reader) = &self.reader {
            if reader.read(cx).path() == path {
                self.show_library = false;
                reader.read(cx).focus(window);
                cx.notify();
                return;
            }
            if reader.read(cx).has_unsaved_highlights() {
                let answer = window.prompt(
                    PromptLevel::Warning,
                    "Discard temporary highlights?",
                    Some("Native highlight saving is not available yet. Opening another PDF will discard this document's highlights."),
                    &["Cancel", "Discard Highlights"],
                    cx,
                );
                self.dialog = Some(cx.spawn_in(window, async move |this, cx| {
                    let answer = answer.await;
                    let _ = this.update_in(cx, |this, window, cx| {
                        this.dialog = None;
                        if answer == Ok(1) {
                            this.load(path, window, cx);
                        }
                    });
                }));
                return;
            }
        }
        self.load(path, window, cx);
    }

    fn load(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(library) = self.library.clone() else {
            self.install_reader(path, None, window, cx);
            return;
        };
        let import_path = path.clone();
        let work = cx.background_executor().spawn(async move {
            let document = library
                .import_file(&import_path)
                .map_err(|error| error.to_string())?;
            let snapshot = library.snapshot().map_err(|error| error.to_string())?;
            Ok::<_, String>((library, document, snapshot.documents))
        });
        self.library_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.library_task = None;
                match result {
                    Ok((library, document, documents)) => {
                        this.documents = Arc::new(documents);
                        this.install_reader(path, Some((library, document)), window, cx);
                    }
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn install_reader(
        &mut self,
        path: PathBuf,
        saved: Option<(LibraryState, LibraryDocument)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match Document::open(&path) {
            Ok(document) => {
                let next = cx.new(|cx| Reader::new(path, document, window, cx));
                if let Some((library, document)) = saved {
                    next.update(cx, |reader, cx| {
                        reader.resume(library, &document, window, cx)
                    });
                }
                if let Some(previous) = self.reader.replace(next) {
                    previous.update(cx, |reader, _| reader.release_images(window));
                }
                self.error = None;
                self.show_library = false;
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
        let workspace = cx.entity();
        let documents = self.documents.clone();
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_action(
                cx.listener(|this, _: &OpenDocument, window, cx| this.choose_document(window, cx)),
            )
            .on_action(cx.listener(|this, _: &ShowLibrary, window, cx| {
                this.show_library = true;
                this.focus.focus(window);
                cx.notify();
            }))
            .bg(rgb(ui.canvas))
            .text_color(rgb(ui.bright))
            .font_family(crate::ui::font_family())
            .when(!self.show_library, |view| {
                view.when_some(self.reader.clone(), |view, reader| view.child(reader))
            })
            .when(self.show_library, |view| {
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
                        ))
                        .when(self.library_task.is_some(), |view| {
                            view.child("Loading library…")
                        })
                        .child(
                            uniform_list(
                                "library-documents",
                                documents.len(),
                                move |range, _, _| {
                                    range
                                        .map(|index| {
                                            let document = &documents[index];
                                            let path = PathBuf::from(&document.file_path);
                                            let workspace = workspace.clone();
                                            div()
                                                .id(("library-document", index))
                                                .h(px(48.))
                                                .px_4()
                                                .flex()
                                                .items_center()
                                                .cursor_pointer()
                                                .hover(|row| row.bg(rgb(ui.row_hover)))
                                                .child(document.file_name.clone())
                                                .on_click(move |_, window, cx| {
                                                    workspace.update(cx, |this, cx| {
                                                        this.open(path.clone(), window, cx)
                                                    });
                                                })
                                        })
                                        .collect()
                                },
                            )
                            .w(px(600.))
                            .max_w_full()
                            .h(px(360.)),
                        ),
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

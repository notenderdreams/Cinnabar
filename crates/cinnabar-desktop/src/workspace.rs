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
            let preferences = crate::preferences::Preferences::load(crate::library::directory()?);
            let library = crate::library::open().and_then(|library| {
                let snapshot = library.snapshot().map_err(|error| error.to_string())?;
                Ok((library, snapshot.documents))
            });
            Ok::<_, String>((preferences, library))
        });
        workspace.library_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.library_task = None;
                match result {
                    Ok((preferences, library)) => {
                        let mode = match preferences.current.theme {
                            cinnabar_core::settings::Theme::Dark => gpui_component::ThemeMode::Dark,
                            cinnabar_core::settings::Theme::Light => {
                                gpui_component::ThemeMode::Light
                            }
                        };
                        crate::reader::controls::change_theme(mode, Some(window), cx);
                        this.error = preferences.error.clone();
                        cx.set_global(preferences);
                        match library {
                            Ok((library, documents)) => {
                                this.library = Some(library);
                                this.documents = Arc::new(documents);
                            }
                            Err(error) => {
                                this.error = Some(format!("Library unavailable: {error}"))
                            }
                        }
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
            if reader.read(cx).has_pending_writes() {
                self.error = Some("Wait for the current annotation or export operation to finish before opening another PDF.".into());
                cx.notify();
                return;
            }
        }
        self.load(path, window, cx);
    }

    fn load(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let library = self.library.clone();
        let import_path = path.clone();
        let work = cx.background_executor().spawn(async move {
            let saved = if let Some(library) = library {
                let document = library
                    .import_file(&import_path)
                    .map_err(|error| error.to_string())?;
                let snapshot = library.snapshot().map_err(|error| error.to_string())?;
                Some((library, document, snapshot.documents))
            } else {
                None
            };
            let annotations = cinnabar_core::annotations::AnnotationDocument::open(
                &crate::library::directory()?,
                &import_path,
            )
            .map_err(|error| error.to_string())?;
            Ok::<_, String>((saved, annotations))
        });
        self.library_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.library_task = None;
                match result {
                    Ok((saved, annotations)) => {
                        let saved = saved.map(|(library, document, documents)| {
                            this.documents = Arc::new(documents);
                            (library, document)
                        });
                        this.install_reader(path, saved, annotations, window, cx);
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
        annotations: cinnabar_core::annotations::AnnotationDocument,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match Document::open(&path) {
            Ok(document) => {
                let next = cx.new(|cx| Reader::new(path, document, window, cx));
                next.update(cx, |reader, cx| reader.attach_annotations(annotations, cx));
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

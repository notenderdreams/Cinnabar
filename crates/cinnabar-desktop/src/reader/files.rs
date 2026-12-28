use super::*;
#[derive(Clone, Copy)]
enum ExportKind {
    Json,
    Pdf,
}
use std::{
    io::{Read, Write},
    path::Path,
};

fn write_export(destination: &Path, source: &Path, bytes: &[u8]) -> Result<(), String> {
    if destination.canonicalize().ok()
        == Some(source.canonicalize().map_err(|error| error.to_string())?)
    {
        return Err("Choose a different destination; the source PDF is never overwritten.".into());
    }
    let directory = destination
        .parent()
        .ok_or("The export path has no parent directory.")?;
    let mut file = tempfile::NamedTempFile::new_in(directory).map_err(|error| error.to_string())?;
    file.write_all(bytes).map_err(|error| error.to_string())?;
    file.as_file()
        .sync_all()
        .map_err(|error| error.to_string())?;
    file.persist(destination)
        .map_err(|error| error.to_string())?;
    Ok(())
}

impl Reader {
    pub(super) fn import_annotations(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_pending_writes() {
            return;
        }
        let Some(annotations) = self.annotations.clone() else {
            return;
        };
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import Annotations".into()),
        });
        let page_count = self.document.page_count as u32;
        self.file_task = Some(cx.spawn_in(window, async move |this, cx| {
            let selection = paths.await;
            let result = match selection {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        cx.background_executor()
                            .spawn(async move {
                                let mut json = String::new();
                                std::fs::File::open(path)
                                    .map_err(|error| error.to_string())?
                                    .take(64 * 1024 * 1024 + 1)
                                    .read_to_string(&mut json)
                                    .map_err(|error| error.to_string())?;
                                annotations
                                    .import_json(&json, page_count)
                                    .map_err(|error| error.to_string())
                            })
                            .await
                    } else {
                        Ok(())
                    }
                }
                Ok(Ok(None)) => Ok(()),
                Ok(Err(error)) => Err(error.to_string()),
                Err(error) => Err(error.to_string()),
            };
            let _ = this.update_in(cx, |this, _, cx| {
                this.file_task = None;
                match result {
                    Ok(()) => this.reload_annotations(cx),
                    Err(error) => {
                        this.error = Some(format!("Annotations were not imported: {error}"))
                    }
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn export_annotations(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.export_file(ExportKind::Json, window, cx);
    }

    pub(super) fn export_pdf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.export_file(ExportKind::Pdf, window, cx);
    }

    fn export_file(&mut self, kind: ExportKind, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_pending_writes() {
            return;
        }
        let Some(annotations) = self.annotations.clone() else {
            return;
        };
        let suggested = format!(
            "{}{}",
            self.path.file_stem().unwrap_or_default().to_string_lossy(),
            match kind {
                ExportKind::Json => ".annotations.json",
                ExportKind::Pdf => "-annotated.pdf",
            }
        );
        let destination = cx.prompt_for_new_path(
            self.path.parent().unwrap_or(Path::new(".")),
            Some(&suggested),
        );
        let source = self.path.clone();
        let page_count = self.document.page_count as u32;
        self.file_task = Some(cx.spawn_in(window, async move |this, cx| {
            let selection = destination.await;
            let result = match selection {
                Ok(Ok(Some(path))) => {
                    cx.background_executor()
                        .spawn(async move {
                            match kind {
                                ExportKind::Json => {
                                    let json = annotations
                                        .export_json()
                                        .map_err(|error| error.to_string())?;
                                    write_export(&path, &source, json.as_bytes())
                                }
                                ExportKind::Pdf => {
                                    annotations
                                        .verify_source(&source)
                                        .map_err(|error| error.to_string())?;
                                    let (highlights, strokes) = annotations
                                        .export_annotations(page_count)
                                        .map_err(|error| error.to_string())?;
                                    let highlights = highlights
                                        .into_iter()
                                        .map(|highlight| pdf::PageHighlight {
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
                                        .collect::<Vec<_>>();
                                    let strokes = strokes
                                        .iter()
                                        .map(super::drawing::page_stroke)
                                        .collect::<Vec<_>>();
                                    pdf::export_annotations(&source, &path, &highlights, &strokes)
                                }
                            }
                        })
                        .await
                }
                Ok(Ok(None)) => Ok(()),
                Ok(Err(error)) => Err(error.to_string()),
                Err(error) => Err(error.to_string()),
            };
            let _ = this.update_in(cx, |this, _, cx| {
                this.file_task = None;
                if let Err(error) = result {
                    this.error = Some(format!("Export did not complete: {error}"));
                }
                cx.notify();
            });
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::write_export;

    #[test]
    fn json_export_is_atomic_and_never_replaces_the_source_pdf() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source.pdf");
        let destination = directory.path().join("annotations.json");
        std::fs::write(&source, b"original PDF").unwrap();
        write_export(&destination, &source, b"[]").unwrap();
        assert_eq!(std::fs::read(&destination).unwrap(), b"[]");
        assert!(write_export(&source, &source, b"[]").is_err());
        assert_eq!(std::fs::read(&source).unwrap(), b"original PDF");
    }
}

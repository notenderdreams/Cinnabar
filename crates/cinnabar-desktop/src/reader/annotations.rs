use super::*;
use cinnabar_core::annotations::{AnnotationDocument, NormalizedRect, TextHighlight};

impl Reader {
    pub(crate) fn attach_annotations(
        &mut self,
        annotations: AnnotationDocument,
        cx: &mut Context<Self>,
    ) {
        self.annotations = Some(annotations);
        self.reload_annotations(cx);
    }

    pub(super) fn reload_annotations(&mut self, cx: &mut Context<Self>) {
        let Some(annotations) = &self.annotations else {
            return;
        };
        match annotations.highlights(self.document.page_count as u32) {
            Ok(highlights) => {
                self.highlights.clear();
                for highlight in highlights {
                    self.highlights
                        .entry(highlight.page as usize)
                        .or_default()
                        .push((
                            highlight
                                .rects
                                .into_iter()
                                .map(|rect| SelectionBounds {
                                    x: rect.x,
                                    y: rect.y,
                                    width: rect.width,
                                    height: rect.height,
                                })
                                .collect(),
                            highlight.color,
                        ));
                }
            }
            Err(error) => self.error = Some(error.to_string()),
        }
        cx.notify();
    }

    pub(super) fn save_highlight(
        &mut self,
        page: usize,
        selection: Vec<SelectionBounds>,
        color: u32,
        cx: &mut Context<Self>,
    ) {
        if self.has_pending_writes() {
            self.error =
                Some("Wait for the current annotation or export operation to finish.".into());
            return;
        }
        let Some(annotations) = self.annotations.clone() else {
            self.error = Some("Annotation storage is unavailable.".into());
            return;
        };
        let page_count = self.document.page_count as u32;
        let highlight = TextHighlight {
            page: page as u32,
            rects: selection
                .into_iter()
                .map(|rect| NormalizedRect {
                    x: rect.x,
                    y: rect.y,
                    width: rect.width,
                    height: rect.height,
                })
                .collect(),
            color,
            text: String::new(),
        };
        let work = cx.background_executor().spawn(async move {
            annotations
                .add_highlight(highlight, page_count)
                .map_err(|error| error.to_string())
        });
        self.annotation_task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.annotation_task = None;
                match result {
                    Ok(()) => {
                        this.error = None;
                        this.reload_annotations(cx);
                    }
                    Err(error) => this.error = Some(format!("Highlight was not saved: {error}")),
                }
                cx.notify();
            });
        }));
    }
}

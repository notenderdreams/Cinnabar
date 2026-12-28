use super::*;
use cinnabar_core::annotations::{AnnotationDocument, NormalizedRect, TextHighlight};

#[derive(Clone, Copy)]
pub(super) struct AreaPreview {
    pub page: usize,
    pub rect: SelectionBounds,
    pub color: u32,
}

impl AreaPreview {
    pub fn quad(self, bounds: Bounds<Pixels>) -> PaintQuad {
        let rect = self.rect;
        quad(
            Bounds::new(
                point(
                    bounds.left() + bounds.size.width * rect.x,
                    bounds.top() + bounds.size.height * rect.y,
                ),
                size(
                    bounds.size.width * rect.width,
                    bounds.size.height * rect.height,
                ),
            ),
            px(0.),
            rgba((self.color & 0xffffff00) | (self.color & 0xff).min(0x60)),
            px(2.),
            rgba(self.color | 0xff),
            BorderStyle::default(),
        )
    }
}

pub(super) fn area_preview_bounds(
    start: (f32, f32),
    end: (f32, f32),
    size: Size<Pixels>,
) -> Option<SelectionBounds> {
    let width = (end.0 - start.0).abs();
    let height = (end.1 - start.1).abs();
    (width > 0.
        && height > 0.
        && (width * f32::from(size.width)).max(height * f32::from(size.height)) > 3.)
        .then_some(SelectionBounds {
            x: start.0.min(end.0),
            y: start.1.min(end.1),
            width,
            height,
        })
}

pub(super) fn area_bounds(
    start: (f32, f32),
    end: (f32, f32),
    size: Size<Pixels>,
) -> Option<SelectionBounds> {
    let width = (end.0 - start.0).abs();
    let height = (end.1 - start.1).abs();
    (width * f32::from(size.width) > 6. && height * f32::from(size.height) > 6.).then_some(
        SelectionBounds {
            x: start.0.min(end.0),
            y: start.1.min(end.1),
            width,
            height,
        },
    )
}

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
        match annotations.rendered_annotations(self.document.page_count as u32) {
            Ok(records) => {
                self.rendered_annotations.clear();
                for (id, annotation) in records {
                    self.rendered_annotations
                        .entry(annotation.page() as usize)
                        .or_default()
                        .push((id, annotation));
                }
                self.refresh_visible_annotations();
            }
            Err(error) => self.error = Some(error.to_string()),
        }
        cx.notify();
    }

    pub(super) fn refresh_visible_annotations(&mut self) {
        use cinnabar_core::annotations::NativeAnnotation;
        self.highlights.clear();
        self.strokes.clear();
        for (&page, records) in &self.rendered_annotations {
            for (id, annotation) in records {
                if !id.is_empty()
                    && (self.pending_erase.contains(id)
                        || self
                            .eraser_drag
                            .as_ref()
                            .is_some_and(|drag| drag.ids.contains(id)))
                {
                    continue;
                }
                match annotation {
                    NativeAnnotation::Highlight(highlight) => {
                        self.highlights.entry(page).or_default().push((
                            highlight
                                .rects
                                .iter()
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
                    NativeAnnotation::Stroke(stroke) => {
                        self.strokes
                            .entry(page)
                            .or_default()
                            .push(super::drawing::page_stroke(stroke));
                    }
                }
            }
        }
    }

    pub(super) fn save_highlight(
        &mut self,
        page: usize,
        selection: Vec<SelectionBounds>,
        color: u32,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.has_pending_writes() {
            self.error =
                Some("Wait for the current annotation or export operation to finish.".into());
            return false;
        }
        let Some(annotations) = self.annotations.clone() else {
            self.error = Some("Annotation storage is unavailable.".into());
            return false;
        };
        let area = self.dock_selection.index == 3;
        if area {
            self.pending_area =
                selection
                    .first()
                    .copied()
                    .map(|rect| AreaPreview { page, rect, color });
        }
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
            let result = if area {
                annotations.add_area_highlight(
                    highlight.page,
                    highlight.rects[0],
                    highlight.color,
                    page_count,
                )
            } else {
                annotations.add_highlight(highlight, page_count)
            };
            result.map_err(|error| error.to_string())
        });
        self.annotation_task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.annotation_task = None;
                this.pending_area = None;
                match result {
                    Ok(()) => {
                        this.error = None;
                        this.reload_annotations(cx);
                    }
                    Err(error) => this.error = Some(format!("Highlight was not saved: {error}")),
                }
                this.start_next_stroke(cx);
                cx.notify();
            });
        }));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{Reader, area_bounds};
    use gpui::{Bounds, point, px, size};

    #[test]
    fn area_preview_stroke_shows_the_opaque_selected_color() {
        for color in [0xffda42c0, 0xff5c7a80, 0x42a5ff40, 0x7cd992c0] {
            let preview = super::AreaPreview {
                page: 1,
                rect: cinnabar_pdf::SelectionBounds {
                    x: 0.1,
                    y: 0.2,
                    width: 0.3,
                    height: 0.4,
                },
                color,
            };
            let quad = preview.quad(Bounds::new(point(px(0.), px(0.)), size(px(600.), px(800.))));
            assert_eq!(quad.border_color, gpui::rgba(color | 0xff).into());
            assert_eq!(quad.border_widths, gpui::Edges::all(px(2.)));
        }
    }

    #[test]
    fn area_preview_starts_before_the_commit_threshold_without_saving_tiny_boxes() {
        let size = size(px(100.), px(100.));
        for (start, end) in [
            ((0., 0.), (0.04, 0.01)),
            ((0.04, 0.01), (0., 0.)),
            ((0., 0.), (0.01, 0.04)),
        ] {
            assert!(super::area_preview_bounds(start, end, size).is_some());
            assert!(area_bounds(start, end, size).is_none());
        }
        assert!(super::area_preview_bounds((0., 0.), (0.03, 0.03), size).is_none());
        assert!(super::area_preview_bounds((0., 0.), (0., 0.5), size).is_none());
    }

    #[test]
    fn area_preview_is_a_scaled_gpu_quad_without_a_page_bitmap() {
        let preview = super::AreaPreview {
            page: 2,
            rect: cinnabar_pdf::SelectionBounds {
                x: 0.25,
                y: 0.125,
                width: 0.5,
                height: 0.25,
            },
            color: 0xffda42c0,
        };
        for scale in [1., 4.] {
            let quad = preview.quad(Bounds::new(
                point(px(20.), px(30.)),
                size(px(600. * scale), px(800. * scale)),
            ));
            assert_eq!(
                quad.bounds,
                Bounds::new(
                    point(px(20. + 150. * scale), px(30. + 100. * scale)),
                    size(px(300. * scale), px(200. * scale)),
                )
            );
            assert_eq!(quad.background, gpui::rgba(0xffda4260).into());
            assert_eq!(quad.border_color, gpui::rgba(0xffda42ff).into());
        }
        let transparent = super::AreaPreview {
            color: 0xffda4220,
            ..preview
        };
        assert_eq!(
            transparent
                .quad(Bounds::new(point(px(0.), px(0.)), size(px(100.), px(100.))))
                .background,
            gpui::rgba(0xffda4220).into()
        );
    }

    #[test]
    fn area_drag_normalizes_every_direction() {
        let size = size(px(600.), px(800.));
        for (start, end) in [
            ((0.1, 0.2), (0.7, 0.8)),
            ((0.7, 0.8), (0.1, 0.2)),
            ((0.1, 0.8), (0.7, 0.2)),
            ((0.7, 0.2), (0.1, 0.8)),
        ] {
            let rect = area_bounds(start, end, size).unwrap();
            assert_eq!(rect.x, 0.1);
            assert_eq!(rect.y, 0.2);
            assert!((rect.width - 0.6).abs() < 0.00001);
            assert!((rect.height - 0.6).abs() < 0.00001);
        }
    }

    #[test]
    fn area_drag_uses_react_minimum_size_on_both_axes() {
        let start = (0., 0.);
        let size = size(px(100.), px(100.));
        for end in [(0., 0.), (0.06, 0.5), (0.5, 0.06), (0., 0.5), (0.5, 0.)] {
            assert!(area_bounds(start, end, size).is_none());
        }
        assert!(area_bounds(start, (0.07, 0.07), size).is_some());
    }

    #[test]
    fn page_points_clamp_area_drags_to_page_edges() {
        let bounds = Bounds::new(point(px(20.), px(30.)), size(px(100.), px(200.)));
        let start = Reader::page_point(bounds, point(px(-10.), px(20.)));
        let end = Reader::page_point(bounds, point(px(150.), px(250.)));
        let rect = area_bounds(start, end, bounds.size).unwrap();
        assert_eq!((rect.x, rect.y, rect.width, rect.height), (0., 0., 1., 1.));
    }

    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "requires the external PDFium runtime"
    )]
    fn saved_area_renders_and_exports_only_on_its_page_in_a_native_pdf() {
        use cinnabar_core::annotations::{AnnotationDocument, NormalizedRect};
        use cinnabar_pdf::{Document, PageHighlight, SelectionBounds};

        let directory = tempfile::tempdir().unwrap();
        let source = crate::test_support::multipage_pdf(directory.path());
        let original = std::fs::read(&source).unwrap();
        let document = Document::open(&source).unwrap();
        let annotations = AnnotationDocument::open(directory.path(), &source).unwrap();
        annotations
            .add_area_highlight(
                2,
                NormalizedRect {
                    x: 0.1,
                    y: 0.4,
                    width: 0.3,
                    height: 0.15,
                },
                0xffda42c0,
                document.page_count as u32,
            )
            .unwrap();
        drop(annotations);
        let reopened = AnnotationDocument::open(directory.path(), &source).unwrap();
        let highlights = reopened.export_highlights(3).unwrap();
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
        let base = Document::render_file(&source, 2, 240).unwrap();
        let preview = cinnabar_pdf::multiply_highlights(
            base.buffer().as_raw().clone(),
            240,
            320,
            &[(highlights[0].rects.clone(), highlights[0].color)],
        )
        .unwrap();
        assert_ne!(
            preview.buffer().get_pixel(60, 160),
            base.buffer().get_pixel(60, 160)
        );
        let destination = directory.path().join("annotated.pdf");
        cinnabar_pdf::export_highlights(&source, &destination, &highlights).unwrap();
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
            let rendered = Document::render_file(&destination, page, 240).unwrap();
            let pixel = rendered.buffer().get_pixel(60, 160);
            if page == 2 {
                assert_ne!(pixel, base.buffer().get_pixel(60, 160));
            } else {
                assert_eq!(pixel, base.buffer().get_pixel(60, 160));
            }
        }
    }
}

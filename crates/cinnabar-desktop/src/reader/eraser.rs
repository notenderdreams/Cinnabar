use super::*;
use cinnabar_core::annotations::NativeAnnotation;
use lyon::geom::{LineSegment, point as geometry_point};
use std::collections::HashSet;

pub(super) struct EraserDrag {
    pub page: usize,
    last: (f32, f32),
    pub ids: HashSet<String>,
}

fn segment(start: (f32, f32), end: (f32, f32), dimensions: (f32, f32)) -> LineSegment<f32> {
    LineSegment {
        from: geometry_point(start.0 * dimensions.0, start.1 * dimensions.1),
        to: geometry_point(end.0 * dimensions.0, end.1 * dimensions.1),
    }
}

fn segments_touch(a: &LineSegment<f32>, b: &LineSegment<f32>, radius: f32) -> bool {
    a.intersection(b).is_some()
        || a.square_distance_to_point(b.from)
            .min(a.square_distance_to_point(b.to))
            .min(b.square_distance_to_point(a.from))
            .min(b.square_distance_to_point(a.to))
            <= radius * radius
}

fn hit(
    annotation: &NativeAnnotation,
    sweep: &LineSegment<f32>,
    dimensions: (f32, f32),
    scale: f32,
) -> bool {
    match annotation {
        NativeAnnotation::Highlight(highlight) => highlight.rects.iter().any(|rect| {
            let left = rect.x * dimensions.0 - 22.;
            let top = rect.y * dimensions.1 - 22.;
            let right = (rect.x + rect.width) * dimensions.0 + 22.;
            let bottom = (rect.y + rect.height) * dimensions.1 + 22.;
            let inside = |p: lyon::geom::Point<f32>| {
                p.x >= left && p.x <= right && p.y >= top && p.y <= bottom
            };
            let corners = [
                (left, top),
                (right, top),
                (right, bottom),
                (left, bottom),
                (left, top),
            ];
            inside(sweep.from)
                || inside(sweep.to)
                || corners
                    .windows(2)
                    .any(|edge| segments_touch(sweep, &segment(edge[0], edge[1], (1., 1.)), 0.))
        }),
        NativeAnnotation::Stroke(stroke) => {
            let radius = 22. + stroke.stroke_width * scale.max(0.1);
            let points = &stroke.points;
            if points.len() == 1 {
                return sweep.square_distance_to_point(geometry_point(
                    points[0].x * dimensions.0,
                    points[0].y * dimensions.1,
                )) <= radius * radius;
            }
            points.windows(2).any(|pair| {
                let line = segment((pair[0].x, pair[0].y), (pair[1].x, pair[1].y), dimensions);
                segments_touch(sweep, &line, radius)
            })
        }
    }
}

impl Reader {
    pub(super) fn start_erasing(
        &mut self,
        page: usize,
        bounds: Bounds<Pixels>,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        if self.has_pending_writes() || self.annotations.is_none() {
            self.error = Some("Wait for annotation storage to finish before erasing.".into());
            cx.notify();
            return;
        }
        self.cancel_annotation_drag();
        self.error = None;
        let start = Self::page_point(bounds, position);
        self.drag_start = Some((page, start));
        self.eraser_drag = Some(EraserDrag {
            page,
            last: start,
            ids: HashSet::new(),
        });
        self.erase_to(page, bounds, position);
        cx.notify();
    }

    pub(super) fn erase_to(
        &mut self,
        page: usize,
        bounds: Bounds<Pixels>,
        position: Point<Pixels>,
    ) {
        let Some(drag) = self.eraser_drag.as_mut().filter(|drag| drag.page == page) else {
            return;
        };
        let end = (
            (position.x - bounds.left()) / bounds.size.width,
            (position.y - bounds.top()) / bounds.size.height,
        );
        let dimensions = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        let sweep = segment(drag.last, end, dimensions);
        let scale = dimensions.0 / self.dimensions[page - 1].0;
        let previous = drag.ids.len();
        if let Some(annotations) = self.rendered_annotations.get(&page) {
            for (id, annotation) in annotations {
                if !id.is_empty()
                    && !drag.ids.contains(id)
                    && hit(annotation, &sweep, dimensions, scale)
                {
                    drag.ids.insert(id.clone());
                }
            }
        }
        drag.last = end;
        if previous != drag.ids.len() {
            self.refresh_visible_annotations();
        }
    }

    pub(super) fn finish_erasing(
        &mut self,
        page: usize,
        bounds: Bounds<Pixels>,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.erase_to(page, bounds, position);
        let Some(drag) = self.eraser_drag.take() else {
            return;
        };
        self.drag_start = None;
        if drag.ids.is_empty() {
            cx.notify();
            return;
        }
        let Some(annotations) = self.annotations.clone() else {
            self.refresh_visible_annotations();
            return;
        };
        self.pending_erase = drag.ids;
        let ids: Vec<_> = self.pending_erase.iter().cloned().collect();
        let work = cx.background_executor().spawn(async move {
            annotations
                .remove_annotations(&ids)
                .map_err(|error| error.to_string())
        });
        self.annotation_task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.annotation_task = None;
                this.pending_erase.clear();
                this.reload_annotations(cx);
                if let Err(error) = result {
                    this.error = Some(format!("Annotations were not erased: {error}"));
                }
                this.start_next_stroke(cx);
                cx.notify();
            });
        }));
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{hit, segment};
    use cinnabar_core::annotations::{
        DrawingStroke, NativeAnnotation, NormalizedPoint, NormalizedRect, StrokeKind, TextHighlight,
    };

    fn stroke(points: &[(f32, f32)]) -> NativeAnnotation {
        NativeAnnotation::Stroke(DrawingStroke {
            page: 1,
            points: points
                .iter()
                .map(|&(x, y)| NormalizedPoint { x, y })
                .collect(),
            color: 0xffda42ff,
            stroke_width: 3.,
            kind: StrokeKind::Pen,
        })
    }

    #[test]
    fn eraser_hits_segments_and_dots_without_erasing_the_whole_bounding_box() {
        let dimensions = (1000., 500.);
        let path = stroke(&[(0.1, 0.1), (0.9, 0.9)]);
        assert!(hit(
            &path,
            &segment((0.5, 0.5), (0.5, 0.5), dimensions),
            dimensions,
            1.
        ));
        assert!(!hit(
            &path,
            &segment((0.1, 0.9), (0.1, 0.9), dimensions),
            dimensions,
            1.
        ));
        assert!(hit(
            &stroke(&[(0.5, 0.5)]),
            &segment((0.5, 0.5), (0.5, 0.5), dimensions),
            dimensions,
            1.
        ));
    }

    #[test]
    fn swept_eraser_catches_fast_crossings_between_mouse_events() {
        let dimensions = (1000., 500.);
        let sweep = segment((0.1, 0.5), (0.9, 0.5), dimensions);
        assert!(hit(
            &stroke(&[(0.5, 0.1), (0.5, 0.9)]),
            &sweep,
            dimensions,
            1.
        ));
        let highlight = NativeAnnotation::Highlight(TextHighlight {
            page: 1,
            rects: vec![NormalizedRect {
                x: 0.45,
                y: 0.45,
                width: 0.1,
                height: 0.1,
            }],
            color: 0xffda42c0,
            text: String::new(),
        });
        assert!(hit(&highlight, &sweep, dimensions, 1.));
        assert!(!hit(
            &highlight,
            &segment((-0.2, 0.1), (-0.1, 0.9), dimensions),
            dimensions,
            1.
        ));
    }

    #[test]
    fn eraser_scales_stroke_tolerance_but_keeps_the_brush_radius_in_display_pixels() {
        let stroke = stroke(&[(0.1, 0.5), (0.9, 0.5)]);
        for scale in [0.5, 1., 2.] {
            let dimensions = (1000. * scale, 500. * scale);
            let near = (0.5, 0.5 + (22. + 3. * scale - 1.) / dimensions.1);
            let far = (0.5, 0.5 + (22. + 3. * scale + 1.) / dimensions.1);
            assert!(hit(
                &stroke,
                &segment(near, near, dimensions),
                dimensions,
                scale
            ));
            assert!(!hit(
                &stroke,
                &segment(far, far, dimensions),
                dimensions,
                scale
            ));
        }
    }
}

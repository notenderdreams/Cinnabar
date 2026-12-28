use super::*;
use cinnabar_core::annotations::{DrawingStroke, NormalizedPoint, StrokeKind};

const MAX_LIVE_POINTS: usize = 4096;

pub(super) fn new_stroke(
    page: usize,
    tool: usize,
    color: u32,
    start: (f32, f32),
) -> Option<DrawingStroke> {
    let kind = match tool {
        2 => StrokeKind::Highlighter,
        4 => StrokeKind::Pen,
        _ => return None,
    };
    Some(DrawingStroke {
        page: page as u32,
        points: vec![NormalizedPoint {
            x: start.0,
            y: start.1,
        }],
        color: if kind == StrokeKind::Pen {
            color | 0xff
        } else {
            color
        },
        stroke_width: if kind == StrokeKind::Pen { 3. } else { 7.5 },
        kind,
    })
}

pub(super) fn sample(stroke: &mut DrawingStroke, end: (f32, f32), size: Size<Pixels>, force: bool) {
    let Some(last) = stroke.points.last() else {
        return;
    };
    let distance =
        ((end.0 - last.x) * f32::from(size.width)).hypot((end.1 - last.y) * f32::from(size.height));
    if distance == 0. || (!force && distance < 0.75) {
        return;
    }
    if stroke.points.len() >= MAX_LIVE_POINTS {
        let mut index = 0;
        stroke.points.retain(|_| {
            let keep = index % 2 == 0;
            index += 1;
            keep
        });
    }
    stroke.points.push(NormalizedPoint { x: end.0, y: end.1 });
}

pub(super) fn page_stroke(stroke: &DrawingStroke) -> pdf::PageStroke {
    pdf::PageStroke {
        page: stroke.page,
        points: stroke
            .points
            .iter()
            .map(|point| (point.x, point.y))
            .collect(),
        color: stroke.color,
        stroke_width: stroke.stroke_width,
        highlighter: stroke.kind == StrokeKind::Highlighter,
    }
}

pub(super) fn paint_preview(
    stroke: &DrawingStroke,
    bounds: Bounds<Pixels>,
    page_width: f32,
    window: &mut Window,
) {
    let Some(first) = stroke.points.first() else {
        return;
    };
    let width = px(stroke.stroke_width * f32::from(bounds.size.width) / page_width);
    let position = |p: &NormalizedPoint| {
        point(
            bounds.left() + bounds.size.width * p.x,
            bounds.top() + bounds.size.height * p.y,
        )
    };
    if stroke.points.len() == 1 {
        let center = position(first);
        window.paint_quad(
            fill(
                Bounds::new(center - point(width / 2., width / 2.), size(width, width)),
                rgba(stroke.color),
            )
            .corner_radii(width / 2.),
        );
        return;
    }
    let mut path = PathBuilder::stroke(width).with_style(PathStyle::Stroke(
        StrokeOptions::default()
            .with_line_width(f32::from(width))
            .with_line_cap(lyon::tessellation::LineCap::Round)
            .with_line_join(lyon::tessellation::LineJoin::Round),
    ));
    path.move_to(position(first));
    for point in &stroke.points[1..] {
        path.line_to(position(point));
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, rgba(stroke.color));
    }
}

impl Reader {
    pub(super) fn cancel_annotation_drag(&mut self) {
        self.drag_start = None;
        self.live_selection.clear();
        self.live_stroke = None;
        if self.eraser_drag.take().is_some() {
            self.refresh_visible_annotations();
        }
    }

    pub(super) fn save_stroke(&mut self, stroke: DrawingStroke, cx: &mut Context<Self>) {
        if self.annotations.is_none()
            || self.file_task.is_some()
            || self.pending_strokes.len() >= 64
        {
            self.error = Some(
                "The drawing could not be saved while annotation storage is unavailable or busy."
                    .into(),
            );
            return;
        }
        self.pending_strokes.push_back(stroke);
        self.start_next_stroke(cx);
    }

    pub(super) fn start_next_stroke(&mut self, cx: &mut Context<Self>) {
        if self.annotation_task.is_some() || self.file_task.is_some() {
            return;
        }
        let Some(stroke) = self.pending_strokes.front().cloned() else {
            return;
        };
        let Some(annotations) = self.annotations.clone() else {
            return;
        };
        let count = self.document.page_count as u32;
        let work = cx.background_executor().spawn(async move {
            annotations
                .add_stroke(stroke, count)
                .map_err(|error| error.to_string())
        });
        self.annotation_task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.annotation_task = None;
                this.pending_strokes.pop_front();
                match result {
                    Ok(()) => this.reload_annotations(cx),
                    Err(error) => this.error = Some(format!("Drawing was not saved: {error}")),
                }
                this.start_next_stroke(cx);
                cx.notify();
            });
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_LIVE_POINTS, new_stroke, sample};
    use gpui::{px, size};

    #[test]
    fn freehand_tools_match_react_width_and_opacity_rules() {
        let highlighter = new_stroke(2, 2, 0xffda4273, (0.2, 0.3)).unwrap();
        let pen = new_stroke(2, 4, 0xffda4273, (0.2, 0.3)).unwrap();
        assert_eq!(highlighter.stroke_width, 7.5);
        assert_eq!(highlighter.color, 0xffda4273);
        assert_eq!(pen.stroke_width, 3.);
        assert_eq!(pen.color, 0xffda42ff);
        assert!(new_stroke(2, 3, 0, (0., 0.)).is_none());
    }

    #[test]
    fn sampling_stays_bounded_and_keeps_the_release_endpoint() {
        let mut stroke = new_stroke(1, 4, 0xffda4273, (0., 0.)).unwrap();
        let dimensions = size(px(600.), px(800.));
        sample(&mut stroke, (0.0001, 0.), dimensions, false);
        assert_eq!(stroke.points.len(), 1);
        for index in 0..20_000 {
            sample(
                &mut stroke,
                ((index % 100) as f32 / 100., 0.5),
                dimensions,
                false,
            );
        }
        sample(&mut stroke, (0.9901, 0.5), dimensions, true);
        assert!(stroke.points.len() <= MAX_LIVE_POINTS);
        assert_eq!(stroke.points[0].x, 0.);
        assert_eq!(stroke.points.last().unwrap().x, 0.9901);
    }
}

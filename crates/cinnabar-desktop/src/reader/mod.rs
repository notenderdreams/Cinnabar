mod annotations;
mod assistant;
mod capture;
pub(crate) mod controls;
mod display;
mod drawing;
mod eraser;
mod explanation;
mod files;
#[cfg(test)]
mod input_tests;
mod view;

use crate::*;
use cinnabar_pdf as pdf;
use gpui::prelude::*;
use gpui_component::{
    Sizable,
    color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState},
    input::{Input, InputEvent, InputState},
};
use pdf::{Document, SelectionBounds};
use std::{
    cell::Cell,
    collections::{HashMap, HashSet, VecDeque},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

const SIDEBAR_WIDTH: f32 = 286.;
const PAGE_PADDING: f32 = 20.;
const END_OF_DOCUMENT_PADDING: f32 = 80.;
const ZOOM_STEP: f32 = 0.15;
const MAX_ZOOM: f32 = 9.;
const MAX_CACHED_PAGES: usize = 12;
const MAX_CACHE_BYTES: usize = 96 * 1024 * 1024;

type Highlight = (Vec<SelectionBounds>, u32);

struct CompositedPage {
    highlights: Vec<Highlight>,
    strokes: Vec<pdf::PageStroke>,
    image: Arc<RenderImage>,
}

struct PageRender {
    pixel_width: u32,
    last_used: u64,
    image: Option<Arc<RenderImage>>,
    composited: Option<CompositedPage>,
    error: Option<String>,
    task: Option<Task<()>>,
}

struct PanDrag {
    button: MouseButton,
    position: Point<Pixels>,
}

pub(crate) struct Reader {
    display: display::DisplayControls,
    reading_filter: pdf::ReadingFilter,
    render_generation: u64,
    annotations: Option<cinnabar_core::annotations::AnnotationDocument>,
    annotation_task: Option<Task<()>>,
    file_task: Option<Task<()>>,
    copy_task: Option<Task<()>>,
    region_prompt: Option<Entity<explanation::RegionPrompt>>,
    ai_input: Entity<InputState>,
    ai_messages: Vec<assistant::ChatMessage>,
    ai_error: Option<String>,
    ai_job: Option<crate::ai::AiJob>,
    ai_task: Option<Task<()>>,
    ai_scroll: ScrollHandle,
    _ai_subscription: Subscription,
    library: Option<crate::library::ReadingSession>,
    progress_task: Option<Task<()>>,
    _release_subscription: Subscription,
    assistant_open: bool,
    assistant_motion: Option<view::SidebarMotion>,
    dock_selection: controls::Selection,
    panel_selection: controls::Selection,
    sidebar_open: bool,
    sidebar_motion: Option<view::SidebarMotion>,
    layout_selection: controls::Selection,
    path: PathBuf,
    document: Document,
    page: usize,
    zoom: Option<f32>,
    dimensions: Vec<(f32, f32)>,
    widest_page: f32,
    renders: HashMap<usize, PageRender>,
    render_clock: u64,
    error: Option<String>,
    page_list: ListState,
    horizontal_scroll: ScrollHandle,
    horizontal_overflow: Option<f32>,
    pan_drag: Option<PanDrag>,
    pan_space_held: bool,
    _window_activation: Subscription,
    pages_scroll: UniformListScrollHandle,
    focus: FocusHandle,
    page_input: Entity<InputState>,
    color_picker: Entity<ColorPickerState>,
    highlight_color: Option<u32>,
    preferred_highlight: u32,
    drag_start: Option<(usize, (f32, f32))>,
    live_selection: Vec<SelectionBounds>,
    pending_area: Option<annotations::AreaPreview>,
    live_stroke: Option<cinnabar_core::annotations::DrawingStroke>,
    pending_strokes: VecDeque<cinnabar_core::annotations::DrawingStroke>,
    strokes: HashMap<usize, Vec<pdf::PageStroke>>,
    rendered_annotations:
        HashMap<usize, Vec<(String, cinnabar_core::annotations::NativeAnnotation)>>,
    eraser_drag: Option<eraser::EraserDrag>,
    pending_erase: HashSet<String>,
    highlights: HashMap<usize, Vec<Highlight>>,
    _subscription: Subscription,
    _color_subscription: Subscription,
}

impl Reader {
    fn trim_cache(&mut self, cx: &mut Context<Self>) {
        loop {
            let bytes: usize = self
                .renders
                .values()
                .map(|render| {
                    render
                        .image
                        .iter()
                        .chain(render.composited.iter().map(|page| &page.image))
                        .filter_map(|image| image.as_bytes(0).map(<[u8]>::len))
                        .sum::<usize>()
                })
                .sum();
            if bytes <= MAX_CACHE_BYTES {
                break;
            }
            let oldest = self
                .renders
                .iter()
                .filter(|(page, _)| **page != self.page)
                .min_by_key(|(_, render)| render.last_used)
                .map(|(page, _)| *page);
            let Some(render) = oldest.and_then(|page| self.renders.remove(&page)) else {
                break;
            };
            for image in render
                .image
                .into_iter()
                .chain(render.composited.map(|page| page.image))
            {
                cx.drop_image(image, None);
            }
        }
    }

    pub(crate) fn release_images(&mut self, window: &mut Window) {
        for (_, render) in self.renders.drain() {
            for image in render
                .image
                .into_iter()
                .chain(render.composited.map(|page| page.image))
            {
                let _ = window.drop_image(image);
            }
        }
    }

    pub(crate) fn new(
        path: PathBuf,
        document: Document,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = cx
            .global::<crate::preferences::Preferences>()
            .current
            .clone();
        let display = display::DisplayControls::new(&settings, window, cx);
        let page_input = cx.new(|cx| InputState::new(window, cx).default_value("1"));
        let ai_input = cx.new(|cx| {
            InputState::new(window, cx)
                .multi_line(true)
                .placeholder("Ask about the current page…")
        });
        let ai_subscription = cx.subscribe_in(&ai_input, window, |this, _, event, window, cx| {
            if let InputEvent::PressEnter { secondary: true } = event {
                this.send_ai(window, cx);
            }
        });
        let subscription = cx.subscribe_in(&page_input, window, |this, _, event, window, cx| {
            cx.notify();
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                let value = this.page_input.read(cx).value();
                match value.trim().parse::<usize>() {
                    Ok(page) if (1..=this.document.page_count).contains(&page) => {
                        this.go(page, window, cx);
                        if matches!(event, InputEvent::PressEnter { .. }) {
                            this.focus.focus(window);
                        }
                    }
                    _ => {
                        this.page_input.update(cx, |input, cx| {
                            input.set_value(this.page.to_string(), window, cx)
                        });
                    }
                }
            }
        });
        let focus = cx.focus_handle();
        focus.focus(window);
        let color_picker = cx.new(|cx| ColorPickerState::new(window, cx));
        color_picker.update(cx, |picker, cx| {
            picker.set_value(rgb(settings.highlight_color >> 8), window, cx)
        });
        let color_subscription = cx.subscribe_in(
            &color_picker,
            window,
            |this, _, event: &ColorPickerEvent, window, cx| {
                let ColorPickerEvent::Change(color) = event;
                if let Some(color) = color {
                    this.preferred_highlight = Self::custom_highlight(*color);
                }
                let color = if matches!(this.dock_selection.index, 1..=4) {
                    color.map(Self::custom_highlight)
                } else {
                    None
                };
                this.set_highlight_color(color, cx);
                this.focus.focus(window);
            },
        );
        let dimensions: Vec<_> = (1..=document.page_count)
            .map(|page| {
                let (w, h) = document.dimensions(page).unwrap_or((612., 792.));
                (w as f32, h as f32)
            })
            .collect();
        let widest_page = dimensions.iter().map(|&(w, _)| w).fold(0., f32::max);
        let page_list = ListState::new(document.page_count, ListAlignment::Top, px(240.));
        let reader = cx.entity().downgrade();
        page_list.set_scroll_handler(move |_, window, cx| {
            let reader = reader.clone();
            window.defer(cx, move |window, cx| {
                let _ = reader.update(cx, |this, cx| {
                    let page = (this.page_list.logical_scroll_top().item_ix + 1)
                        .min(this.document.page_count);
                    if page != this.page {
                        this.set_current_page(page, window, cx);
                    }
                });
            });
        });
        Self {
            display,
            reading_filter: display::reading_filter(&settings),
            render_generation: 0,
            annotations: None,
            annotation_task: None,
            file_task: None,
            copy_task: None,
            region_prompt: None,
            ai_input,
            ai_messages: Vec::new(),
            ai_error: None,
            ai_job: None,
            ai_task: None,
            ai_scroll: ScrollHandle::new(),
            _ai_subscription: ai_subscription,
            library: None,
            progress_task: None,
            _release_subscription: cx.on_release(|this, cx| {
                if let Some(session) = &this.library
                    && let Err(error) = session.save()
                {
                    eprintln!("Could not save reading position: {error}");
                }
                this.save_preferences(cx);
            }),
            assistant_open: settings.assistant_open,
            assistant_motion: None,
            dock_selection: controls::Selection::new(0),
            panel_selection: controls::Selection::new(0),
            sidebar_open: settings.sidebar_open,
            sidebar_motion: None,
            layout_selection: controls::Selection::new(0),
            path,
            document,
            page: 1,
            zoom: settings.zoom,
            dimensions,
            widest_page,
            renders: HashMap::new(),
            render_clock: 0,
            error: cx.global::<crate::preferences::Preferences>().error.clone(),
            page_list,
            horizontal_scroll: ScrollHandle::new(),
            horizontal_overflow: None,
            pan_drag: None,
            pan_space_held: false,
            _window_activation: cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.pan_drag = None;
                    this.pan_space_held = false;
                    this.cancel_annotation_drag();
                    cx.notify();
                }
            }),
            pages_scroll: UniformListScrollHandle::new(),
            focus,
            page_input,
            color_picker,
            highlight_color: None,
            preferred_highlight: settings.highlight_color,
            drag_start: None,
            live_selection: Vec::new(),
            pending_area: None,
            live_stroke: None,
            pending_strokes: VecDeque::new(),
            strokes: HashMap::new(),
            rendered_annotations: HashMap::new(),
            eraser_drag: None,
            pending_erase: HashSet::new(),
            highlights: HashMap::new(),
            _subscription: subscription,
            _color_subscription: color_subscription,
        }
    }

    fn custom_highlight(color: Hsla) -> u32 {
        (u32::from(Rgba::from(color)) & 0xffffff00) | 0xc0
    }

    pub(crate) fn has_pending_writes(&self) -> bool {
        self.annotation_task.is_some()
            || self.file_task.is_some()
            || !self.pending_strokes.is_empty()
            || !self.pending_erase.is_empty()
            || self.eraser_drag.is_some()
    }

    pub(crate) fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub(crate) fn focus(&self, window: &mut Window) {
        self.focus.focus(window);
    }

    pub(crate) fn resume(
        &mut self,
        library: cinnabar_core::library::LibraryState,
        document: &cinnabar_core::library::LibraryDocument,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.library = Some(crate::library::ReadingSession::new(
            library,
            document.id.clone(),
            document.last_read_page.unwrap_or(1),
        ));
        self.go(document.last_read_page.unwrap_or(1) as usize, window, cx);
        if let Some(error) = cx.global::<crate::preferences::Preferences>().error.clone() {
            self.error = Some(error);
        }
    }

    fn set_highlight_color(&mut self, color: Option<u32>, cx: &mut Context<Self>) {
        self.highlight_color = color;
        if let Some(color) = color {
            self.preferred_highlight = color;
        }
        self.save_preferences(cx);
        self.cancel_annotation_drag();
        cx.notify();
    }

    fn select_tool(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(index, 0..=6 | 9) {
            return;
        }
        self.pan_drag = None;
        self.pan_space_held = false;
        self.dock_selection.select(index);
        let color = matches!(index, 1..=4).then_some(self.preferred_highlight);
        self.set_highlight_color(color, cx);
        self.focus.focus(window);
    }

    fn page_point(bounds: Bounds<Pixels>, position: Point<Pixels>) -> (f32, f32) {
        (
            ((position.x - bounds.origin.x) / bounds.size.width).clamp(0., 1.),
            ((position.y - bounds.origin.y) / bounds.size.height).clamp(0., 1.),
        )
    }

    fn update_live_selection(
        &mut self,
        page: usize,
        bounds: Bounds<Pixels>,
        position: Point<Pixels>,
    ) {
        let Some((_, start)) = self.drag_start.filter(|(drag_page, _)| *drag_page == page) else {
            return;
        };
        if self.eraser_drag.is_some() {
            self.erase_to(page, bounds, position);
            return;
        }
        let end = Self::page_point(bounds, position);
        if let Some(stroke) = &mut self.live_stroke {
            drawing::sample(stroke, end, bounds.size, false);
            return;
        }
        let dx = (start.0 - end.0).abs() * f32::from(bounds.size.width);
        let dy = (start.1 - end.1).abs() * f32::from(bounds.size.height);
        self.live_selection = if matches!(self.dock_selection.index, 3 | 5 | 6) {
            annotations::area_preview_bounds(start, end, bounds.size)
                .into_iter()
                .collect()
        } else if dx.max(dy) >= 3. {
            self.document.selection_bounds(page, start, end)
        } else {
            Vec::new()
        };
    }

    fn finish_selection(
        &mut self,
        page: usize,
        bounds: Bounds<Pixels>,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((_, start)) = self.drag_start.filter(|(drag_page, _)| *drag_page == page) else {
            return;
        };
        if self.eraser_drag.is_some() {
            self.finish_erasing(page, bounds, position, cx);
            return;
        }
        if matches!(self.dock_selection.index, 5 | 6) {
            let explain = self.dock_selection.index == 6;
            let end = Self::page_point(bounds, position);
            let region = if explain {
                Some(explanation::prompt_bounds(start, end, bounds.size))
            } else {
                annotations::area_bounds(start, end, bounds.size)
            };
            self.cancel_annotation_drag();
            if let Some(region) = region {
                self.select_tool(0, window, cx);
                if explain {
                    self.explain_region(page, region, position, window, cx);
                } else {
                    self.copy_snip(page, region, cx);
                }
            }
            cx.notify();
            return;
        }
        if let Some(mut stroke) = self.live_stroke.take() {
            drawing::sample(
                &mut stroke,
                Self::page_point(bounds, position),
                bounds.size,
                true,
            );
            self.cancel_annotation_drag();
            self.save_stroke(stroke, cx);
            cx.notify();
            return;
        }
        self.update_live_selection(page, bounds, position);
        if self.dock_selection.index == 3 {
            self.live_selection =
                annotations::area_bounds(start, Self::page_point(bounds, position), bounds.size)
                    .into_iter()
                    .collect();
        }
        self.drag_start = None;
        let selection = std::mem::take(&mut self.live_selection);
        if let Some(color) = self.highlight_color.filter(|_| !selection.is_empty())
            && self.save_highlight(page, selection, color, cx)
            && self.dock_selection.index == 3
        {
            self.select_tool(0, window, cx);
        }
        cx.notify();
    }

    fn set_current_page(&mut self, page: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.page = page;
        self.pages_scroll
            .scroll_to_item(page - 1, ScrollStrategy::Center);
        self.error = None;
        self.page_input.update(cx, |input, cx| {
            input.set_value(page.to_string(), window, cx)
        });
        if let Some(session) = self.library.clone() {
            session.set_page(page as u32);
            self.progress_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(400))
                    .await;
                let result = cx
                    .background_executor()
                    .spawn(async move { session.save() })
                    .await;
                if let Err(error) = result {
                    let _ = this.update(cx, |this, cx| {
                        this.error = Some(format!("Could not save reading position: {error}"));
                        cx.notify();
                    });
                }
            }));
        }
        cx.notify();
    }

    fn go(&mut self, page: usize, window: &mut Window, cx: &mut Context<Self>) {
        let page = page.clamp(1, self.document.page_count);
        self.page_list.scroll_to(ListOffset {
            item_ix: page - 1,
            offset_in_item: px(0.),
        });
        self.cancel_annotation_drag();
        self.set_current_page(page, window, cx);
    }

    fn change_zoom(&mut self, zoom: Option<f32>, window: &Window, cx: &mut Context<Self>) {
        let available = self.available_width(window);
        let viewport_width = available + 2. * PAGE_PADDING;
        let new_overflow = self.canvas_width(available, zoom) - viewport_width;
        if self.zoom == zoom {
            if zoom.is_none() {
                self.set_horizontal_pan(0., new_overflow);
                cx.notify();
            }
            return;
        }
        self.cancel_annotation_drag();
        let viewport = self.horizontal_scroll.bounds().size;
        let center_y = f32::from(viewport.height) * 0.5;
        let page_scale =
            |index: usize, zoom: Option<f32>| zoom.unwrap_or(available / self.dimensions[index].0);
        let row_height = |index: usize, zoom: Option<f32>| {
            self.dimensions[index].1 * page_scale(index, zoom) + PAGE_PADDING
        };
        let top = self.page_list.logical_scroll_top();
        let last = self.dimensions.len() - 1;
        let mut index = top.item_ix.min(last);
        let mut y = f32::from(top.offset_in_item) + center_y;
        while index < last && y >= row_height(index, self.zoom) {
            y -= row_height(index, self.zoom);
            index += 1;
        }

        let ratio = page_scale(index, zoom) / page_scale(index, self.zoom);
        let page_y = (y - PAGE_PADDING).clamp(0., row_height(index, self.zoom) - PAGE_PADDING);
        let mut offset = y + page_y * (ratio - 1.) - center_y;
        while offset < 0. && index > 0 {
            index -= 1;
            offset += row_height(index, zoom);
        }

        let old_overflow = self.canvas_width(available, self.zoom) - viewport_width;
        let old_pan = f32::from(self.horizontal_scroll.offset().x) + old_overflow * 0.5;
        let new_pan = if zoom.is_none() { 0. } else { old_pan * ratio };
        self.zoom = zoom;
        self.save_preferences(cx);
        self.page_list.reset(self.document.page_count);
        self.page_list.scroll_to(ListOffset {
            item_ix: index,
            offset_in_item: px(offset.max(0.)),
        });
        self.set_horizontal_pan(new_pan, new_overflow);
        cx.notify();
    }

    fn fit_page(&mut self, window: &Window, cx: &mut Context<Self>) {
        let (width, height) = self.dimensions[self.page - 1];
        let available_height =
            (f32::from(self.page_list.viewport_bounds().size.height) - 2. * PAGE_PADDING).max(1.);
        let scale = (self.available_width(window) / width).min(available_height / height);
        self.change_zoom(Some(scale.min(MAX_ZOOM)), window, cx);
    }

    fn save_preferences(&mut self, cx: &mut App) {
        let dark = gpui_component::Theme::global(cx).is_dark();
        if let Err(error) = crate::preferences::Preferences::update(cx, |settings| {
            settings.theme = if dark {
                cinnabar_core::settings::Theme::Dark
            } else {
                cinnabar_core::settings::Theme::Light
            };
            settings.sidebar_open = self.sidebar_open;
            settings.assistant_open = self.assistant_open;
            settings.zoom = self.zoom;
            settings.highlight_color = self.preferred_highlight;
        }) {
            self.error = Some(error);
        }
    }

    fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        controls::toggle_theme(window, cx);
        self.save_preferences(cx);
        cx.notify();
    }

    fn toggle_sidebar(&mut self, window: &Window, cx: &mut Context<Self>) {
        let mut top = self.page_list.logical_scroll_top();
        let before = self.available_width(window);
        self.sidebar_open = !self.sidebar_open;
        if self.zoom.is_none() && self.available_width(window) != before {
            top.offset_in_item *= self.available_width(window) / before;
            self.page_list.reset(self.document.page_count);
            self.page_list.scroll_to(top);
        }
        self.save_preferences(cx);
        cx.notify();
    }

    fn zoom_by(&mut self, delta: f32, minimum: f32, window: &Window, cx: &mut Context<Self>) {
        let width = self.dimensions[self.page - 1].0;
        let fit = self.available_width(window) / width;
        let current = self.zoom.unwrap_or(fit);
        let next = (current + delta).clamp(minimum, MAX_ZOOM);
        self.change_zoom(Some(next), window, cx);
    }

    fn available_width(&self, window: &Window) -> f32 {
        (f32::from(window.viewport_size().width) - self.panel_widths(window) - 2. * PAGE_PADDING)
            .max(1.)
    }

    fn canvas_width(&self, available: f32, zoom: Option<f32>) -> f32 {
        let viewport_width = available + 2. * PAGE_PADDING;
        let strip = zoom.map_or(available, |z| (self.widest_page * z).max(available));
        // Match the React canvas gutter on each side of the centered page stack.
        strip + 2. * PAGE_PADDING + 1.2 * viewport_width
    }

    fn set_horizontal_pan(&mut self, pan: f32, overflow: f32) {
        self.horizontal_overflow = Some(overflow);
        self.horizontal_scroll.set_offset(point(
            px((pan - overflow * 0.5).clamp(-overflow, 0.)),
            px(0.),
        ));
    }

    fn sync_horizontal_canvas(&mut self, overflow: f32) {
        if self.horizontal_overflow != Some(overflow) {
            let pan = self.horizontal_overflow.map_or(0., |before| {
                f32::from(self.horizontal_scroll.offset().x) + before * 0.5
            });
            self.set_horizontal_pan(pan, overflow);
        }
    }

    fn pan_cursor(&self, window: &Window) -> Option<CursorStyle> {
        if self.pan_drag.is_some() {
            Some(CursorStyle::ClosedHand)
        } else if self.pan_space_held && self.focus.is_focused(window) {
            Some(CursorStyle::OpenHand)
        } else {
            None
        }
    }

    fn start_pan(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.pan_drag.is_some() {
            return;
        }
        self.focus.focus(window);
        self.cancel_annotation_drag();
        self.pan_drag = Some(PanDrag {
            button: event.button,
            position: event.position,
        });
        cx.notify();
    }

    fn pan_to(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = &mut self.pan_drag else {
            return;
        };
        if event.pressed_button != Some(drag.button) {
            self.pan_drag = None;
            cx.notify();
            return;
        }
        let delta = event.position - drag.position;
        drag.position = event.position;
        let scroll = &self.horizontal_scroll;
        let x = (scroll.offset().x + delta.x).clamp(-scroll.max_offset().width, px(0.));
        scroll.set_offset(point(x, px(0.)));

        if !delta.y.is_zero() {
            let top = -self.page_list.scroll_px_offset_for_scrollbar().y;
            self.page_list
                .set_offset_from_scrollbar(point(px(0.), -(top - delta.y).max(px(0.))));
            let page =
                (self.page_list.logical_scroll_top().item_ix + 1).min(self.document.page_count);
            if page != self.page {
                self.set_current_page(page, window, cx);
            }
        }
        cx.notify();
    }

    fn request_render(
        &mut self,
        page: usize,
        pixel_width: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.render_clock += 1;
        if !self.renders.contains_key(&page)
            && self.renders.len() >= MAX_CACHED_PAGES
            && let Some(oldest) = self
                .renders
                .iter()
                .min_by_key(|(_, render)| render.last_used)
                .map(|(&page, _)| page)
            && let Some(render) = self.renders.remove(&oldest)
        {
            for image in render
                .image
                .into_iter()
                .chain(render.composited.map(|page| page.image))
            {
                let _ = window.drop_image(image);
            }
        }
        let render = self.renders.entry(page).or_insert(PageRender {
            pixel_width: 0,
            last_used: 0,
            image: None,
            composited: None,
            error: None,
            task: None,
        });
        render.last_used = self.render_clock;
        if render.pixel_width == pixel_width {
            return;
        }
        render.pixel_width = pixel_width;
        render.error = None;
        let path = self.path.clone();
        let filter = self.reading_filter;
        let generation = self.render_generation;
        let work = cx.background_executor().spawn(async move {
            let mut frame = Document::render_file(&path, page, pixel_width)?;
            pdf::apply_reading_filter(frame.buffer_mut().as_mut(), filter)?;
            Ok::<_, String>(frame)
        });
        render.task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.render_generation != generation {
                    return;
                }
                let Some(render) = this
                    .renders
                    .get_mut(&page)
                    .filter(|render| render.pixel_width == pixel_width)
                else {
                    return;
                };
                match result {
                    Ok(frame) => {
                        let image = Arc::new(RenderImage::new(vec![frame]));
                        for old in render
                            .image
                            .replace(image)
                            .into_iter()
                            .chain(render.composited.take().map(|page| page.image))
                        {
                            cx.drop_image(old, None);
                        }
                    }
                    Err(error) => render.error = Some(error),
                }
                this.trim_cache(cx);
                cx.notify();
            });
        }));
    }

    fn page_element(
        &mut self,
        page: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (w, h) = self.dimensions[page - 1];
        let available = self.available_width(window);
        let width = self.zoom.map_or(available, |zoom| w * zoom);
        let height = width * (h / w);
        let width_at_display_scale = width * window.scale_factor();
        // Bound each cached page to four million pixels, including portrait pages at high zoom.
        let max_width = (4_000_000. * w / h).sqrt().min(4096.);
        self.request_render(
            page,
            width_at_display_scale.min(max_width).round().max(1.) as u32,
            window,
            cx,
        );
        let render = &self.renders[&page];
        let status = render
            .error
            .clone()
            .unwrap_or_else(|| "Rendering page…".into());
        let mut overlays = self.highlights.get(&page).cloned().unwrap_or_default();
        let strokes = self.strokes.get(&page).cloned().unwrap_or_default();
        let stroke_previews: Vec<_> = self
            .pending_strokes
            .iter()
            .chain(self.live_stroke.iter())
            .filter(|stroke| stroke.page as usize == page)
            .cloned()
            .collect();
        let mut area_previews: Vec<_> = self
            .pending_area
            .filter(|preview| preview.page == page)
            .into_iter()
            .collect();
        if let Some(prompt) = &self.region_prompt {
            let (target_page, rect) = prompt.read(cx).selection();
            if target_page == page {
                area_previews.push(annotations::AreaPreview {
                    page,
                    rect,
                    color: 0x8b5cf614,
                });
            }
        }
        if matches!(self.dock_selection.index, 5 | 6)
            && self
                .drag_start
                .is_some_and(|(drag_page, _)| drag_page == page)
        {
            area_previews.extend(self.live_selection.iter().map(|&rect| {
                annotations::AreaPreview {
                    page,
                    rect,
                    color: if self.dock_selection.index == 6 {
                        0x8b5cf620
                    } else {
                        0x3b82f620
                    },
                }
            }));
        }
        if self
            .drag_start
            .is_some_and(|(drag_page, _)| drag_page == page)
            && let Some(color) = self.highlight_color
            && !self.live_selection.is_empty()
        {
            if self.dock_selection.index == 3 {
                area_previews.extend(
                    self.live_selection
                        .iter()
                        .map(|&rect| annotations::AreaPreview { page, rect, color }),
                );
            } else {
                overlays.push((self.live_selection.clone(), color));
            }
        }
        let render = self
            .renders
            .get_mut(&page)
            .expect("page render was requested");
        if render
            .composited
            .as_ref()
            .is_some_and(|frame| frame.highlights != overlays || frame.strokes != strokes)
            && let Some(old) = render.composited.take()
        {
            let _ = window.drop_image(old.image);
        }
        if (!overlays.is_empty() || !strokes.is_empty())
            && render.composited.is_none()
            && let Some(base) = &render.image
            && let Some(bytes) = base.as_bytes(0)
        {
            let size = base.size(0);
            let inverted = matches!(
                self.reading_filter.theme,
                pdf::ReadingTheme::Invert
                    | pdf::ReadingTheme::Oled
                    | pdf::ReadingTheme::Nord
                    | pdf::ReadingTheme::Matrix
            );
            let blend = if inverted {
                pdf::screen_highlights
            } else {
                pdf::multiply_highlights
            };
            render.composited = blend(
                bytes.to_vec(),
                size.width.into(),
                size.height.into(),
                &overlays,
            )
            .and_then(|frame| {
                if strokes.is_empty() {
                    Some(frame)
                } else {
                    pdf::composite_strokes(
                        frame.into_buffer().into_raw(),
                        size.width.into(),
                        size.height.into(),
                        w,
                        &strokes,
                        inverted,
                    )
                }
            })
            .map(|frame| CompositedPage {
                highlights: overlays,
                strokes,
                image: Arc::new(RenderImage::new(vec![frame])),
            });
        }
        let image = render
            .composited
            .as_ref()
            .map(|frame| frame.image.clone())
            .or_else(|| render.image.clone());
        let image_ready = image.is_some();
        let measured = Rc::new(Cell::new(None));
        let down_bounds = measured.clone();
        let up_bounds = measured.clone();
        let out_bounds = measured.clone();
        let dragging = self
            .drag_start
            .is_some_and(|(drag_page, _)| drag_page == page);
        let moving_reader = cx.weak_entity();
        div()
            .id(("page-row", page))
            .pt(px(PAGE_PADDING))
            .w(px(self.canvas_width(available, self.zoom)))
            .flex()
            .justify_center()
            .child(
                div()
                    .id(("pdf-page", page))
                    .debug_selector(move || format!("pdf-page-{page}"))
                    .w(px(width))
                    .h(px(height))
                    .relative()
                    .flex_none()
                    .overflow_hidden()
                    .bg(rgb(0xffffff))
                    .cursor(CursorStyle::Arrow)
                    .shadow(view::paper_shadows())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            if this.pan_space_held && this.focus.is_focused(window) {
                                this.start_pan(event, window, cx);
                            } else {
                                this.focus.focus(window);
                                if image_ready && let Some(bounds) = down_bounds.get() {
                                    if this.dock_selection.index == 9 {
                                        this.start_erasing(page, bounds, event.position, cx);
                                        cx.stop_propagation();
                                        return;
                                    }
                                    if this.highlight_color.is_none()
                                        && !matches!(this.dock_selection.index, 5 | 6)
                                    {
                                        return;
                                    }
                                    if this.file_task.is_some()
                                        && !matches!(this.dock_selection.index, 5 | 6)
                                    {
                                        return;
                                    }
                                    let start = Self::page_point(bounds, event.position);
                                    this.drag_start = Some((page, start));
                                    this.live_selection.clear();
                                    this.live_stroke = drawing::new_stroke(
                                        page,
                                        this.dock_selection.index,
                                        this.preferred_highlight,
                                        start,
                                    );
                                    cx.notify();
                                }
                            }
                            cx.stop_propagation();
                        }),
                    )
                    .when(
                        image.is_some()
                            && (self.highlight_color.is_some()
                                || matches!(self.dock_selection.index, 5 | 6 | 9)),
                        |el| {
                            el.cursor(if matches!(self.dock_selection.index, 2..=6 | 9) {
                                CursorStyle::Crosshair
                            } else {
                                CursorStyle::IBeam
                            })
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(move |this, event: &MouseUpEvent, window, cx| {
                                    if let Some(bounds) = up_bounds.get() {
                                        this.finish_selection(
                                            page,
                                            bounds,
                                            event.position,
                                            window,
                                            cx,
                                        );
                                    }
                                }),
                            )
                            .on_mouse_up_out(
                                MouseButton::Left,
                                cx.listener(move |this, event: &MouseUpEvent, window, cx| {
                                    if let Some(bounds) = out_bounds.get() {
                                        this.finish_selection(
                                            page,
                                            bounds,
                                            event.position,
                                            window,
                                            cx,
                                        );
                                    }
                                }),
                            )
                        },
                    )
                    .when_some(self.pan_cursor(window), |el, cursor| el.cursor(cursor))
                    .when(image.is_none(), |el| {
                        el.child(div().p_6().text_color(rgb(0x555555)).child(status))
                    })
                    .when_some(image, |el, image| {
                        el.child(img(image).size_full().object_fit(ObjectFit::Fill))
                    })
                    .child(
                        canvas(
                            move |bounds, _, _| measured.set(Some(bounds)),
                            move |bounds, _, window, _| {
                                for preview in area_previews {
                                    window.paint_quad(preview.quad(bounds));
                                }
                                for stroke in stroke_previews {
                                    drawing::paint_preview(&stroke, bounds, w, window);
                                }
                                if dragging {
                                    window.on_mouse_event(
                                        move |event: &MouseMoveEvent, phase, _, cx| {
                                            if phase != DispatchPhase::Capture {
                                                return;
                                            }
                                            let _ = moving_reader.update(cx, |this, cx| {
                                                if this
                                                    .drag_start
                                                    .is_some_and(|(drag_page, _)| drag_page == page)
                                                {
                                                    if event.dragging() {
                                                        this.update_live_selection(
                                                            page,
                                                            bounds,
                                                            event.position,
                                                        );
                                                    } else {
                                                        this.cancel_annotation_drag();
                                                    }
                                                    cx.notify();
                                                }
                                            });
                                        },
                                    );
                                }
                            },
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                    ),
            )
            .into_any_element()
    }
}

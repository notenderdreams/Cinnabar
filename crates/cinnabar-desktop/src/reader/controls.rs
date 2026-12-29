//! Native GPUI counterparts of OV1's Button, Toolbar and ToolStrip widgets.
use super::*;

use gpui_component::{Theme, ThemeMode};

pub struct Palette {
    pub surface: u32,
    pub dock: u32,
    pub dock_border: u32,
    pub canvas: u32,
    pub line: u32,
    pub ink: u32,
    pub bright: u32,
    pub active: u32,
    pub dim: u32,
    pub recessed: u32,
    pub pick: u32,
    pub panel_box: u32,
    pub row_hover: u32,
    pub row_selected: u32,
    pub hover: u32,
    pub button: u32,
    pub pressed: u32,
    pub header: u32,
    pub faint: u32,
    pub bevel: u32,
    pub step_hover: u32,
    pub floating_shadow: u32,
    pub raised_shadow: u32,
    pub chip: (u32, u32),
}

static DARK: Palette = Palette {
    surface: 0x2b2b2b,
    dock: 0x242424,
    dock_border: 0x161616,
    canvas: 0x333333,
    line: 0x161616,
    ink: 0xaaaaaa,
    bright: 0xc9c9c9,
    active: 0xfdfdff,
    dim: 0x8a8a8a,
    recessed: 0x1c1c1c,
    pick: 0xa9b0f2,
    panel_box: 0x3d3d3d,
    row_hover: 0x353535,
    row_selected: 0x212121,
    hover: 0x474747,
    button: 0x404040,
    pressed: 0x373737,
    header: 0x19191a,
    faint: 0x626262,
    bevel: 0x363636ff,
    step_hover: 0xffffff0f,
    floating_shadow: 0x00000073,
    raised_shadow: 0x00000080,
    chip: (0x4d4d4dff, 0x404040ff),
};

static LIGHT: Palette = Palette {
    surface: 0xf4f4f5,
    dock: 0xe9eaee,
    dock_border: 0xc9cbd2,
    canvas: 0xdedfe3,
    line: 0xc5c6cd,
    ink: 0x494b56,
    bright: 0x30323c,
    active: 0x171822,
    dim: 0x636571,
    recessed: 0xe1e2e7,
    pick: 0x41498e,
    panel_box: 0xe6e7ed,
    row_hover: 0xe9eaf0,
    row_selected: 0xdcdff5,
    hover: 0xdcdde4,
    button: 0xd0d2dd,
    pressed: 0xc8cad5,
    header: 0xffffff,
    faint: 0x9295a0,
    bevel: 0xffffffef,
    step_hover: 0x0000000f,
    floating_shadow: 0x00000035,
    raised_shadow: 0x00000038,
    chip: (0xffffffff, 0xf7f7fbff),
};

pub fn palette(cx: &App) -> &'static Palette {
    if Theme::global(cx).is_dark() {
        &DARK
    } else {
        &LIGHT
    }
}

pub fn toggle_theme(window: &mut Window, cx: &mut App) {
    let mode = if Theme::global(cx).is_dark() {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    };
    change_theme(mode, Some(window), cx);
}

pub fn change_theme(mode: ThemeMode, window: Option<&mut Window>, cx: &mut App) {
    Theme::change(mode, window, cx);
    apply_widget_theme(Theme::global_mut(cx));
}

fn apply_widget_theme(theme: &mut Theme) {
    let ui = if theme.is_dark() { &DARK } else { &LIGHT };
    theme.font_family = crate::ui::font_family().into();
    theme.font_size = px(12.);
    theme.radius = px(6.);
    theme.background = rgb(ui.surface).into();
    theme.foreground = rgb(ui.bright).into();
    theme.muted = rgb(ui.recessed).into();
    theme.muted_foreground = rgb(ui.dim).into();
    theme.border = rgb(ui.line).into();
    theme.input = rgb(ui.button).into();
    theme.ring = rgb(ui.pick).into();
    theme.caret = rgb(ui.pick).into();
    theme.selection = rgba((ui.pick << 8) | 0x40).into();
    theme.primary = rgb(0x666da6).into();
    theme.primary_hover = rgb(0x747ab2).into();
    theme.primary_active = rgb(0x545a99).into();
    theme.primary_foreground = rgb(ON_ACCENT).into();
    theme.secondary = rgb(ui.button).into();
    theme.secondary_hover = rgb(ui.hover).into();
    theme.secondary_active = rgb(ui.pressed).into();
    theme.secondary_foreground = rgb(ui.bright).into();
    theme.accent = rgb(ui.row_selected).into();
    theme.accent_foreground = rgb(ui.active).into();
    theme.popover = rgb(ui.surface).into();
    theme.popover_foreground = rgb(ui.bright).into();
    theme.slider_bar = rgb(ui.pick).into();
    theme.slider_thumb = rgb(ui.bright).into();
    theme.scrollbar = rgb(ui.surface).into();
    theme.scrollbar_thumb = rgb(ui.button).into();
    theme.scrollbar_thumb_hover = rgb(ui.hover).into();
    theme.title_bar = rgb(ui.surface).into();
    theme.title_bar_border = rgb(ui.line).into();
}

pub(super) const ON_ACCENT: u32 = 0xfdfdff;
const GLIDE: Duration = Duration::from_millis(200);

pub fn shadow(color: u32, y: f32, blur: f32, spread: f32) -> BoxShadow {
    BoxShadow {
        color: rgba(color).into(),
        offset: point(px(0.), px(y)),
        blur_radius: px(blur),
        spread_radius: px(spread),
    }
}

fn vertical(top: u32, bottom: u32) -> Background {
    linear_gradient(
        180.,
        linear_color_stop(rgba(top), 0.),
        linear_color_stop(rgba(bottom), 1.),
    )
}

#[derive(Default)]
pub struct Selection {
    pub index: usize,
    from: f32,
    started: Option<Instant>,
    revision: usize,
}

impl Selection {
    pub fn new(index: usize) -> Self {
        Self {
            index,
            from: index as f32,
            ..Default::default()
        }
    }
    fn position_at(&self, now: Instant) -> f32 {
        let to = self.index as f32;
        self.started.map_or(to, |started| {
            let t = (now.saturating_duration_since(started).as_secs_f32() / GLIDE.as_secs_f32())
                .min(1.);
            self.from + (to - self.from) * ease_out(t)
        })
    }

    pub fn select(&mut self, index: usize) {
        self.select_at(index, Instant::now());
    }

    fn select_at(&mut self, index: usize, now: Instant) {
        if self.index != index {
            self.from = self.position_at(now);
            self.index = index;
            self.started = Some(now);
            self.revision = self.revision.wrapping_add(1);
        }
    }
}

// CSS cubic-bezier(0, 0, 0.2, 1), solving x(t) for its time parameter.
fn ease_out(progress: f32) -> f32 {
    cubic_ease_out(progress, 0., 0., 0.2)
}

pub(super) fn cubic_ease_out(progress: f32, x1: f32, y1: f32, x2: f32) -> f32 {
    if progress <= 0. {
        return 0.;
    }
    if progress >= 1. {
        return 1.;
    }
    let (mut low, mut high) = (0_f32, 1_f32);
    for _ in 0..16 {
        let t = (low + high) * 0.5;
        let x = 3. * x1 * (1. - t).powi(2) * t + 3. * x2 * (1. - t) * t * t + t.powi(3);
        if x < progress {
            low = t;
        } else {
            high = t;
        }
    }
    let t = (low + high) * 0.5;
    3. * y1 * (1. - t).powi(2) * t + t * t * (3. - 2. * t)
}

pub fn icon(name: &'static str, size: f32, color: u32) -> Svg {
    svg()
        .path(format!("cinnabar/{name}"))
        .size(px(size))
        .flex_shrink_0()
        .text_color(rgb(color))
}

pub struct Tip(pub &'static str);
impl Render for Tip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = palette(cx);
        div()
            .m(px(8.))
            .px(px(8.))
            .py(px(4.))
            .rounded(px(2.))
            .bg(rgb(ui.header))
            .border_1()
            .border_color(rgb(ui.button))
            .shadow(vec![shadow(ui.raised_shadow, 4., 12., 0.)])
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(rgb(ui.bright))
            .child(self.0)
    }
}

fn square(label: &'static str, size: f32) -> Stateful<Div> {
    div()
        .id(label)
        .debug_selector(|| label.to_owned())
        .group(label)
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .tooltip(move |_, cx| cx.new(|_| Tip(label)).into())
}

impl Palette {
    pub fn button(&self, label: &'static str, glyph: &'static str, size: f32) -> Stateful<Div> {
        square(label, size)
            .rounded(px(6.))
            .hover(|s| s.bg(rgb(self.hover)))
            .active(|s| s.bg(rgb(self.button)))
            .child(
                icon(glyph, 14., self.ink).group_hover(label, |s| s.text_color(rgb(self.active))),
            )
    }

    pub fn unavailable(
        &self,
        label: &'static str,
        glyph: &'static str,
        size: f32,
    ) -> Stateful<Div> {
        square(label, size)
            .cursor_default()
            .opacity(0.35)
            .child(icon(glyph, 14., self.ink))
    }

    pub fn separator(&self) -> Div {
        div()
            .flex_none()
            .w(px(1.))
            .h(px(20.))
            .mx(px(6.))
            .bg(rgb(self.line))
            .shadow(vec![BoxShadow {
                offset: point(px(1.), px(0.)),
                ..shadow(self.bevel, 0., 0., 0.)
            }])
    }

    pub fn divider(&self) -> Div {
        div()
            .flex_none()
            .w(px(1.))
            .h(px(14.))
            .mx(px(4.))
            .bg(rgb(self.button))
    }

    pub fn track(&self) -> Div {
        div()
            .flex_none()
            .flex()
            .items_center()
            .h(px(28.))
            .p(px(2.))
            .rounded(px(6.))
            .bg(rgb(self.recessed))
    }

    pub fn primary(&self, label: &'static str, glyph: &'static str) -> Stateful<Div> {
        div()
            .id(label)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .px(px(12.))
            .h(px(28.))
            .rounded(px(6.))
            .bg(vertical(0x747ab2ff, 0x505691ff))
            .shadow(vec![shadow(0x0000004d, 1., 1., 0.)])
            .text_color(rgb(ON_ACCENT))
            .font_weight(FontWeight::MEDIUM)
            .cursor_pointer()
            .hover(|s| s.bg(vertical(0x7e85bcff, 0x5b62a0ff)))
            .active(|s| s.bg(rgb(0x545a99)).shadow_none())
            .child(icon(glyph, 12., ON_ACCENT))
            .child(label)
    }

    pub fn step(&self, label: &'static str) -> Stateful<Div> {
        square(label, 24.)
            .rounded(px(4.))
            .text_color(rgb(self.bright))
            .font_weight(FontWeight::MEDIUM)
            .hover(|s| s.bg(rgba(self.step_hover)).text_color(rgb(self.active)))
            .active(|s| s.bg(rgb(self.pressed)))
    }

    pub fn zoom_stepper(&self, percent: f32, cx: &Context<Reader>) -> Div {
        self.track()
            .gap(px(2.))
            .child(
                self.step("Zoom Out")
                    .child(
                        icon("Minus", 12., self.dim)
                            .group_hover("Zoom Out", |s| s.text_color(rgb(self.active))),
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.zoom_by(-super::ZOOM_STEP, 0.4, window, cx)
                    })),
            )
            .child(
                self.step(
                    "Double-click to reset; Cmd/Ctrl-click to fit page; add Shift to fit width",
                )
                .w(px(48.))
                .child(format!("{:.0}%", percent * 100.))
                .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                    let modifiers = event.modifiers();
                    if modifiers.platform || modifiers.control {
                        if modifiers.shift {
                            this.change_zoom(None, window, cx);
                        } else {
                            this.fit_page(window, cx);
                        }
                    } else if event.click_count() == 2 {
                        this.change_zoom(Some(1.), window, cx);
                    }
                })),
            )
            .child(
                self.step("Zoom In")
                    .child(
                        icon("Plus", 12., self.dim)
                            .group_hover("Zoom In", |s| s.text_color(rgb(self.active))),
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.zoom_by(super::ZOOM_STEP, 0.4, window, cx)
                    })),
            )
    }
}
#[derive(Clone, Copy)]
pub enum Strip {
    Panel,
    Layout,
    Tools { available: f32 },
}

impl Strip {
    fn selection(self, reader: &Reader) -> &Selection {
        match self {
            Self::Panel => &reader.panel_selection,
            Self::Layout => &reader.layout_selection,
            Self::Tools { .. } => &reader.dock_selection,
        }
    }

    pub fn render(
        self,
        reader: &Reader,
        items: &[(&'static str, &'static str)],
        cx: &mut Context<Reader>,
    ) -> Stateful<Div> {
        let ui = palette(cx);
        let selection = self.selection(reader);
        let tools = matches!(self, Self::Tools { .. });
        let inset = if tools { 4. } else { 2. };
        let dock_border_width = if Theme::global(cx).is_dark() { 1. } else { 2. };
        let (side, gap) = match self {
            Self::Panel | Self::Layout => (28., 0.),
            Self::Tools { available } => {
                // Reserve the color control, the divider, and six pixels of clearance on each side.
                let buttons = items.len() as f32 + 1.;
                let room = available - 2. * (inset + dock_border_width + 6.) - 9.;
                let gap = if room >= buttons * 35. { 3. } else { 2. };
                let side = (room / buttons - gap).floor().clamp(28., 32.);
                (side, gap)
            }
        };
        let glyph_size = if tools { (side * 0.56).round() } else { 16. };
        let radius = if tools { 8. } else { 5. };
        // Animate in item units so a resize also realigns a moving selection.
        let pitch = side + gap;
        let from = selection.from * pitch;
        let to = selection.index as f32 * pitch;
        let indicator = div()
            .absolute()
            .top(px(inset))
            .left(px(inset))
            .size(px(side))
            .rounded(px(radius))
            .when(tools, |el| {
                el.bg(vertical(0x777db9ff, 0x535996ff))
                    .border_1()
                    .border_color(rgba(0x00000029))
                    .shadow(vec![shadow(0x00000040, 1., 3., 0.)])
            })
            .when(!tools, |el| {
                el.bg(vertical(ui.chip.0, ui.chip.1)).shadow(vec![shadow(
                    ui.raised_shadow,
                    1.,
                    2.,
                    0.,
                )])
            });
        let indicator = if let Some(started) = selection.started
            && started.elapsed() < GLIDE
        {
            indicator
                .with_animation(
                    ("glide", selection.revision),
                    Animation::new(GLIDE),
                    move |el, _| {
                        let progress =
                            (started.elapsed().as_secs_f32() / GLIDE.as_secs_f32()).min(1.);
                        el.left(px(inset + from + (to - from) * ease_out(progress)))
                    },
                )
                .into_any_element()
        } else {
            indicator.left(px(inset + to)).into_any_element()
        };
        let strip = if tools {
            div()
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.pan_drag = None;
                        this.pan_space_held = false;
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .flex()
                .items_center()
                .gap(px(gap))
                .p(px(inset))
                .rounded(px(12.))
                .bg(rgb(ui.dock))
                .border(px(dock_border_width))
                .border_color(rgb(ui.dock_border))
                .shadow(vec![shadow(ui.floating_shadow, 6., 18., 0.)])
        } else {
            ui.track().h(px(side + 2. * inset))
        };
        strip
            .relative()
            .id(match self {
                Self::Tools { .. } => "tools",
                Self::Layout => "layout",
                Self::Panel => "tabs",
            })
            .child(indicator)
            .children(
                items
                    .iter()
                    .copied()
                    .enumerate()
                    .map(|(index, (label, glyph))| {
                        let selected = selection.index == index;
                        let available = match self {
                            Self::Panel | Self::Layout => index == 0,
                            Self::Tools { .. } => matches!(index, 0..=6 | 9),
                        };
                        let color = if selected && tools {
                            ON_ACCENT
                        } else if selected {
                            ui.active
                        } else if tools {
                            ui.ink
                        } else {
                            ui.dim
                        };
                        let (glyph, size) = if tools && selected {
                            crate::ui::icons::selected_tool(glyph, glyph_size)
                        } else {
                            (glyph, glyph_size)
                        };
                        square(label, side)
                            .relative()
                            .rounded(px(radius))
                            .when(available && !selected, |el| {
                                el.hover(|s| s.bg(rgb(ui.hover)))
                            })
                            .when(!available, |button| button.opacity(0.35).cursor_default())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if !available {
                                    return;
                                }
                                if matches!(self, Self::Tools { .. }) {
                                    this.select_tool(index, window, cx);
                                    return;
                                }
                                let state = match self {
                                    Self::Panel => &mut this.panel_selection,
                                    Self::Layout => &mut this.layout_selection,
                                    Self::Tools { .. } => &mut this.dock_selection,
                                };
                                state.select(index);
                                cx.notify();
                            }))
                            .child(icon(glyph, size, color).group_hover(label, |s| {
                                s.text_color(rgb(if !available {
                                    color
                                } else if selected && tools {
                                    ON_ACCENT
                                } else {
                                    ui.active
                                }))
                            }))
                    }),
            )
            .when(tools, |el| {
                el.child(ui.divider().h(px(20.))).child(
                    div()
                        .size(px(side))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            ColorPicker::new(&reader.color_picker)
                                .with_size(px(side * 0.75))
                                .w(px(side))
                                .h(px(side))
                                .justify_center()
                                .icon(
                                    gpui_component::Icon::empty()
                                        .path("cinnabar/Palette")
                                        .text_color(
                                            reader
                                                .color_picker
                                                .read(cx)
                                                .value()
                                                .unwrap_or_else(|| rgb(0xffda42).into()),
                                        ),
                                ),
                        ),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{DARK, GLIDE, LIGHT, Selection, apply_widget_theme, ease_out};
    use gpui::{px, rgb};
    use gpui_component::{Theme, ThemeMode};
    use std::time::Instant;

    #[test]
    fn restored_selection_does_not_animate_from_the_first_item() {
        let selection = Selection::new(4);
        assert_eq!(selection.position_at(Instant::now()), 4.);
        assert_eq!(selection.from, 4.);
        assert!(selection.started.is_none());
    }

    #[test]
    fn interrupted_selection_continues_from_its_current_position() {
        let now = Instant::now();
        let mut selection = Selection::new(0);
        selection.select_at(3, now);
        let halfway = now + GLIDE / 2;
        let position = selection.position_at(halfway);
        assert!(position > 0. && position < 3.);
        selection.select_at(1, halfway);
        assert_eq!(selection.position_at(halfway), position);
        assert_eq!(selection.position_at(halfway + GLIDE), 1.);
        assert_eq!(selection.revision, 2);
        selection.select_at(1, halfway + GLIDE);
        assert_eq!(selection.revision, 2);
    }

    #[test]
    fn selection_easing_is_monotonic_and_bounded() {
        let mut previous = 0.;
        for step in 0..=100 {
            let value = ease_out(step as f32 / 100.);
            assert!((previous..=1.).contains(&value));
            previous = value;
        }
        assert_eq!(ease_out(0.), 0.);
        assert_eq!(ease_out(1.), 1.);
    }

    #[test]
    fn widget_theme_matches_reader_chrome_in_both_modes() {
        for (mode, ui) in [(ThemeMode::Dark, &DARK), (ThemeMode::Light, &LIGHT)] {
            let mut theme = Theme {
                mode,
                ..Theme::default()
            };
            apply_widget_theme(&mut theme);
            assert_eq!(theme.font_size, px(12.));
            assert_eq!(theme.radius, px(6.));
            assert_eq!(theme.popover, rgb(ui.surface).into());
            assert_eq!(theme.foreground, rgb(ui.bright).into());
            assert_eq!(theme.slider_bar, rgb(ui.pick).into());
            assert_eq!(theme.input, rgb(ui.button).into());
        }
    }
}

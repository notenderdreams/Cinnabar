use super::*;
use cinnabar_core::settings::{NativeSettings, ReadingTheme};
use gpui_component::{
    Selectable,
    button::{Button, ButtonVariants},
    popover::Popover,
    slider::{Slider, SliderEvent, SliderState, SliderValue},
};

pub(super) struct DisplayControls {
    sliders: [Entity<SliderState>; 3],
    _subscriptions: Vec<Subscription>,
    task: Option<Task<()>>,
}

impl DisplayControls {
    pub fn new(settings: &NativeSettings, window: &mut Window, cx: &mut Context<Reader>) -> Self {
        let values = [settings.brightness, settings.contrast, settings.grayscale];
        let sliders = std::array::from_fn(|index| {
            cx.new(|_| {
                SliderState::new()
                    .min(if index < 2 { 50. } else { 0. })
                    .max(if index < 2 { 150. } else { 100. })
                    .step(1.)
                    .default_value(values[index] as f32)
            })
        });
        let subscriptions = sliders
            .iter()
            .enumerate()
            .map(|(index, slider)| {
                cx.subscribe_in(
                    slider,
                    window,
                    move |this, _, event: &SliderEvent, window, cx| {
                        let SliderEvent::Change(SliderValue::Single(value)) = event else {
                            return;
                        };
                        let settings =
                            &mut cx.global_mut::<crate::preferences::Preferences>().current;
                        let value = value.round() as u16;
                        match index {
                            0 => settings.brightness = value,
                            1 => settings.contrast = value,
                            _ => settings.grayscale = value,
                        }
                        this.display.task = Some(cx.spawn_in(window, async move |this, cx| {
                            cx.background_executor()
                                .timer(Duration::from_millis(150))
                                .await;
                            let _ = this
                                .update_in(cx, |this, window, cx| this.apply_display(window, cx));
                        }));
                        cx.notify();
                    },
                )
            })
            .collect();
        Self {
            sliders,
            _subscriptions: subscriptions,
            task: None,
        }
    }
}

pub(super) fn reading_filter(settings: &NativeSettings) -> pdf::ReadingFilter {
    pdf::ReadingFilter {
        theme: match settings.reading_theme {
            ReadingTheme::Default => pdf::ReadingTheme::Default,
            ReadingTheme::Invert => pdf::ReadingTheme::Invert,
            ReadingTheme::Oled => pdf::ReadingTheme::Oled,
            ReadingTheme::Sepia => pdf::ReadingTheme::Sepia,
            ReadingTheme::Nord => pdf::ReadingTheme::Nord,
            ReadingTheme::Matrix => pdf::ReadingTheme::Matrix,
        },
        brightness: settings.brightness,
        contrast: settings.contrast,
        grayscale: settings.grayscale,
    }
}

impl Reader {
    pub(super) fn display_button(&self, cx: &mut Context<Self>) -> Popover {
        let reader = cx.entity().downgrade();
        let focus = self.focus.clone();
        let ui = controls::palette(cx);
        Popover::new("display-filters")
            .anchor(Corner::TopRight)
            .on_open_change(move |open, window, _| {
                if !open {
                    focus.focus(window);
                }
            })
            .trigger(
                Button::new("Display Filters")
                    .ghost()
                    .xsmall()
                    .w(px(28.))
                    .h(px(28.))
                    .tooltip("Display Filters")
                    .child(controls::icon("SlidersHorizontal", 14., ui.ink)),
            )
            .content(move |_, window, cx| {
                reader
                    .update(cx, |this, cx| this.display_content(window, cx))
                    .unwrap_or_else(|_| div())
            })
    }

    fn display_content(&self, _: &mut Window, cx: &mut Context<Self>) -> Div {
        let ui = controls::palette(cx);
        let settings = &cx.global::<crate::preferences::Preferences>().current;
        let active = settings.reading_theme;
        let values = [settings.brightness, settings.contrast, settings.grayscale];
        let themes = [
            ("Original", ReadingTheme::Default),
            ("Invert", ReadingTheme::Invert),
            ("OLED", ReadingTheme::Oled),
            ("Sepia", ReadingTheme::Sepia),
            ("Nord", ReadingTheme::Nord),
            ("Matrix", ReadingTheme::Matrix),
        ];
        div()
            .w(px(280.))
            .p_3()
            .flex()
            .flex_col()
            .gap_3()
            .bg(rgb(ui.surface))
            .text_color(rgb(ui.bright))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .children(
                        themes
                            .into_iter()
                            .enumerate()
                            .map(|(index, (label, theme))| {
                                Button::new(("reading-theme", index))
                                    .label(label)
                                    .xsmall()
                                    .selected(active == theme)
                                    .when(active == theme, |button| button.bg(rgb(ui.row_selected)))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.global_mut::<crate::preferences::Preferences>()
                                            .current
                                            .reading_theme = theme;
                                        this.apply_display(window, cx);
                                    }))
                            }),
                    ),
            )
            .children(
                ["Brightness", "Contrast", "Grayscale"]
                    .into_iter()
                    .enumerate()
                    .map(|(index, label)| {
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .flex()
                                    .justify_between()
                                    .child(label)
                                    .child(format!("{}%", values[index])),
                            )
                            .child(Slider::new(&self.display.sliders[index]))
                    }),
            )
            .child(
                Button::new("reset-reading-filters")
                    .label("Reset")
                    .xsmall()
                    .on_click(cx.listener(|this, _, window, cx| {
                        let settings =
                            &mut cx.global_mut::<crate::preferences::Preferences>().current;
                        settings.brightness = 100;
                        settings.contrast = 100;
                        settings.grayscale = 0;
                        settings.sepia_amount = 0;
                        for (index, value) in [100., 100., 0.].into_iter().enumerate() {
                            this.display.sliders[index]
                                .update(cx, |slider, cx| slider.set_value(value, window, cx));
                        }
                        this.apply_display(window, cx);
                    })),
            )
    }

    fn apply_display(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let filter = reading_filter(&cx.global::<crate::preferences::Preferences>().current);
        if self.reading_filter != filter {
            self.reading_filter = filter;
            self.render_generation = self.render_generation.wrapping_add(1);
            self.release_images(window);
        }
        self.save_preferences(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::reading_filter;
    use cinnabar_core::settings::{NativeSettings, ReadingTheme};

    #[test]
    fn native_preferences_map_to_pdf_only_adjustments() {
        let settings = NativeSettings {
            reading_theme: ReadingTheme::Invert,
            brightness: 80,
            contrast: 120,
            grayscale: 25,
            ..Default::default()
        };
        let filter = reading_filter(&settings);
        assert_eq!(filter.theme, cinnabar_pdf::ReadingTheme::Invert);
        assert_eq!(
            (filter.brightness, filter.contrast, filter.grayscale),
            (80, 120, 25)
        );
        assert_eq!(
            reading_filter(&NativeSettings::default()),
            cinnabar_pdf::ReadingFilter::default()
        );
    }
}

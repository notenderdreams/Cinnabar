use super::controls::*;
use super::*;
use crate::ai::{AiJob, RegionContext};
use gpui_component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
    text::TextView,
};

const ACTION_SIZE: f32 = 26.;

fn action(id: &'static str, content: impl IntoElement) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.to_owned())
        .flex_none()
        .child(content)
}

pub(super) fn prompt_bounds(
    start: (f32, f32),
    end: (f32, f32),
    dimensions: Size<Pixels>,
) -> SelectionBounds {
    let width = (end.0 - start.0).abs();
    let height = (end.1 - start.1).abs();
    if width * f32::from(dimensions.width) > 12. && height * f32::from(dimensions.height) > 12. {
        return SelectionBounds {
            x: start.0.min(end.0),
            y: start.1.min(end.1),
            width,
            height,
        };
    }
    let width = (240. / f32::from(dimensions.width)).min(0.35);
    let height = (140. / f32::from(dimensions.height)).min(0.2);
    SelectionBounds {
        x: (start.0 - width / 2.).clamp(0.01, 0.99 - width),
        y: (start.1 - height / 2.).clamp(0.01, 0.99 - height),
        width,
        height,
    }
}

pub(super) struct RegionPrompt {
    page: usize,
    bounds: SelectionBounds,
    anchor: Point<Pixels>,
    input: Entity<InputState>,
    context: Option<Arc<RegionContext>>,
    preparing: bool,
    turns: Vec<(String, String)>,
    scroll: ScrollHandle,
    error: Option<String>,
    copied: bool,
    job: Option<AiJob>,
    _prepare: Task<()>,
    request: Option<Task<()>>,
    _input_subscription: Subscription,
}

impl Drop for RegionPrompt {
    fn drop(&mut self) {
        if let Some(job) = &self.job {
            job.cancel();
        }
    }
}

impl RegionPrompt {
    fn new(
        path: PathBuf,
        page: usize,
        bounds: SelectionBounds,
        anchor: Point<Pixels>,
        capture: Task<Result<Vec<u8>, String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .multi_line(true)
                .placeholder("Ask about this region…")
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        let subscription = cx.subscribe_in(&input, window, |this, _, event, window, cx| {
            if let InputEvent::PressEnter { secondary: true } = event {
                this.submit(AiJob::new(), window, cx);
            }
            cx.notify();
        });
        let work = cx.background_executor().spawn(async move {
            let mut png = capture.await?;
            let text = Document::open(&path)?
                .page_text(page)?
                .chars()
                .take(12_000)
                .collect();
            let image = image::load_from_memory(&png).map_err(|error| error.to_string())?;
            if image.width() > 1600 || image.height() > 1600 {
                let mut output = std::io::Cursor::new(Vec::new());
                image
                    .thumbnail(1600, 1600)
                    .write_to(&mut output, image::ImageFormat::Png)
                    .map_err(|error| error.to_string())?;
                png = output.into_inner();
            }
            Ok::<_, String>(RegionContext {
                page,
                bounds,
                document_name: path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                png,
                text,
            })
        });
        let prepare = cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.preparing = false;
                match result {
                    Ok(context) => this.context = Some(Arc::new(context)),
                    Err(error) => {
                        this.error = Some(format!("Could not prepare this region: {error}"))
                    }
                }
                cx.notify();
            });
        });
        Self {
            page,
            bounds,
            anchor,
            input,
            context: None,
            preparing: true,
            turns: Vec::new(),
            scroll: ScrollHandle::new(),
            error: None,
            copied: false,
            job: None,
            _prepare: prepare,
            request: None,
            _input_subscription: subscription,
        }
    }

    pub(super) fn selection(&self) -> (usize, SelectionBounds) {
        (self.page, self.bounds)
    }

    pub(super) fn anchor(&self) -> Point<Pixels> {
        self.anchor
    }

    fn submit(&mut self, job: AiJob, window: &Window, cx: &mut Context<Self>) {
        if self.job.is_some() {
            return;
        }
        let question = self.input.read(cx).value().trim().to_string();
        if question.is_empty() || self.context.is_none() {
            return;
        }
        if question.chars().count() > 8_000 {
            self.error = Some("Keep questions under 8,000 characters.".into());
            cx.notify();
            return;
        }
        let context = self.context.as_ref().unwrap().clone();
        let id = job.id.clone();
        self.job = Some(job.clone());
        self.error = None;
        self.copied = false;
        let history = self
            .turns
            .iter()
            .rev()
            .take(3)
            .rev()
            .cloned()
            .collect::<Vec<_>>();
        let submitted = question.clone();
        let work = cx
            .background_executor()
            .spawn(async move { job.run_region(&context, &question, &history) });
        self.request = Some(cx.spawn_in(window, async move |this, cx| {
            let result = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.complete(&id, submitted, result, window, cx)
            });
        }));
        cx.notify();
    }

    fn complete(
        &mut self,
        id: &str,
        question: String,
        result: Result<String, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.job.as_ref().map(|job| job.id.as_str()) != Some(id) {
            return;
        }
        self.job = None;
        match result {
            Ok(answer) => {
                if self.turns.len() == 6 {
                    self.turns.remove(0);
                }
                self.turns.push((question, answer));
                self.input.update(cx, |input, cx| {
                    input.set_value("", window, cx);
                    input.set_placeholder("Ask a follow-up…", window, cx);
                });
                self.scroll.scroll_to_bottom();
            }
            Err(error) => self.error = Some(error),
        }
        cx.notify();
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        if let Some(job) = self.job.take() {
            job.cancel();
            self.error = Some("Explanation stopped. Your question is kept; you can retry.".into());
        }
        cx.notify();
    }
}

impl Render for RegionPrompt {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = palette(cx);
        let running = self.job.is_some();
        let question = self.input.read(cx).value();
        let can_submit = self.context.is_some() && !question.trim().is_empty();
        div()
            .id("region-prompt")
            .debug_selector(|| "region-prompt".to_owned())
            .occlude()
            .w_full()
            .max_h((self.anchor.y + px(44.)).clamp(
                px(156.).min(window.viewport_size().height),
                px(420.).min(window.viewport_size().height),
            ))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(10.))
            .p(px(6.))
            .gap(px(5.))
            .bg(rgb(ui.header))
            .text_color(rgb(ui.bright))
            .border_1()
            .border_color(rgb(ui.line))
            .shadow(vec![shadow(ui.floating_shadow, 4., 18., 0.)])
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(self.conversation(window, cx))
            .child(self.composer(running, can_submit, cx))
    }
}

impl RegionPrompt {
    fn conversation(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let ui = palette(cx);
        let has_turns = !self.turns.is_empty();
        div()
            .min_h_0()
            .flex()
            .flex_col()
            .when(has_turns, |card| {
                card.child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_end()
                        .px(px(9.))
                        .child(action(
                            "copy-region-answer",
                            Button::new("copy-region-answer")
                                .size(px(ACTION_SIZE))
                                .compact()
                                .ghost()
                                .rounded(px(0.))
                                .tooltip(if self.copied { "Copied" } else { "Copy answer" })
                                .child(icon(
                                    "Copy",
                                    14.,
                                    if self.copied { ui.pick } else { ui.bright },
                                ))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some((_, answer)) = this.turns.last() {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            answer.clone(),
                                        ));
                                        this.copied = true;
                                        cx.notify();
                                    }
                                })),
                        )),
                )
                .child(
                    div()
                        .id("region-transcript")
                        .debug_selector(|| "region-transcript".to_owned())
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .px(px(10.))
                        .pt(px(4.))
                        .pb(px(9.))
                        .children(self.turns.iter().enumerate().map(
                            |(index, (question, answer))| {
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.))
                                    .pb(px(10.))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(rgb(ui.pick))
                                            .child(question.clone()),
                                    )
                                    .child(
                                        TextView::markdown(
                                            ("region-answer", index),
                                            answer.clone(),
                                            window,
                                            cx,
                                        )
                                        .selectable(true),
                                    )
                            },
                        )),
                )
            })
            .when(
                !has_turns && self.job.is_none() && self.error.is_none(),
                |card| {
                    card.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(4.))
                            .px(px(3.))
                            .pt(px(2.))
                            .children(
                                [
                                    ("Explain simply", "Explain this in plain language."),
                                    ("Break it down", "Walk me through this step by step."),
                                    (
                                        "Key takeaways",
                                        "What are the key takeaways from this region?",
                                    ),
                                ]
                                .into_iter()
                                .map(|(label, prompt)| {
                                    action(
                                        label,
                                        Button::new(label)
                                            .small()
                                            .ghost()
                                            .outline()
                                            .rounded(px(0.))
                                            .label(label)
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.input.update(cx, |input, cx| {
                                                    input.set_value(prompt, window, cx);
                                                    input.focus(window, cx);
                                                });
                                            })),
                                    )
                                }),
                            ),
                    )
                },
            )
            .when(self.job.is_some() || self.error.is_some(), |card| {
                card.child(
                    div()
                        .flex_none()
                        .px(px(9.))
                        .py(px(3.))
                        .text_color(rgb(ui.dim))
                        .child(self.error.clone().unwrap_or_else(|| {
                            if has_turns {
                                "Thinking…"
                            } else {
                                "Reading this region…"
                            }
                            .into()
                        })),
                )
            })
    }

    fn composer(&self, running: bool, can_submit: bool, cx: &mut Context<Self>) -> Div {
        let ui = palette(cx);
        div()
            .debug_selector(|| "region-composer".to_owned())
            .flex_none()
            .flex()
            .items_center()
            .gap(px(3.))
            .px(px(5.))
            .rounded(px(6.))
            .bg(rgb(ui.surface))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .debug_selector(|| "region-question".to_owned())
                    .child(
                        Input::new(&self.input)
                            .appearance(false)
                            .h(px(64.))
                            .disabled(running),
                    ),
            )
            .child(action(
                "submit-region-prompt",
                Button::new("submit-region-prompt")
                    .primary()
                    .compact()
                    .size(px(ACTION_SIZE))
                    .rounded(px(0.))
                    .disabled(!running && !can_submit)
                    .tooltip(if running {
                        "Stop"
                    } else if self.preparing {
                        "Preparing region…"
                    } else {
                        "Send question"
                    })
                    .child(icon(
                        if running { "Square-fill" } else { "ArrowUp" },
                        14.,
                        ON_ACCENT,
                    ))
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.job.is_some() {
                            this.cancel(cx);
                        } else {
                            this.submit(AiJob::new(), window, cx);
                        }
                    })),
            ))
    }
}

impl Reader {
    pub(super) fn close_region_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(prompt) = self.region_prompt.take() {
            prompt.update(cx, |prompt, cx| prompt.cancel(cx));
        }
        self.focus.focus(window);
        cx.notify();
    }

    pub(super) fn explain_region(
        &mut self,
        page: usize,
        region: SelectionBounds,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let capture = match self.capture_region(page, region, cx) {
            Ok(capture) => capture,
            Err(error) => {
                self.error = Some(format!("Could not explain this region: {error}"));
                cx.notify();
                return;
            }
        };
        self.close_region_prompt(window, cx);
        let prompt = cx.new(|cx| {
            RegionPrompt::new(
                self.path.clone(),
                page,
                region,
                position,
                capture,
                window,
                cx,
            )
        });
        self.region_prompt = Some(prompt);
        cx.notify();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::Reader;
    use crate::ai::{AiJob, fake_codex};
    use gpui::{
        AppContext, ClipboardItem, Focusable, Modifiers, MouseButton, TestAppContext, point, px,
        size,
    };

    #[gpui::test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "requires the external PDFium runtime"
    )]
    fn region_widget_opens_at_cursor_explains_copies_and_cancels_without_panning(
        cx: &mut TestAppContext,
    ) {
        let directory = tempfile::tempdir().unwrap();
        let path = crate::test_support::multipage_pdf(directory.path());
        let original = std::fs::read(&path).unwrap();
        let document = cinnabar_pdf::Document::open(&path).unwrap();
        cx.update(|cx| {
            gpui_component::init(cx);
            cx.set_global(crate::preferences::Preferences::load(
                directory.path().to_path_buf(),
            ));
            super::change_theme(gpui_component::ThemeMode::Dark, None, cx);
            cx.write_to_clipboard(ClipboardItem::new_string("unchanged".into()));
        });
        let mut reader = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| Reader::new(path.clone(), document, window, cx));
            reader = Some(view.clone());
            gpui_component::Root::new(view, window, cx)
        });
        let reader = reader.unwrap();
        cx.simulate_resize(size(px(1024.), px(1400.)));
        cx.run_until_parked();
        let tool = cx.debug_bounds("Explain Region").unwrap().center();
        cx.simulate_click(tool, Modifiers::default());
        cx.update(|_, cx| {
            assert_eq!(reader.read(cx).dock_selection.index, 6);
            assert!(reader.read(cx).pan_drag.is_none());
        });
        let page = cx.debug_bounds("pdf-page-1").unwrap();
        let from = page.origin + point(page.size.width * 0.7, page.size.height * 0.6);
        let to = page.origin + point(page.size.width * 0.2, page.size.height * 0.4);
        let viewport = cx.debug_bounds("reader-viewport").unwrap();
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.update(|_, cx| {
            assert!(
                reader.read(cx).drag_start.is_some(),
                "region drag did not start: page={page:?}, viewport={viewport:?}, from={from:?}, tool={}, image={}, pan={}, error={:?}",
                reader.read(cx).dock_selection.index,
                reader.read(cx).renders.get(&1).unwrap().image.is_some(),
                reader.read(cx).pan_drag.is_some(),
                reader.read(cx).error
            );
        });
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        cx.update(|_, cx| {
            assert!(
                !reader.read(cx).live_selection.is_empty(),
                "region preview did not update"
            )
        });
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        let prompt = cx.update(|window, cx| {
            let reader = reader.read(cx);
            let prompt = reader.region_prompt.clone().unwrap();
            let state = prompt.read(cx);
            assert!(!state.preparing);
            assert!(state.context.is_some(), "{:?}", state.error);
            assert_eq!(state.context.as_ref().unwrap().page, 1);
            assert!(
                state
                    .context
                    .as_ref()
                    .unwrap()
                    .text
                    .contains("Native reader fixture")
            );
            assert!(state.job.is_none());
            assert!(state.input.focus_handle(cx).is_focused(window));
            assert_eq!(reader.dock_selection.index, 0);
            assert!(reader.pan_drag.is_none());
            assert_eq!(
                cx.read_from_clipboard().unwrap().text().as_deref(),
                Some("unchanged")
            );
            prompt
        });
        let widget = cx.debug_bounds("region-prompt").unwrap();
        assert!(
            (widget.left() - to.x - px(8.)).abs() <= px(1.),
            "{widget:?}"
        );
        assert!(
            (widget.bottom() - to.y - px(78.)).abs() <= px(1.),
            "{widget:?}"
        );
        assert!(widget.size.height < px(126.), "{widget:?}");
        let composer = cx.debug_bounds("region-composer").unwrap();
        assert!(composer.size.height >= px(64.), "{composer:?}");
        let send = cx.debug_bounds("submit-region-prompt").unwrap();
        assert_eq!(send.size, size(px(26.), px(26.)));
        assert!(cx.debug_bounds("close-region-prompt").is_none());
        let suggestion = cx.debug_bounds("Explain simply").unwrap();
        assert!(suggestion.bottom() < composer.top());
        cx.simulate_click(suggestion.center(), Modifiers::default());
        cx.update(|_, cx| {
            assert_eq!(
                prompt.read(cx).input.read(cx).value().as_ref(),
                "Explain this in plain language."
            );
            assert!(prompt.read(cx).job.is_none());
        });
        let question = cx.debug_bounds("region-question").unwrap().center();
        cx.simulate_click(question, Modifiers::default());
        cx.update(|window, cx| {
            assert!(prompt.read(cx).input.focus_handle(cx).is_focused(window));
            assert!(reader.read(cx).pan_drag.is_none());
        });
        let (_fixture, job) = fake_codex(false);
        cx.update(|window, cx| {
            prompt.update(cx, |prompt, cx| {
                prompt
                    .input
                    .update(cx, |input, cx| input.set_value(" ", window, cx));
                prompt.submit(job.clone(), window, cx);
                assert!(prompt.job.is_none());
                prompt.input.update(cx, |input, cx| {
                    input.set_value("文".repeat(8_001), window, cx)
                });
                prompt.submit(job.clone(), window, cx);
                assert!(prompt.job.is_none());
                assert!(prompt.error.as_ref().unwrap().contains("8,000"));
                prompt.input.update(cx, |input, cx| {
                    input.set_value("Explain the selected notation", window, cx)
                });
                prompt.submit(job, window, cx);
            })
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(prompt.read(cx).turns.last().unwrap().1, "Mock **answer**");
            assert!(prompt.read(cx).input.read(cx).value().is_empty());
            assert!(prompt.read(cx).job.is_none());
            assert!(prompt.read(cx).error.is_none());
            assert!(reader.read(cx).ai_messages.is_empty());
            assert!(reader.read(cx).annotation_task.is_none());
        });
        let expanded = cx.debug_bounds("region-prompt").unwrap();
        let transcript = cx.debug_bounds("region-transcript").unwrap();
        let next_composer = cx.debug_bounds("region-composer").unwrap();
        assert!(expanded.top() < widget.top());
        assert!(transcript.bottom() <= next_composer.top());
        assert_eq!(next_composer.origin, composer.origin);
        let copy = cx.debug_bounds("copy-region-answer").unwrap();
        assert_eq!(copy.size, send.size);
        cx.simulate_click(copy.center(), Modifiers::default());
        cx.update(|_, cx| {
            assert_eq!(
                cx.read_from_clipboard().unwrap().text().as_deref(),
                Some("Mock **answer**")
            )
        });

        let stopped_id = cx.update(|window, cx| {
            prompt.update(cx, |prompt, cx| {
                let job = AiJob::new();
                let id = job.id.clone();
                prompt.job = Some(job);
                prompt.input.update(cx, |input, cx| {
                    input.set_value("Why does that follow?", window, cx)
                });
                cx.notify();
                id
            })
        });
        cx.run_until_parked();
        let stop = cx.debug_bounds("submit-region-prompt").unwrap().center();
        cx.simulate_click(stop, Modifiers::default());
        cx.update(|window, cx| {
            prompt.update(cx, |prompt, cx| {
                assert!(prompt.job.is_none());
                assert!(prompt.error.as_ref().unwrap().contains("stopped"));
                assert_eq!(
                    prompt.input.read(cx).value().as_ref(),
                    "Why does that follow?"
                );
                prompt.complete(
                    &stopped_id,
                    "Old question".into(),
                    Ok("Stale response".into()),
                    window,
                    cx,
                );
                assert_eq!(prompt.turns.len(), 1);
            })
        });
        let (retry_fixture, retry) = fake_codex(false);
        cx.update(|window, cx| prompt.update(cx, |prompt, cx| prompt.submit(retry, window, cx)));
        cx.run_until_parked();
        let received = std::fs::read_to_string(retry_fixture.path().join("prompt")).unwrap();
        let data: serde_json::Value =
            serde_json::from_str(received.split_once("Context JSON:\n").unwrap().1).unwrap();
        assert_eq!(data["user_question"], "Why does that follow?");
        assert_eq!(
            data["prior_turns"][0]["question"],
            "Explain the selected notation"
        );
        assert_eq!(data["prior_turns"][0]["answer"], "Mock **answer**");
        cx.update(|window, cx| {
            reader.update(cx, |reader, cx| reader.go(2, window, cx));
            assert_eq!(prompt.read(cx).context.as_ref().unwrap().page, 1);
            assert_eq!(prompt.read(cx).turns.len(), 2);
        });
        cx.simulate_resize(size(px(420.), px(340.)));
        for theme in [
            gpui_component::ThemeMode::Light,
            gpui_component::ThemeMode::Dark,
        ] {
            cx.update(|_, cx| {
                super::change_theme(theme, None, cx);
                prompt.update(cx, |prompt, cx| {
                    prompt.turns.last_mut().unwrap().1 =
                        "## Explanation\n\nA longer answer with **Markdown**.\n\n".repeat(100);
                    cx.notify();
                });
            });
            cx.run_until_parked();
            let widget = cx.debug_bounds("region-prompt").unwrap();
            let submit = cx.debug_bounds("submit-region-prompt").unwrap();
            assert!(
                widget.top() >= px(0.) && widget.bottom() <= px(340.),
                "{widget:?}"
            );
            assert!(
                widget.left() >= px(0.) && widget.right() <= px(420.),
                "{widget:?}"
            );
            assert!(widget.contains(&submit.center()));
        }
        cx.simulate_keystrokes("escape");
        cx.update(|window, cx| {
            assert!(reader.read(cx).region_prompt.is_none());
            assert!(reader.read(cx).focus.is_focused(window));
            assert!(reader.read(cx).pan_drag.is_none());
        });
        assert_eq!(std::fs::read(path).unwrap(), original);
    }
}

#[cfg(test)]
mod bounds_tests {
    use super::prompt_bounds;
    use gpui::{px, size};

    #[test]
    fn click_regions_stay_inside_the_page_and_are_bounded_in_display_pixels() {
        let rect = prompt_bounds((1., 1.), (1., 1.), size(px(1200.), px(1600.)));
        assert!(rect.x + rect.width <= 0.991);
        assert!(rect.y + rect.height <= 0.991);
        assert_eq!(rect.width * 1200., 240.);
        assert_eq!(rect.height * 1600., 140.);
        let small = prompt_bounds((0., 0.), (0., 0.), size(px(100.), px(120.)));
        assert_eq!((small.x, small.y), (0.01, 0.01));
        assert_eq!((small.width, small.height), (0.35, 0.2));
    }

    #[test]
    fn large_reverse_drags_keep_the_requested_region() {
        let rect = prompt_bounds((0.8, 0.7), (0.2, 0.1), size(px(600.), px(800.)));
        assert_eq!((rect.x, rect.y), (0.2, 0.1));
        assert!((rect.width - 0.6).abs() < 0.0001);
        assert!((rect.height - 0.6).abs() < 0.0001);
    }
}

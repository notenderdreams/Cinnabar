use super::controls::*;
use super::*;
use gpui_component::text::TextView;

pub(super) const WIDTH: f32 = 384.;

pub(super) struct ChatMessage {
    user: bool,
    text: String,
}

impl Drop for Reader {
    fn drop(&mut self) {
        if let Some(job) = &self.ai_job {
            job.cancel();
        }
    }
}

fn suggested_prompts(ui: &Palette, dark: bool, cx: &mut Context<Reader>) -> Div {
    let prompts = [
        ("Summarize this page", "TextAlignLeft", ui.pick),
        (
            "Explain the formulas",
            "MathOperations",
            if dark { 0x72c9bd } else { 0x207568 },
        ),
        (
            "Find key takeaways",
            "Lightbulb",
            if dark { 0xe6b971 } else { 0x985c0a },
        ),
        (
            "Ask me 3 questions",
            "Exam",
            if dark { 0xe4a0b7 } else { 0xa44267 },
        ),
    ];
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .mt(px(26.))
        .child(
            div()
                .text_color(rgb(ui.ink))
                .font_weight(FontWeight::MEDIUM)
                .child("Suggested prompts"),
        )
        .children(prompts.chunks(2).map(|row| {
            div()
                .flex()
                .gap(px(8.))
                .children(row.iter().map(|&(label, glyph, color)| {
                    div()
                        .id(label)
                        .flex_1()
                        .flex()
                        .flex_col()
                        .justify_between()
                        .h(px(72.))
                        .p(px(11.))
                        .rounded(px(10.))
                        .border_1()
                        .border_color(rgba(if dark { 0xffffff15 } else { 0x13162b1c }))
                        .bg(rgb(if dark { ui.row_hover } else { ui.header }))
                        .text_color(rgb(ui.bright))
                        .font_weight(FontWeight::MEDIUM)
                        .cursor_pointer()
                        .hover(|s| {
                            s.bg(rgb(ui.panel_box))
                                .border_color(rgb(ui.pick))
                                .text_color(rgb(ui.active))
                        })
                        .active(|s| s.bg(rgb(ui.pressed)))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.ai_input
                                .update(cx, |input, cx| input.set_value(label, window, cx));
                            this.send_ai(window, cx);
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(icon(glyph, 18., color))
                                .child(icon("ArrowUpRight", 12., ui.dim)),
                        )
                        .child(label)
                }))
        }))
}

impl Reader {
    pub(super) fn send_ai(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.ai_job.is_some() {
            return;
        }
        let question = self.ai_input.read(cx).value().trim().to_string();
        if question.is_empty() {
            return;
        }
        if question.chars().count() > 8_000 {
            self.ai_error = Some("Keep questions under 8,000 characters.".into());
            cx.notify();
            return;
        }
        let history = self
            .ai_messages
            .iter()
            .rev()
            .take(8)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .map(|message| {
                format!(
                    "{}: {}\n",
                    if message.user { "User" } else { "Assistant" },
                    message.text
                )
            })
            .collect::<String>();
        if self.ai_messages.len() >= 64 {
            self.ai_messages.drain(..2);
        }
        self.ai_messages.push(ChatMessage {
            user: true,
            text: question.clone(),
        });
        self.ai_scroll.scroll_to_bottom();
        self.ai_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.ai_error = None;
        let job = crate::ai::AiJob::new();
        let id = job.id.clone();
        let path = self.path.clone();
        let page = self.page;
        self.ai_job = Some(job.clone());
        let work = cx
            .background_executor()
            .spawn(async move { job.run(&path, page, &question, &history) });
        self.ai_task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.ai_job.as_ref().map(|job| &job.id) != Some(&id) {
                    return;
                }
                this.ai_job = None;
                match result {
                    Ok(text) => this.ai_messages.push(ChatMessage { user: false, text }),
                    Err(error) => this.ai_error = Some(error),
                }
                this.ai_scroll.scroll_to_bottom();
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn cancel_ai(&mut self, cx: &mut Context<Self>) {
        if let Some(job) = self.ai_job.take() {
            job.cancel();
            self.ai_error = Some("Request cancelled.".into());
        }
        cx.notify();
    }

    pub fn show_contents(&self, window: &Window) -> bool {
        self.sidebar_open && self.contents_fit(window)
    }

    pub(super) fn contents_fit(&self, window: &Window) -> bool {
        !self.assistant_open
            || f32::from(window.viewport_size().width) >= SIDEBAR_WIDTH + WIDTH + 360.
    }

    pub fn panel_widths(&self, window: &Window) -> f32 {
        let left = if self.show_contents(window) {
            SIDEBAR_WIDTH
        } else {
            0.
        };
        let right = if self.assistant_open { WIDTH } else { 0. };
        left + right
    }

    pub fn toggle_assistant(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut top = self.page_list.logical_scroll_top();
        let before = self.available_width(window);
        self.assistant_open = !self.assistant_open;
        if !self.assistant_open && self.ai_input.focus_handle(cx).is_focused(window) {
            self.focus.focus(window);
        }
        self.save_preferences(cx);
        if self.zoom.is_none() {
            top.offset_in_item *= self.available_width(window) / before;
            self.page_list.reset(self.document.page_count);
            self.page_list.scroll_to(top);
        }
        cx.notify();
    }

    pub fn assistant_panel(
        &self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let ui = palette(cx);
        let header = div()
            .flex_none()
            .h(px(40.))
            .px(px(6.))
            .flex()
            .items_center()
            .gap(px(2.))
            .border_b_1()
            .border_color(rgb(ui.line))
            .child(
                div()
                    .w(px(24.))
                    .flex()
                    .justify_center()
                    .child(icon("StarFour", 16., ui.pick)),
            )
            .child(
                ui.step("Switch chat session")
                    .w_auto()
                    .px(px(8.))
                    .gap(px(6.))
                    .child("Chat")
                    .child(icon("CaretDown", 12., ui.dim)),
            )
            .child(div().flex_1())
            .child(
                ui.button("New chat session", "Plus", 24.)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.cancel_ai(cx);
                        this.ai_messages.clear();
                        this.ai_error = None;
                        cx.notify();
                    })),
            )
            .child(
                ui.button("Chat history", "ClockCounterClockwise", 24.)
                    .opacity(0.35),
            )
            .child(ui.divider())
            .child(
                ui.button("Close AI panel (⌘J)", "X", 24.)
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_assistant(window, cx))),
            );

        let intro=div().flex().flex_col().items_center().gap(px(6.))
            .child(div().size(px(40.)).flex().items_center().justify_center().rounded(px(8.))
                .bg(rgb(ui.panel_box)).border_1().border_color(rgb(ui.line)).mb(px(6.))
                .child(icon("StarFour",20.,ui.pick)))
            .child(div().font_weight(FontWeight::SEMIBOLD).text_color(rgb(ui.active)).child("AI Reading Companion"))
            .child(div().w(px(240.)).text_center().line_height(px(19.)).text_color(rgb(ui.dim))
                .child("Ask questions about the current page with Codex CLI. Chats are temporary; notebook editing is not available yet."))
            .child(ui.track().mt(px(10.)).px(px(10.)).gap(px(6.))
                .child(icon("BookOpen",14.,ui.pick))
                .child(div().max_w(px(154.)).truncate().text_color(rgb(ui.bright)).child(name))
                .child(ui.divider())
                .child(div().text_color(rgb(ui.pick)).child(format!("Page {}", self.page))));

        div()
            .w(px(WIDTH))
            .flex_none()
            .flex()
            .flex_col()
            .bg(rgb(ui.surface))
            .border_l_1()
            .border_color(rgb(ui.line))
            .child(header)
            .child(
                div()
                    .id("assistant-log")
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .track_scroll(&self.ai_scroll)
                    .px(px(30.))
                    .py(px(16.))
                    .when(self.ai_messages.is_empty(), |log| {
                        log.child(div().flex_1())
                            .child(intro.flex_none())
                            .child(
                                suggested_prompts(
                                    ui,
                                    gpui_component::Theme::global(cx).is_dark(),
                                    cx,
                                )
                                .flex_none(),
                            )
                            .child(div().flex_1())
                    })
                    .children(self.ai_messages.iter().enumerate().map(|(index, message)| {
                        div()
                            .flex_none()
                            .py_3()
                            .text_color(rgb(if message.user { ui.pick } else { ui.bright }))
                            .child(
                                TextView::markdown(
                                    ("ai-message", index),
                                    message.text.clone(),
                                    window,
                                    cx,
                                )
                                .selectable(true),
                            )
                    }))
                    .when(self.ai_job.is_some(), |log| {
                        log.child(div().text_color(rgb(ui.faint)).child("Reading page…"))
                    })
                    .when_some(self.ai_error.clone(), |log, error| {
                        log.child(div().py_3().child(error))
                    }),
            )
            .child(self.composer(ui, cx))
    }

    fn composer(&self, ui: &Palette, cx: &mut Context<Self>) -> Div {
        let page = self.page;
        div().flex_none().p(px(10.)).child(
            div()
                .flex()
                .flex_col()
                .bg(rgb(ui.recessed))
                .rounded(px(4.))
                .border_1()
                .border_color(rgb(ui.line))
                .shadow(vec![shadow(ui.bevel, 1., 0., 0.)])
                .child(
                    div()
                        .h(px(64.))
                        .px(px(12.))
                        .pt(px(10.))
                        .child(Input::new(&self.ai_input)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .px(px(6.))
                        .pb(px(6.))
                        .child(ui.button("Attach file", "Paperclip", 24.).opacity(0.35))
                        .child(
                            ui.step("Model")
                                .w_auto()
                                .px(px(8.))
                                .gap(px(4.))
                                .child("Codex"),
                        )
                        .child(ui.divider())
                        .child(ui.button("Snip region from PDF", "Crop", 24.).opacity(0.35))
                        .child(
                            ui.button("Attach selected text", "Quotes", 24.)
                                .opacity(0.35),
                        )
                        .child(
                            ui.step("Include page text in context")
                                .w_auto()
                                .px(px(6.))
                                .gap(px(4.))
                                .bg(rgb(ui.button))
                                .child(icon("File", 12., ui.pick))
                                .child(format!("P.{page}")),
                        )
                        .child(div().flex_1())
                        .child(
                            ui.step(if self.ai_job.is_some() {
                                "Cancel request"
                            } else {
                                "Send message"
                            })
                            .child(icon(
                                if self.ai_job.is_some() {
                                    "X"
                                } else {
                                    "ArrowUp"
                                },
                                13.,
                                ui.pick,
                            ))
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    if this.ai_job.is_some() {
                                        this.cancel_ai(cx);
                                    } else {
                                        this.send_ai(window, cx);
                                    }
                                },
                            )),
                        ),
                ),
        )
    }
}

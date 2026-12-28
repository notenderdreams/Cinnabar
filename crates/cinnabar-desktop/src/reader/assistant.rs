//! Cinnabar's empty chat session, styled with OV1's panel and composer controls.
use super::controls::*;
use super::*;

const WIDTH: f32 = 384.;

fn suggested_prompts(ui: &Palette, dark: bool) -> Div {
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
    pub fn show_contents(&self, window: &Window) -> bool {
        self.sidebar_open
            && (!self.assistant_open
                || f32::from(window.viewport_size().width) >= SIDEBAR_WIDTH + WIDTH + 360.)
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

    pub fn toggle_assistant(&mut self, window: &Window, cx: &mut Context<Self>) {
        let mut top = self.page_list.logical_scroll_top();
        let before = self.available_width(window);
        self.assistant_open = !self.assistant_open;
        if self.zoom.is_none() {
            top.offset_in_item *= self.available_width(window) / before;
            self.page_list.reset(self.document.page_count);
            self.page_list.scroll_to(top);
        }
        cx.notify();
    }

    pub fn assistant_panel(&self, name: String, cx: &mut Context<Self>) -> Div {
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
            .child(ui.button("New chat session", "Plus", 24.))
            .child(ui.button("Chat history", "ClockCounterClockwise", 24.))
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
                .child("Ask questions, explain your PDF, or ask me to add a summary to your notebook."))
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
                    .px(px(30.))
                    .py(px(16.))
                    .child(div().flex_1())
                    .child(intro.flex_none())
                    .child(
                        suggested_prompts(ui, gpui_component::Theme::global(cx).is_dark())
                            .flex_none(),
                    )
                    .child(div().flex_1()),
            )
            .child(composer(self.page, ui))
    }
}

fn composer(page: usize, ui: &Palette) -> Div {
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
                    .text_color(rgb(ui.dim))
                    .cursor_text()
                    .child(format!("Ask about page {page} or document…")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .px(px(6.))
                    .pb(px(6.))
                    .child(ui.button("Attach file", "Paperclip", 24.))
                    .child(
                        ui.step("Model")
                            .w_auto()
                            .px(px(8.))
                            .gap(px(4.))
                            .child("Auto")
                            .child(icon("CaretDown", 12., ui.dim)),
                    )
                    .child(ui.divider())
                    .child(ui.button("Snip region from PDF", "Crop", 24.))
                    .child(ui.button("Attach selected text", "Quotes", 24.))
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
                        ui.step("Send message")
                            .child(icon("ArrowUp", 13., ui.faint)),
                    ),
            ),
    )
}

use super::controls::*;
use super::*;

pub fn paper_shadows() -> Vec<BoxShadow> {
    vec![
        shadow(0x00000038, 1., 8., 0.),
        shadow(0x00000024, 1., 2., 0.),
    ]
}

impl Render for Reader {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = palette(cx);
        let name = self
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let available = self.available_width(window);
        let strip_width = self
            .zoom
            .map_or(available, |zoom| (self.widest_page * zoom).max(available));
        let percent = self
            .zoom
            .unwrap_or(available / self.dimensions[self.page - 1].0);
        let reader = cx.entity();

        let assistant = self
            .assistant_open
            .then(|| self.assistant_panel(name.clone(), window, cx));
        let compact = f32::from(window.viewport_size().width) < 940.;
        let header = div()
            .h(px(40.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .pl(px(crate::ui::titlebar_inset()))
            .pr(px(8.))
            .gap(px(6.))
            .bg(rgb(ui.surface))
            .border_b_1()
            .border_color(rgb(ui.line))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .child(
                        ui.button("Library", "ArrowLeft", 28.)
                            .on_click(|_, _, cx| cx.dispatch_action(&ShowLibrary)),
                    )
                    .when(!compact, |el| el.child(ui.separator()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(rgb(ui.bright))
                            .font_weight(FontWeight::MEDIUM)
                            .on_mouse_down(MouseButton::Left, |_, window, _| {
                                window.start_window_move()
                            })
                            .child(name),
                    ),
            )
            .child(
                ui.track()
                    .gap(px(2.))
                    .child(
                        div()
                            .w(px(58.))
                            .child(Input::new(&self.page_input).xsmall()),
                    )
                    .child(div().child(format!("/ {}", self.document.page_count)))
                    .child(ui.divider())
                    .child(
                        ui.button("Copy Page Text", "Copy", 24.)
                            .on_click(cx.listener(|this, _, _, cx| {
                                match this.document.page_text(this.page) {
                                    Ok(text) => {
                                        cx.write_to_clipboard(ClipboardItem::new_string(text))
                                    }
                                    Err(error) => {
                                        this.error = Some(error);
                                        cx.notify();
                                    }
                                }
                            })),
                    )
                    .child(ui.button("Capture Page", "Camera", 24.).opacity(0.35)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(if compact { 0. } else { 4. }))
                    .child(ui.button("Search", "MagnifyingGlass", 28.).opacity(0.35))
                    .child(ui.button("Notebooks", "Notebook", 28.).opacity(0.35))
                    .child(
                        ui.button(
                            "Toggle theme (⌘I)",
                            if gpui_component::Theme::global(cx).is_dark() {
                                "Sun"
                            } else {
                                "Moon"
                            },
                            28.,
                        )
                        .on_click(cx.listener(|this, _, window, cx| this.toggle_theme(window, cx))),
                    )
                    .child(
                        ui.button("Display Filters", "SlidersHorizontal", 28.)
                            .opacity(0.35),
                    )
                    .child(Strip::Layout.render(
                        self,
                        &[
                            ("Continuous Scroll", "Rows"),
                            ("Single Page", "File"),
                            ("Side by Side", "Columns"),
                        ],
                        cx,
                    ))
                    .when(!compact, |el| el.child(ui.separator()))
                    .child(ui.zoom_stepper(percent, cx))
                    .child(
                        ui.primary("Save PDF", "FloppyDisk").on_click(
                            cx.listener(|this, _, window, cx| this.export_pdf(window, cx)),
                        ),
                    ),
            );

        let sidebar = div()
            .w(px(SIDEBAR_WIDTH))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .bg(rgb(ui.surface))
            .border_r_1()
            .border_color(rgb(ui.line))
            .child(
                div()
                    .h(px(40.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(6.))
                    .border_b_1()
                    .border_color(rgb(ui.line))
                    .child(Strip::Panel.render(
                        self,
                        &[
                            ("Pages", "GridFour"),
                            ("Table of Contents", "List"),
                            ("Annotations", "Highlighter"),
                            ("Snippets", "Crop"),
                            ("Document Details", "Info"),
                        ],
                        cx,
                    ))
                    .child(
                        ui.button("Hide Sidebar", "SidebarSimple", 28.)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_sidebar(cx);
                            })),
                    ),
            )
            .child({
                let page_count = self.document.page_count;
                let active = self.page;
                let reader = reader.clone();
                uniform_list("page-navigation", page_count, move |range, _, _| {
                    range
                        .map(|index| {
                            let page = index + 1;
                            let reader = reader.clone();
                            div()
                                .id(("page-link", index))
                                .h(px(28.))
                                .px_3()
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .when(page == active, |row| {
                                    row.bg(rgb(ui.row_selected)).text_color(rgb(ui.pick))
                                })
                                .hover(|row| row.bg(rgb(ui.row_hover)))
                                .on_click(move |_, window, cx| {
                                    reader.update(cx, |this, cx| this.go(page, window, cx));
                                })
                                .child(format!("Page {page}"))
                        })
                        .collect()
                })
                .track_scroll(self.pages_scroll.clone())
                .flex_1()
                .min_h_0()
            });

        let viewport = div()
            .id("reader-viewport")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_x_scroll()
            .track_scroll(&self.horizontal_scroll)
            .child(
                list(self.page_list.clone(), move |index, window, cx| {
                    reader.update(cx, |this, cx| this.page_element(index + 1, window, cx))
                })
                .w(px(strip_width + 2. * PAGE_PADDING))
                .h_full()
                .pb(px(80.))
                .flex_none(),
            );

        let dock = div()
            .absolute()
            .bottom(px(20.))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                Strip::Tools {
                    available: available + 2. * PAGE_PADDING,
                }
                .render(
                    self,
                    &[
                        ("Pointer", "Cursor"),
                        ("Line Highlight", "TextUnderline"),
                        ("Freehand", "Freehand"),
                        ("Area Box", "Square"),
                        ("Pen", "PenNib"),
                        ("Snip to AI", "Crop"),
                        ("Explain Region", "ScanSparkle"),
                        ("Plain Text", "TextT"),
                        ("Sticky Note", "StickyNote"),
                        ("Eraser", "Eraser"),
                    ],
                    cx,
                ),
            );

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(ui.canvas))
            .text_color(rgb(ui.ink))
            .font_family(crate::ui::font_family())
            .text_size(px(12.))
            .line_height(px(16.))
            .track_focus(&self.focus)
            .key_context("Reader")
            .on_action(
                cx.listener(|this, _: &ToggleTheme, window, cx| this.toggle_theme(window, cx)),
            )
            .on_action(cx.listener(|this, _: &ImportAnnotations, window, cx| {
                this.import_annotations(window, cx)
            }))
            .on_action(cx.listener(|this, _: &ExportAnnotations, window, cx| {
                this.export_annotations(window, cx)
            }))
            .on_action(cx.listener(|this, _: &ExportPdf, window, cx| this.export_pdf(window, cx)))
            .on_action(
                cx.listener(|this, _: &NextPage, window, cx| this.go(this.page + 1, window, cx)),
            )
            .on_action(cx.listener(|this, _: &PreviousPage, window, cx| {
                this.go(this.page.saturating_sub(1), window, cx)
            }))
            .on_action(cx.listener(|this, _: &FirstPage, window, cx| this.go(1, window, cx)))
            .on_action(cx.listener(|this, _: &LastPage, window, cx| {
                this.go(this.document.page_count, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ZoomIn, window, cx| this.zoom_by(0.25, window, cx)))
            .on_action(cx.listener(|this, _: &ZoomOut, window, cx| this.zoom_by(-0.25, window, cx)))
            .on_action(
                cx.listener(|this, _: &FitWidth, window, cx| this.change_zoom(None, window, cx)),
            )
            .on_action(cx.listener(|this, _: &ToggleAssistant, window, cx| {
                this.toggle_assistant(window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| {
                this.toggle_sidebar(cx);
            }))
            .child(header)
            .when_some(self.error.clone(), |view, error| {
                view.child(div().px_3().text_color(rgb(ui.bright)).child(error))
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .when(self.show_contents(window), |el| el.child(sidebar))
                    .child(
                        div()
                            .relative()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .child(viewport)
                            .child(dock)
                            .when(!self.assistant_open, |el| {
                                el.child(
                                    div()
                                        .absolute()
                                        .right(px(12.))
                                        .top(px(8.))
                                        .rounded(px(6.))
                                        .bg(rgb(ui.surface))
                                        .border_1()
                                        .border_color(rgb(ui.line))
                                        .child(
                                            ui.button("Show AI Assistant (⌘J)", "StarFour", 28.)
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.toggle_assistant(window, cx)
                                                })),
                                        ),
                                )
                            }),
                    )
                    .children(assistant),
            )
            .into_any_element()
    }
}

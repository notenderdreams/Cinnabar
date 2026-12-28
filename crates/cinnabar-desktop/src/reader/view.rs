use super::controls::*;
use super::*;
use std::io::Cursor;

const SIDEBAR_SLIDE: Duration = Duration::from_millis(300);

pub(super) struct SidebarMotion {
    open: bool,
    from: f32,
    started: Instant,
}

impl SidebarMotion {
    fn position(&self, now: Instant) -> f32 {
        let time = now.duration_since(self.started).as_secs_f32() / SIDEBAR_SLIDE.as_secs_f32();
        let target = if self.open { 1. } else { 0. };
        self.from + (target - self.from) * cubic_ease_out(time, 0.16, 1., 0.3)
    }

    fn update(state: &mut Option<Self>, open: bool, window: &Window) -> f32 {
        let now = Instant::now();
        let motion = state.get_or_insert(Self {
            open,
            from: if open { 1. } else { 0. },
            started: now,
        });
        if motion.open != open {
            *motion = Self {
                open,
                from: motion.position(now),
                started: now,
            };
        }
        let position = motion.position(now);
        if position != if open { 1. } else { 0. } {
            window.request_animation_frame();
        }
        position
    }
}

impl Reader {
    fn copy_page_image(&mut self, cx: &mut Context<Self>) {
        let path = self.path.clone();
        let page = self.page;
        self.copy_task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let frame = Document::render_file(&path, page, 1600)?;
                    let mut pixels = frame.into_buffer();
                    for pixel in pixels.pixels_mut() {
                        pixel.0.swap(0, 2);
                    }
                    let mut output = Cursor::new(Vec::new());
                    image::DynamicImage::ImageRgba8(pixels)
                        .write_to(&mut output, image::ImageFormat::Png)
                        .map_err(|error| error.to_string())?;
                    Ok::<_, String>(output.into_inner())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.copy_task = None;
                match result {
                    Ok(bytes) => cx.write_to_clipboard(ClipboardItem::new_image(
                        &Image::from_bytes(ImageFormat::Png, bytes),
                    )),
                    Err(error) => this.error = Some(format!("Could not copy page image: {error}")),
                }
                cx.notify();
            });
        }));
    }
}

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
        let canvas_width = self.canvas_width(available, self.zoom);
        self.sync_horizontal_canvas(canvas_width - (available + 2. * PAGE_PADDING));
        let percent = self
            .zoom
            .unwrap_or(available / self.dimensions[self.page - 1].0);
        let reader = cx.entity();
        let sidebar_open = self.show_contents(window);
        let sidebar_position =
            SidebarMotion::update(&mut self.sidebar_motion, sidebar_open, window);
        let assistant_position =
            SidebarMotion::update(&mut self.assistant_motion, self.assistant_open, window);
        let assistant = (assistant_position > 0.).then(|| {
            div()
                .id("reader-assistant-sidebar")
                .absolute()
                .top_0()
                .bottom_0()
                .right(px((assistant_position - 1.) * assistant::WIDTH))
                .occlude()
                .flex()
                .child(self.assistant_panel(name.clone(), window, cx))
        });
        let header_width = f32::from(window.viewport_size().width);
        let compact = header_width < 940.;
        let editing_page = self.page_input.focus_handle(cx).is_focused(window);
        let page_label = self.page.to_string();
        let total_pages = self.document.page_count;
        let header = div()
            .h(px(40.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(6.))
            .bg(rgb(ui.surface))
            .border_b_1()
            .border_color(rgb(ui.line))
            .child(
                div().flex_1().min_w_0().child(
                    div()
                        .pl(px(crate::ui::titlebar_inset()))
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
                ),
            )
            .child(
                ui.track()
                    .pl(px(8.))
                    .gap(px(4.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(11.))
                            .line_height(px(16.))
                            .child(
                                div()
                                    .relative()
                                    .h(px(20.))
                                    .flex()
                                    .items_center()
                                    .text_size(px(11.))
                                    .line_height(px(16.))
                                    .text_color(rgb(ui.bright))
                                    .when(editing_page, |el| {
                                        let digits =
                                            self.page_input.read(cx).value().len().clamp(1, 8);
                                        el.w(px(14. + 7. * digits as f32))
                                    })
                                    .when(!editing_page, |el| el.pl(px(5.)).child(page_label))
                                    .child(
                                        div().absolute().inset_0().child(
                                            Input::new(&self.page_input)
                                                .xsmall()
                                                .appearance(false)
                                                .px(px(2.))
                                                .text_size(px(11.))
                                                .line_height(px(16.))
                                                .when(!editing_page, |el| el.opacity(0.)),
                                        ),
                                    ),
                            )
                            .child(div().text_color(rgb(ui.dim)).child("/"))
                            .child(
                                div()
                                    .pr(px(4.))
                                    .text_color(rgb(ui.dim))
                                    .child(total_pages.to_string()),
                            ),
                    )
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
                    .child(
                        ui.button("Copy Page Image", "Camera", 24.)
                            .on_click(cx.listener(|this, _, _, cx| this.copy_page_image(cx))),
                    ),
            )
            .child(
                div().flex_1().min_w_0().child(
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .pr(px(8.))
                        .gap(px(if compact { 0. } else { 4. }))
                        .when(header_width >= 1100., |el| {
                            el.child(ui.button("Search", "MagnifyingGlass", 28.).opacity(0.35))
                                .child(ui.button("Notebooks", "Notebook", 28.).opacity(0.35))
                        })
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
                            .on_click(
                                cx.listener(|this, _, window, cx| this.toggle_theme(window, cx)),
                            ),
                        )
                        .child(self.display_button(cx))
                        .when(!compact, |el| {
                            el.child(Strip::Layout.render(
                                self,
                                &[
                                    ("Continuous Scroll", "Rows"),
                                    ("Single Page", "File"),
                                    ("Side by Side", "Columns"),
                                ],
                                cx,
                            ))
                        })
                        .when(!compact, |el| el.child(ui.separator()))
                        .child(ui.zoom_stepper(percent, cx))
                        .child(ui.primary("Save PDF", "FloppyDisk").on_click(
                            cx.listener(|this, _, window, cx| this.export_pdf(window, cx)),
                        )),
                ),
            );

        let sidebar = div()
            .id("reader-sidebar")
            .absolute()
            .top_0()
            .bottom_0()
            .left(px((sidebar_position - 1.) * SIDEBAR_WIDTH))
            .occlude()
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
                    .when(sidebar_open, |el| {
                        el.child(
                            ui.button("Hide Sidebar", "PanelLeft", 28.)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.toggle_sidebar(window, cx);
                                })),
                        )
                    }),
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
            .debug_selector(|| "reader-viewport".to_owned())
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .track_scroll(&self.horizontal_scroll)
            .cursor(self.pan_cursor(window).unwrap_or(CursorStyle::Arrow))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.start_pan(event, window, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.start_pan(event, window, cx);
                }),
            )
            .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, window, cx| {
                let delta = event.delta.pixel_delta(window.line_height());
                // The virtual list handles vertical scrolling. Only pan for horizontal input.
                if delta.x.abs() > delta.y.abs() {
                    let scroll = &this.horizontal_scroll;
                    let current = scroll.offset().x;
                    let next = (current + delta.x).clamp(-scroll.max_offset().width, px(0.));
                    if next != current {
                        scroll.set_offset(point(next, px(0.)));
                        cx.notify();
                    }
                }
            }))
            .child(
                list(self.page_list.clone(), move |index, window, cx| {
                    reader.update(cx, |this, cx| this.page_element(index + 1, window, cx))
                })
                .w(px(canvas_width))
                .h_full()
                .pb(px(END_OF_DOCUMENT_PADDING))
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
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if !event.keystroke.modifiers.modified() && this.focus.is_focused(window) {
                    let tool = match event.keystroke.key.as_str() {
                        "v" | "escape" => Some(0),
                        "l" => Some(1),
                        "h" => Some(2),
                        "r" => Some(3),
                        "p" => Some(4),
                        "e" => Some(9),
                        _ => None,
                    };
                    if let Some(tool) = tool {
                        this.select_tool(tool, window, cx);
                        cx.stop_propagation();
                        return;
                    }
                }
                if event.keystroke.key == "space"
                    && !event.keystroke.modifiers.modified()
                    && this.focus.is_focused(window)
                    && !this.pan_space_held
                {
                    this.pan_space_held = true;
                    cx.notify();
                }
            }))
            .capture_key_up(cx.listener(|this, event: &KeyUpEvent, _, cx| {
                if event.keystroke.key == "space" && this.pan_space_held {
                    this.pan_space_held = false;
                    cx.notify();
                }
            }))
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
            .on_action(
                cx.listener(|this, _: &ZoomIn, window, cx| {
                    this.zoom_by(ZOOM_STEP, 0.3, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &ZoomOut, window, cx| {
                this.zoom_by(-ZOOM_STEP, 0.3, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &FitWidth, window, cx| this.change_zoom(None, window, cx)),
            )
            .on_action(cx.listener(|this, _: &ToggleAssistant, window, cx| {
                this.toggle_assistant(window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, window, cx| {
                this.toggle_sidebar(window, cx);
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
                    .overflow_hidden()
                    .when(sidebar_open, |el| {
                        el.child(div().w(px(SIDEBAR_WIDTH)).flex_none())
                    })
                    .child(
                        div()
                            .relative()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .child(viewport)
                            .child(dock)
                            .when(!self.assistant_open, |el| {
                                let reveal = 1. - assistant_position;
                                el.child(
                                    div()
                                        .absolute()
                                        .right(px(12. * reveal))
                                        .top(px(8.))
                                        .opacity(reveal)
                                        .rounded(px(8.))
                                        .bg(rgb(ui.surface))
                                        .border_1()
                                        .border_color(rgb(ui.line))
                                        .shadow(vec![shadow(ui.raised_shadow, 2., 6., 0.)])
                                        .child(
                                            ui.button("Show AI Assistant (⌘J)", "StarFour", 28.)
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.toggle_assistant(window, cx)
                                                })),
                                        ),
                                )
                            }),
                    )
                    .when(self.assistant_open, |el| {
                        el.child(div().w(px(assistant::WIDTH)).flex_none())
                    })
                    .when(sidebar_position > 0., |el| el.child(sidebar))
                    .when(!sidebar_open && self.contents_fit(window), |el| {
                        let reveal = 1. - sidebar_position;
                        el.child(
                            div()
                                .absolute()
                                .top(px(8.))
                                .left(px(12. * reveal))
                                .opacity(reveal)
                                .rounded(px(8.))
                                .bg(rgb(ui.surface))
                                .border_1()
                                .border_color(rgb(ui.line))
                                .shadow(vec![shadow(ui.raised_shadow, 2., 6., 0.)])
                                .child(ui.button("Show Sidebar", "PanelLeft", 28.).on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.toggle_sidebar(window, cx);
                                    }),
                                )),
                        )
                    })
                    .children(assistant),
            )
            .child({
                let reader = cx.weak_entity();
                // Capture the drag at the window level so crossing a panel does not interrupt it.
                canvas(
                    |_, _, _| {},
                    move |_, _, window, _| {
                        let moving_reader = reader.clone();
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                            if phase == DispatchPhase::Capture {
                                let _ = moving_reader.update(cx, |this, cx| {
                                    this.pan_to(event, window, cx);
                                });
                            }
                        });
                        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                            if phase == DispatchPhase::Capture {
                                let _ = reader.update(cx, |this, cx| {
                                    if this
                                        .pan_drag
                                        .as_ref()
                                        .is_some_and(|drag| drag.button == event.button)
                                    {
                                        this.pan_drag = None;
                                        cx.notify();
                                        cx.stop_propagation();
                                    }
                                });
                            }
                        });
                    },
                )
                .absolute()
                .inset_0()
            })
            .into_any_element()
    }
}

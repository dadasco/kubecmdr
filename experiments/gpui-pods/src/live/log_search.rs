use super::*;

impl Logs {
    pub(super) fn reset_search(&mut self, cx: &mut Context<Explorer>) {
        self.filter = false;
        self.sensitive = false;
        self.search.update(cx, |field, cx| field.clear(cx));
        self.horizontal.set_offset(point(px(0.), px(0.)));
    }
    pub(super) fn search_changed(&mut self, cx: &App) {
        let query = &self.search.read(cx).text;
        if self.tail.search(query, self.sensitive, self.filter) {
            if self.filter || query.is_empty() {
                self.horizontal.set_offset(point(px(0.), px(0.)));
            }
            self.show_tail();
        }
    }
    pub(super) fn render_line(&mut self, pos: usize, w: &mut Window) -> Div {
        let value: SharedString = self.tail.row(pos).unwrap_or_default().to_owned().into();
        let hits = self.tail.highlights(pos);
        if self.reveal
            && self.tail.active_row() == Some(pos)
            && let Some((span, _)) = hits.iter().find(|(_, active)| *active)
        {
            self.reveal = false;
            let run = w.text_style().to_run(value.len());
            let shaped = w
                .text_system()
                .shape_line(value.clone(), px(13.), &[run], None);
            let width = self.horizontal.bounds().size.width;
            let x = shaped.x_for_index(span.start);
            let right = shaped.x_for_index(span.end) + px(24.);
            let mut offset = self.horizontal.offset();
            if x + offset.x < px(0.) || right + offset.x > width {
                offset.x = -x.min((right - width).max(px(0.)));
                self.horizontal.set_offset(offset);
                w.refresh();
            }
        }
        let marks = hits.into_iter().map(|(range, active)| {
            (
                range,
                HighlightStyle {
                    background_color: Some(rgb(if active { PEACH } else { 0xffef99 }).into()),
                    ..Default::default()
                },
            )
        });
        div()
            .h(px(20.))
            .whitespace_nowrap()
            .child(StyledText::new(value).with_highlights(marks))
    }
}
impl Explorer {
    pub(in crate::workspace) fn search_shortcut(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(p) = self.state.panel.as_ref() else {
            return false;
        };
        let m = e.keystroke.modifiers;
        if e.keystroke.key == "f" && (m.control || m.platform) && !m.alt && !m.shift {
            let field = if let Some(logs) = p.logs.as_ref() {
                &logs.search
            } else if p.tab == "YAML" && p.data.details.value.is_some() {
                &self.state.find
            } else {
                return false;
            };
            field.update(cx, |field, cx| field.focus_search(w, cx));
            return true;
        }
        if let Some(logs) = p.logs.as_ref()
            && logs.search.read(cx).focus.is_focused(w)
        {
            match e.keystroke.key.as_str() {
                "enter" => self.move_match(m.shift, cx),
                "escape" => logs.search.update(cx, |field, cx| field.clear(cx)),
                _ => return false,
            }
            return true;
        }
        false
    }
    fn move_match(&mut self, previous: bool, cx: &mut Context<Self>) {
        if let Some(logs) = self.logs_mut()
            && logs.tail.active_row().is_some()
        {
            logs.tail.advance(previous);
            logs.show_tail();
            cx.notify()
        }
    }
    pub(super) fn log_search(&self, logs: &Logs, cx: &mut Context<Self>) -> Div {
        let mut tools = line().flex_wrap().gap(px(4.)).px_3().pb_1().child(
            div()
                .min_w(px(96.))
                .max_w(px(360.))
                .flex_1()
                .child(logs.search.clone()),
        );
        for (name, filter) in [("Find", false), ("Filter", true)] {
            tools = tools.child(toggle(name, logs.filter == filter).on_click(cx.listener(
                move |this, _, _, cx| {
                    if let Some(logs) = this.logs_mut() {
                        logs.filter = filter;
                        logs.search_changed(cx);
                        cx.notify()
                    }
                },
            )))
        }
        tools = tools
            .child(
                toggle("Aa", logs.sensitive)
                    .aria_label("Match case")
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(logs) = this.logs_mut() {
                            logs.sensitive = !logs.sensitive;
                            logs.search_changed(cx);
                            cx.notify()
                        }
                    })),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .whitespace_nowrap()
                    .text_color(rgb(MUTED))
                    .child(logs.tail.status()),
            );
        if !logs.filter {
            for (name, icon, prev) in [
                ("Previous match", "ChevronUp", true),
                ("Next match", "ChevronDown", false),
            ] {
                tools = tools.child(
                    button(name, icon)
                        .when(logs.tail.active_row().is_none(), |el| el.opacity(0.45))
                        .on_click(cx.listener(move |this, _, _, cx| this.move_match(prev, cx))),
                )
            }
        }
        let copy = if logs.filter && !logs.search.read(cx).text.is_empty() {
            "Copy matching lines"
        } else {
            "Copy all lines"
        };
        tools
            .child(
                button("Clear search", "X").on_click(cx.listener(|this, _, _, cx| {
                    if let Some(logs) = this.logs_mut() {
                        logs.search.update(cx, |field, cx| field.clear(cx));
                    }
                })),
            )
            .child(
                button(copy, "Copy")
                    .child(copy)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(logs) = this.logs_mut() {
                            let text = logs.tail.text();
                            if !text.is_empty() {
                                cx.write_to_clipboard(ClipboardItem::new_string(text))
                            }
                        }
                    })),
            )
    }
}

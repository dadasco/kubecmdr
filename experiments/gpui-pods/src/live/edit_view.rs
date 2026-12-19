use super::*;
use Action::{Accept, Apply, Back, Review};

fn button(label: &'static str) -> Stateful<Div> {
    control(label, label).child(label)
}
fn action(
    label: &'static str,
    action: Action,
    enabled: bool,
    cx: &mut Context<Explorer>,
) -> Stateful<Div> {
    let id = match action {
        Accept(i) => ElementId::from(("accept-field", i)),
        _ => label.into(),
    };
    control(id, label)
        .child(label)
        .when(matches!(action, Apply | Review), |el| {
            el.bg(rgb(TINT)).text_color(rgb(ACCENT))
        })
        .when(!enabled, |el| el.opacity(0.5).cursor_default())
        .when(enabled, |el| {
            el.on_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
                if event.click_count() <= 1 {
                    this.edit_action(action, w, cx)
                }
            }))
        })
}
fn value(label: &'static str, text: &Option<String>, bg: u32) -> Div {
    column()
        .flex_shrink_0()
        .p_2()
        .bg(rgb(bg))
        .child(div().text_color(rgb(MUTED)).child(label))
        .child(text.clone().unwrap_or_else(|| "Absent".into()))
}

impl Editor {
    fn review(&self, cx: &mut Context<Explorer>) -> Stateful<Div> {
        let p = self.session.preview.as_ref().unwrap();
        let conflict = p.conflict;
        let heading = if conflict {
            "These edits need attention".to_owned()
        } else {
            format!(
                "Review changes  ·  {} {}",
                p.rows.len(),
                if p.rows.len() == 1 { "field" } else { "fields" }
            )
        };
        column()
            .id("edit-review")
            .flex_1()
            .overflow_y_scroll()
            .p_3()
            .gap_3()
            .child(div().flex_shrink_0().text_size(px(16.)).child(heading))
            .children(p.rows.iter().enumerate().map(|(i, row)| {
                column()
                    .flex_shrink_0()
                    .border_1()
                    .border_color(rgb(LINE))
                    .rounded_md()
                    .when(row.server && !conflict, |el| {
                        el.child(
                            div()
                                .p_2()
                                .bg(rgb(TINT))
                                .text_color(rgb(ACCENT))
                                .child("Additional server change"),
                        )
                    })
                    .child(div().p_2().bg(rgb(BG)).child(row.path.clone()))
                    .child(value(
                        if conflict {
                            "− Original"
                        } else {
                            "− Before"
                        },
                        &row.before,
                        0xffefeb,
                    ))
                    .when(conflict, |el| {
                        el.child(value(
                            if row.server {
                                "Kubernetes preview"
                            } else {
                                "Current"
                            },
                            &row.current,
                            0xfff6df,
                        ))
                    })
                    .child(value(
                        if conflict { "+ Draft" } else { "+ After" },
                        &row.after,
                        0xeaf7ee,
                    ))
                    .when(conflict && !row.server, |el| {
                        el.child(line().p_2().child(action(
                            "Use current value",
                            Accept(i),
                            self.session.pending.is_none(),
                            cx,
                        )))
                    })
            }))
    }
    fn status(&self, cx: &App) -> &'static str {
        match self.session.pending {
            Some(Apply) => "Applying changes…",
            Some(Review) => "Reviewing changes…",
            Some(_) => "Updating draft…",
            None if self.draft.as_ref().is_some_and(|f| f.read(cx).oversized()) => {
                "Edit skipped. The draft must fit within 1 MiB."
            }
            None if !self.session.notice.is_empty() => self.session.notice,
            None if self.draft.is_none() => "Loading editable YAML…",
            None => {
                "Status and generated metadata are preserved. Kubernetes does not store comments."
            }
        }
    }
    fn toolbar(&self, cx: &mut Context<Explorer>) -> Div {
        let mut tools = line().px_3().py_1().flex_wrap().child(
            div()
                .flex_1()
                .min_w(px(95.))
                .max_w(px(360.))
                .child(self.search.clone()),
        );
        for (prev, label, arrow) in [
            (true, "Previous match", "ChevronUp"),
            (false, "Next match", "ChevronDown"),
        ] {
            tools = tools.child(
                control(label, label)
                    .child(icon(arrow))
                    .on_click(cx.listener(move |this, _, _, cx| this.search_draft(prev, cx))),
            )
        }
        tools.when(self.missed, |el| el.child("No match")).child(
            button("Copy draft")
                .ml(Length::Auto)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(f) = this.state.editor.as_ref().and_then(|e| e.draft.as_ref()) {
                        cx.write_to_clipboard(ClipboardItem::new_string(f.read(cx).text.clone()));
                    }
                })),
        )
    }
    fn footer(&self, cx: &mut Context<Explorer>) -> Div {
        let ready = self.session.pending.is_none();
        let mut footer = line()
            .flex_wrap()
            .justify_end()
            .p_3()
            .border_t_1()
            .border_color(rgb(LINE))
            .child(
                div()
                    .flex_1()
                    .min_w(px(180.))
                    .text_color(rgb(MUTED))
                    .child(self.status(cx)),
            );
        if !self.session.applying() {
            footer = footer.child(
                button("Cancel").on_click(cx.listener(|this, _, w, cx| this.dismiss_editor(w, cx))),
            )
        }
        if let Some(p) = &self.session.preview {
            // Place Back at the previous Review position so a repeated click cannot apply.
            footer = footer
                .when(!p.conflict, |el| {
                    el.child(action("Apply", Apply, ready, cx))
                })
                .child(action("Back to editor", Back, ready, cx))
        } else if let Some(f) = &self.draft
            && !self.session.locked
        {
            footer = footer.child(action(
                "Review changes",
                Review,
                !f.read(cx).oversized() && self.session.can_review(&f.read(cx).text),
                cx,
            ))
        }
        footer
    }
}

impl Explorer {
    fn keep_editing(&mut self, cx: &mut Context<Self>) {
        if let Some(e) = self.state.editor.as_mut() {
            e.discard = false;
            e.focus_draft = e.session.preview.is_none();
            e.sync(cx)
        }
    }
    fn search_draft(&mut self, prev: bool, cx: &mut Context<Self>) {
        if let Some(e) = self.state.editor.as_mut()
            && let Some(field) = &e.draft
        {
            let query = e.search.read(cx).text.clone();
            e.missed = !query.is_empty()
                && !field.update(cx, |field, cx| field.find_draft(&query, prev, cx));
            cx.notify()
        }
    }
    fn edit_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.state.editor.as_ref() else {
            return;
        };
        let m = event.keystroke.modifiers;
        match event.keystroke.key.as_str() {
            "escape" if e.discard => self.keep_editing(cx),
            "escape" => self.dismiss_editor(w, cx),
            "tab" if !m.control && !m.platform && !m.alt => {
                if m.shift {
                    w.focus_prev(cx)
                } else {
                    w.focus_next(cx)
                }
            }
            "f" if (m.control || m.platform)
                && e.draft.is_some()
                && e.session.preview.is_none()
                && !e.discard =>
            {
                e.search.update(cx, |f, cx| f.focus_search(w, cx))
            }
            "enter" if e.search.read(cx).focus.is_focused(w) && !e.discard => {
                self.search_draft(m.shift, cx)
            }
            _ => return,
        }
        cx.stop_propagation()
    }
    pub(in crate::workspace) fn edit_area(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let e = self.state.editor.as_mut().unwrap();
        let root = column()
            .size_full()
            .p(px(if self.width < 700. { 4. } else { 24. }))
            .bg(rgb(CHROME))
            .text_color(rgb(INK))
            .text_size(px(13.))
            .line_height(px(19.))
            .when(cfg!(target_family = "wasm"), |el| el.font_family("Inter"))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::edit_key));
        if e.discard {
            return root.items_center().justify_center().child(
                column()
                    .bg(rgb(WHITE))
                    .rounded_lg()
                    .p_4()
                    .gap_3()
                    .child(div().text_size(px(17.)).child("Discard your changes?"))
                    .child(e.title.clone())
                    .child(e.location.clone())
                    .child(
                        line()
                            .flex_wrap()
                            .justify_end()
                            .child(
                                button("Keep editing")
                                    .on_click(cx.listener(|this, _, _, cx| this.keep_editing(cx))),
                            )
                            .child(button("Discard changes").text_color(rgb(ACCENT)).on_click(
                                cx.listener(|this, event: &ClickEvent, _, cx| {
                                    if event.click_count() <= 1
                                        && this
                                            .state
                                            .editor
                                            .as_ref()
                                            .is_some_and(|e| e.discard && !e.session.applying())
                                    {
                                        this.drop_editor(cx)
                                    }
                                }),
                            )),
                    ),
            );
        }
        if std::mem::take(&mut e.focus_draft)
            && let Some(f) = &e.draft
        {
            w.focus(&f.read(cx).focus.clone(), cx)
        }
        let review = e.session.preview.is_some();
        let header = line()
            .flex_wrap()
            .p_3()
            .bg(rgb(BG))
            .justify_between()
            .child(div().text_size(px(17.)).child(e.title.clone()))
            .child(div().text_color(rgb(MUTED)).child(e.location.clone()));
        let steps = line()
            .flex_wrap()
            .p_2()
            .border_t_1()
            .border_color(rgb(LINE))
            .child(
                div()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .when(!review, |el| el.bg(rgb(TINT)).text_color(rgb(ACCENT)))
                    .child("Edit YAML"),
            )
            .child(
                div()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .when(review, |el| el.bg(rgb(TINT)).text_color(rgb(ACCENT)))
                    .child("Review changes"),
            )
            .when(e.draft.is_some(), |el| {
                el.child(
                    div()
                        .ml(Length::Auto)
                        .text_color(rgb(MUTED))
                        .child(if e.dirty(cx) {
                            "Unsaved changes"
                        } else {
                            "No changes"
                        }),
                )
            });
        let mut content = column()
            .size_full()
            .bg(rgb(WHITE))
            .rounded_lg()
            .overflow_hidden()
            .child(header)
            .child(steps);
        if review {
            content = content.child(e.review(cx))
        } else if let Some(f) = &e.draft {
            content = content
                .child(e.toolbar(cx))
                .child(column().flex_1().child(f.clone()))
        } else {
            content = content.child(div().flex_1())
        }
        root.child(content.child(e.footer(cx)))
    }
}

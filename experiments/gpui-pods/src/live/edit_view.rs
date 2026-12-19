use super::*;
use Action::{Accept, Apply, ApplyLocal, Back, Review};

fn button(label: &'static str) -> Stateful<Div> {
    control(label, label).child(label)
}
impl Editor {
    fn action(
        &self,
        label: &'static str,
        action: Action,
        enabled: bool,
        cx: &mut Context<Explorer>,
    ) -> Stateful<Div> {
        // GPUI retains mouse-down state by element ID. Never carry a press
        // across a recheck, even when the new review uses the same mode.
        let number = self.review_number;
        let token = self.token.clone();
        let id = match action {
            Apply | ApplyLocal | Back => ElementId::from((label, number)),
            Accept(i) => ElementId::from(("accept-field", i)),
            _ => label.into(),
        };
        control(id, label)
            .h(px(32.))
            .px_3()
            .child(label)
            .when(matches!(action, Apply | ApplyLocal | Review), |el| {
                el.bg(rgb(ACCENT))
                    .border_color(rgb(ACCENT))
                    .text_color(rgb(WHITE))
                    .hover(|el| el.bg(rgb(0x883109)))
                    .focus_visible(|el| el.border_color(rgb(CHROME)))
            })
            .when(!enabled, inactive)
            .when(enabled, |el| {
                el.on_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
                    if !this.state.editor.as_ref().is_some_and(|editor| {
                        Rc::ptr_eq(&editor.token, &token) && editor.review_number == number
                    }) {
                        return;
                    }
                    // A virtual row may still own focus after the user scrolls past
                    // its button. Reveal it first and require a fresh activation.
                    if let (Accept(_), ClickEvent::Keyboard(key)) = (action, event) {
                        let Some(editor) = this.state.editor.as_ref() else {
                            return;
                        };
                        let viewport = editor.changes.viewport_bounds();
                        let delta = if key.bounds.bottom() > viewport.bottom() {
                            key.bounds.bottom() - viewport.bottom() + px(8.)
                        } else if key.bounds.top() < viewport.top() {
                            key.bounds.top() - viewport.top() - px(8.)
                        } else {
                            px(0.)
                        };
                        if delta != px(0.) {
                            editor.changes.scroll_by(delta);
                            cx.notify();
                            return;
                        }
                    }
                    if event.click_count() <= 1 {
                        this.edit_action(action, w, cx)
                    }
                }))
            })
    }
}
#[path = "edit_review.rs"]
mod review;

impl Editor {
    fn status(&self, cx: &App) -> &'static str {
        match self.session.pending {
            Some(Apply | ApplyLocal) => "Applying changes…",
            Some(Review) => "Checking changes with Kubernetes…",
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
        let (status, found) = self.draft.as_ref().unwrap().read(cx).draft_status();
        let empty = self.search.read(cx).text.is_empty();
        let mut tools = line()
            .px_3()
            .py(px(6.))
            .gap(px(4.))
            .flex_wrap()
            .border_b_1()
            .border_color(rgb(LINE))
            .child(div().flex_1().min_w(px(96.)).child(self.search.clone()))
            .child(
                control("draft-case", "Match case")
                    .child("Aa")
                    .aria_toggled(if self.sensitive {
                        accesskit::Toggled::True
                    } else {
                        accesskit::Toggled::False
                    })
                    .when(self.sensitive, |el| {
                        el.bg(rgb(TINT)).text_color(rgb(ACCENT))
                    })
                    .tooltip(|_, cx| cx.new(|_| Tip("Match case".into())).into())
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(e) = this.state.editor.as_mut() {
                            e.sensitive = !e.sensitive;
                            e.find(None, cx);
                        }
                    })),
            )
            .child(div().text_size(px(12.)).whitespace_nowrap().child(status));
        for (prev, label, arrow) in [
            (true, "Previous match", "ChevronUp"),
            (false, "Next match", "ChevronDown"),
        ] {
            tools = tools.child(
                control(label, label)
                    .px(px(6.))
                    .child(icon(arrow))
                    .when(!found, inactive)
                    .when(found, |el| {
                        el.on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(e) = &this.state.editor {
                                e.find(Some(prev), cx);
                            }
                        }))
                    }),
            )
        }
        tools
            .child(
                control("draft-clear", "Clear search")
                    .px(px(6.))
                    .child(icon("X"))
                    .when(empty, inactive)
                    .when(!empty, |el| {
                        el.on_click(cx.listener(|this, _, w, cx| {
                            if let Some(e) = &this.state.editor {
                                e.search.update(cx, |f, cx| {
                                    f.clear(cx);
                                    f.focus_search(w, cx);
                                });
                            }
                        }))
                    }),
            )
            .child(
                button("Copy draft")
                    .ml(Length::Auto)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(f) = this.state.editor.as_ref().and_then(|e| e.draft.as_ref()) {
                            cx.write_to_clipboard(ClipboardItem::new_string(
                                f.read(cx).text.clone(),
                            ));
                        }
                    })),
            )
    }
    fn footer(&self, cx: &mut Context<Explorer>) -> Div {
        let ready = self.session.pending.is_none();
        let error = self.draft.as_ref().and_then(|f| f.read(cx).draft_error());
        let footer = line()
            .flex_wrap()
            .justify_end()
            .px_3()
            .py(px(11.))
            .gap(px(9.))
            .bg(rgb(BG))
            .border_t_1()
            .border_color(rgb(LINE))
            .child(
                column()
                    .flex_1()
                    .min_w(px(260.))
                    .text_color(rgb(MUTED))
                    .when_some(error, |el, error| {
                        let message = error.to_string();
                        el.child(
                            div()
                                .id("draft-error")
                                .role(accesskit::Role::Alert)
                                .aria_label(message.clone())
                                .mb(px(3.))
                                .text_color(rgb(0xa72935))
                                .child(message),
                        )
                    })
                    .child(
                        if let Some(p) = &self.session.preview
                            && self.session.notice.is_empty()
                            && ready
                        {
                            let n = p.rows.len();
                            format!("{n} field change{}", if n == 1 { "" } else { "s" })
                        } else {
                            self.status(cx).to_owned()
                        },
                    ),
            );
        let mut buttons = line()
            .flex_wrap()
            .max_w_full()
            .justify_end()
            .gap(px(9.))
            .ml(Length::Auto);
        if self.session.preview.is_none() {
            buttons = buttons.child(
                button("Cancel")
                    .h(px(32.))
                    .px_3()
                    .on_click(cx.listener(|this, _, w, cx| this.dismiss_editor(w, cx))),
            )
        }
        if let Some(p) = &self.session.preview {
            buttons = buttons
                .child(self.action("Back to editor", Back, ready, cx))
                .child(if p.local_only {
                    self.action("Apply without preview", ApplyLocal, ready, cx)
                } else {
                    self.action("Apply", Apply, ready && !p.conflict, cx)
                })
        } else if let Some(f) = &self.draft
            && !self.session.locked
        {
            buttons = buttons.child(self.action(
                "Review changes",
                Review,
                !f.read(cx).oversized() && self.session.can_review(&f.read(cx).text),
                cx,
            ))
        }
        footer.child(buttons)
    }
}

impl Editor {
    fn discard_dialog(&self, cx: &mut Context<Explorer>) -> Div {
        // A held pointer press belongs to one confirmation, even if the user
        // dismisses and reopens the prompt before releasing the mouse.
        let number = self.discard_number;
        let action = |label: &'static str, focus: &FocusHandle| {
            control((label, number), label)
                .child(label)
                .text_size(px(13.))
                .track_focus(focus)
                .h(px(32.))
                .px(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .focus(|el| el.border_2().px(px(11.)).border_color(rgb(0xbf4b11)))
        };
        let token = self.token.clone();
        let buttons = line()
            .flex_wrap()
            .justify_end()
            .gap(px(9.))
            .child(
                action("Keep editing", &self.keep_focus)
                    .on_click(cx.listener(|this, _, w, cx| this.keep_editing(w, cx))),
            )
            .child(
                action("Discard changes", &self.discard_focus)
                    .text_color(rgb(0xa72935))
                    .on_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
                        if event.click_count() <= 1
                            && this.state.editor.as_ref().is_some_and(|e| {
                                Rc::ptr_eq(&e.token, &token) && e.discard_number == number
                            })
                        {
                            this.discard_changes(w, cx);
                        }
                    })),
            );
        column()
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .bg(rgba(0x30232a38))
            .items_center()
            .justify_center()
            .p(px(13.))
            .child(
                column()
                    .id("yaml-discard")
                    .role(accesskit::Role::Dialog)
                    .aria_label("Discard your changes?")
                    .aria_description("The draft will be lost.")
                    .w_full()
                    .max_w(px(390.))
                    .max_h_full()
                    .overflow_y_scroll()
                    .bg(rgb(WHITE))
                    .shadow(vec![
                        BoxShadow::new(px(0.), px(22.), rgba(0x30232a33).into())
                            .blur_radius(px(80.)),
                    ])
                    .border_1()
                    .border_color(rgb(LINE))
                    .rounded(px(12.))
                    .p(px(24.))
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .child(
                        div()
                            .mt(px(16.))
                            .text_size(px(16.))
                            .line_height(px(23.))
                            .when(cfg!(target_family = "wasm"), |el| {
                                el.font_family("Connections Sans")
                            })
                            .text_color(rgb(MUTED))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("DISCARD YOUR CHANGES?"),
                    )
                    .child(
                        div()
                            .mt(px(8.))
                            .mb(px(20.))
                            .text_color(rgb(MUTED))
                            .child("The draft will be lost."),
                    )
                    .child(buttons),
            )
    }
}

impl Explorer {
    fn keep_editing(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(e) = self.state.editor.as_mut()
            && e.session.take_exit().is_some()
        {
            if let Some(focus) = e.return_focus.take().filter(|f| f.is_rendered(w)) {
                w.focus(&focus, cx);
            } else {
                w.focus(&self.focus, cx);
                e.focus_draft = e.session.preview.is_none();
            }
            e.sync(cx)
        }
    }
    fn edit_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.state.editor.as_ref() else {
            return;
        };
        let m = event.keystroke.modifiers;
        if e.session.confirming() {
            match event.keystroke.key.as_str() {
                "escape" => self.keep_editing(w, cx),
                "tab" => {
                    let next = if e.keep_focus.is_focused(w) {
                        &e.discard_focus
                    } else {
                        &e.keep_focus
                    };
                    w.focus(next, cx);
                }
                _ => return,
            }
            cx.stop_propagation();
            return;
        }
        match event.keystroke.key.as_str() {
            "escape" if e.search.read(cx).focus.is_focused(w) => {
                e.search.update(cx, |field, cx| field.clear(cx))
            }
            "escape" => self.dismiss_editor(w, cx),
            "tab" if !m.control && !m.platform && !m.alt => {
                if m.shift {
                    w.focus_prev(cx)
                } else {
                    w.focus_next(cx)
                }
            }
            "f" if (m.control || m.platform)
                && !m.shift
                && !m.alt
                && e.draft.is_some()
                && e.session.preview.is_none() =>
            {
                e.search.update(cx, |f, cx| f.focus_search(w, cx))
            }
            "enter" if e.search.read(cx).focus.is_focused(w) => e.find(Some(m.shift), cx),
            key if e.session.preview.is_some() => match key {
                "home" => e.changes.scroll_to(Default::default()),
                "end" => e.changes.scroll_to_end(),
                "up" => e.changes.scroll_by(px(-36.)),
                "down" => e.changes.scroll_by(px(36.)),
                "pageup" | "pagedown" => {
                    let step =
                        (e.changes.viewport_bounds().size.height * 0.9).min(px(REVIEW_OVERDRAW));
                    e.changes
                        .scroll_by(if key == "pageup" { -step } else { step })
                }
                _ => return,
            },
            _ => return,
        }
        cx.notify();
        cx.stop_propagation()
    }
    pub(in crate::workspace) fn edit_area(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let e = self.state.editor.as_mut().unwrap();
        let root = column()
            .relative()
            .size_full()
            .px(px(if self.width < 700. { 4. } else { 21. }))
            .py(px(if self.height < 600. || self.width < 700. {
                6.
            } else {
                37.
            }))
            .bg(rgb(CHROME))
            .text_color(rgb(INK))
            .text_size(px(13.))
            .line_height(px(19.))
            .when(cfg!(target_family = "wasm"), |el| el.font_family("Inter"))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::edit_key));
        if !e.session.confirming()
            && std::mem::take(&mut e.focus_draft)
            && let Some(f) = &e.draft
        {
            w.focus(&f.read(cx).focus.clone(), cx)
        }
        let review = e.session.preview.is_some();
        let narrow = self.width < 700.;
        let header = line()
            .id("yaml-target")
            .max_h(relative(0.25))
            .overflow_y_scroll()
            .flex_wrap()
            .gap(px(if narrow { 4. } else { 10. }))
            .mb(px(if narrow { 10. } else { 16. }))
            .justify_between()
            .text_color(rgb(MUTED))
            .child(
                line()
                    .min_w_0()
                    .max_w_full()
                    .flex_wrap()
                    .gap(px(10.))
                    .child(
                        div()
                            .min_w_0()
                            .text_size(px(if narrow { 19. } else { 22. }))
                            .line_height(px(27.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(INK))
                            .child(e.name.clone()),
                    )
                    .child(e.kind.clone()),
            )
            .child(
                line()
                    .max_w_full()
                    .flex_wrap()
                    .child(icon("Server"))
                    .child("Cluster")
                    .child(
                        div()
                            .min_w_0()
                            .text_color(rgb(INK))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(e.cluster.clone()),
                    )
                    .child(
                        div()
                            .when(!narrow, |el| {
                                el.ml_1().pl_2().border_l_1().border_color(rgb(LINE))
                            })
                            .child(e.scope()),
                    ),
            );
        let mut steps = line()
            .flex_wrap()
            .gap(px(if narrow { 12. } else { 22. }))
            .px(px(if narrow { 10. } else { 18. }))
            .border_b_1()
            .border_color(rgb(LINE))
            .when(narrow, |el| el.text_size(px(12.)));
        for (label, symbol, current) in [
            ("Edit YAML", "Pencil", !review),
            ("Review changes", "ListPlus", review),
        ] {
            let ink = if current { ACCENT } else { MUTED };
            steps = steps.child(
                line()
                    .py(px(if narrow { 8. } else { 13. }))
                    .text_color(rgb(ink))
                    .font_weight(FontWeight::SEMIBOLD)
                    .border_b_2()
                    .border_color(rgb(if current { ACCENT } else { WHITE }))
                    .when(!narrow, |el| el.child(icon(symbol).text_color(rgb(ink))))
                    .child(label),
            );
        }
        if e.draft.is_some() {
            let dirty = e.dirty(cx);
            steps = steps.child(
                line()
                    .ml(Length::Auto)
                    .text_size(px(if narrow { 11. } else { 12. }))
                    .text_color(rgb(if dirty { 0x865116 } else { 0x067451 }))
                    .child(div().size(px(7.)).rounded_full().bg(rgb(if dirty {
                        0xdf901f
                    } else {
                        0x067451
                    })))
                    .child(if dirty {
                        "Unsaved changes"
                    } else {
                        "No changes"
                    }),
            );
        }
        let mut content = column()
            .flex_1()
            .bg(rgb(WHITE))
            .rounded_lg()
            .border_1()
            .border_color(rgb(BORDER))
            .overflow_hidden()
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
        let editor = root.items_center().justify_center().child(
            column()
                .size_full()
                .max_w(px(1190.))
                .rounded_xl()
                .bg(rgb(BG))
                .border_1()
                .border_color(rgb(BORDER))
                .px(px(if narrow { 8. } else { 20. }))
                .pt(px(if narrow { 10. } else { 21. }))
                .pb(px(11.))
                .child(header)
                .child(content.child(e.footer(cx)))
                .child(
                    div()
                        .mt_2()
                        .text_size(px(12.))
                        .text_center()
                        .text_color(rgb(MUTED))
                        .child(if e.draft.is_some() && !review {
                            "Tab indents two spaces · Shift+Tab leaves the editor"
                        } else {
                            "\u{a0}"
                        }),
                ),
        );
        editor.when(e.session.confirming(), |el| el.child(e.discard_dialog(cx)))
    }
}

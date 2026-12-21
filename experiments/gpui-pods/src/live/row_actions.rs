//! Row actions share the inspector's authorization and confirmation session.
use super::*;

const ITEMS: [Action; 3] = [Restart, Scale, Delete];

pub(super) struct RowMenu {
    slot: usize,
    point: Point<Pixels>,
    viewport: Size<Pixels>,
    pub(super) focus: FocusHandle,
    cursor: Option<Action>,
}

impl Explorer {
    pub(crate) fn workload_column(&self) -> bool {
        cfg!(feature = "workload-actions") && self.inv.kind.as_ref().is_some_and(Session::supported)
    }

    pub(super) fn action_is_current(&self, d: &Dialog) -> bool {
        match &d.row {
            None => self.current_target(&d.target),
            Some(row) => {
                self.current_inventory()
                    && self.state.connection.as_ref().is_some_and(|id| {
                        d.target
                            .matches_row(&self.inv, row.slot, id, self.state.generation)
                    })
            }
        }
    }

    pub(crate) fn workload_button(
        &self,
        slot: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Stateful<Div>, bool) {
        let row = &self.inv.entry(slot).row;
        let uid = row.uid.clone();
        let label = format!(
            "Actions for {} in {}",
            row.name,
            row.namespace.as_deref().unwrap_or_default()
        );
        let enabled = self.current_inventory()
            && !uid.is_empty()
            && row.namespace.as_ref().is_some_and(|ns| !ns.is_empty());
        // Preserve only the last trigger across the full-screen confirmation.
        let focus = self
            .state
            .action_trigger
            .as_ref()
            .filter(|(id, _)| id == &uid)
            .map(|(_, handle)| handle.clone())
            .unwrap_or_else(|| {
                crate::table::table_focus(
                    SharedString::from(format!("workload:{uid}")).into(),
                    w,
                    cx,
                )
            });
        let focused = focus.is_focused(w);
        let active = self
            .state
            .actions
            .as_deref()
            .and_then(|d| d.row.as_ref())
            .is_some_and(|row| row.slot == slot);
        let generation = self.state.generation;
        let button = control(("row-actions", slot), label)
            .track_focus(&focus)
            .w(px(30.))
            .h(px(23.))
            .px_0()
            .border_0()
            .justify_center()
            .bg(transparent_black())
            .text_color(rgb(MUTED))
            .hover(|el| el.bg(rgb(TINT)).text_color(rgb(ACCENT)))
            .focus_visible(|el| el.bg(rgb(TINT)).text_color(rgb(ACCENT)))
            .when(active, |el| el.bg(rgb(TINT)).text_color(rgb(ACCENT)))
            .child(
                column()
                    .items_center()
                    .justify_center()
                    .children((0..3).map(|_| {
                        div()
                            .m(px(1.))
                            .size(px(2.5))
                            .rounded_full()
                            .bg(rgb(if active { ACCENT } else { MUTED }))
                    })),
            )
            .when(!active, |el| {
                el.tooltip(move |_, cx| {
                    let text = if enabled {
                        "Actions"
                    } else {
                        "Waiting for current workload data"
                    };
                    cx.new(|_| Tip(text.into())).into()
                })
            })
            .when(!enabled, inactive)
            .on_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
                cx.stop_propagation();
                if !enabled
                    || !this.workload_column()
                    || !this.current_inventory()
                    || this.state.generation != generation
                    || this.state.actions.is_some()
                    || this.state.editor.is_some()
                {
                    return;
                }
                let Some(target) = Inspection::visible(
                    &this.inv,
                    slot,
                    &uid,
                    this.state.connection.as_deref().unwrap(),
                    generation,
                ) else {
                    return;
                };
                let row = RowMenu {
                    slot,
                    point: event.position(),
                    viewport: w.viewport_size(),
                    focus: cx.focus_handle(),
                    cursor: None,
                };
                this.state.action_trigger = Some((uid.clone(), focus.clone()));
                this.start_actions(target, Some(row), w, cx)
            }));
        (button, focused)
    }

    pub(in crate::workspace) fn show_row_actions(&self) -> bool {
        self.state
            .actions
            .as_deref()
            .is_some_and(|d| d.row.is_some() && d.session.stage == Stage::Menu)
    }

    fn row_action_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let Some(dialog) = self.state.actions.as_deref_mut() else {
            return;
        };
        let Some(row) = &mut dialog.row else { return };
        let available: Vec<_> = ITEMS
            .into_iter()
            .filter(|&item| dialog.session.access(item) == Access::Allowed)
            .collect();
        let index = row
            .cursor
            .and_then(|item| available.iter().position(|&a| a == item))
            .unwrap_or(0);
        let n = available.len();
        match e.keystroke.key.as_str() {
            "escape" => self.close_actions(w, cx),
            "tab"
                if n == 0
                    || (if e.keystroke.modifiers.shift {
                        index == 0
                    } else {
                        index + 1 == n
                    }) =>
            {
                self.close_actions(w, cx)
            }
            "up" | "down" | "tab" if n > 0 => {
                let back = e.keystroke.key == "up"
                    || (e.keystroke.key == "tab" && e.keystroke.modifiers.shift);
                row.cursor = Some(
                    available[if back {
                        (index + n - 1) % n
                    } else {
                        (index + 1) % n
                    }],
                );
            }
            "enter" | "space" => {
                if let Some(action) = row.cursor {
                    self.choose_action(action, w, cx);
                }
            }
            _ => return,
        }
        cx.notify();
    }

    pub(in crate::workspace) fn row_action_menu(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if !self.show_row_actions() {
            return None;
        }
        let dialog = self.state.actions.as_deref_mut()?;
        let row = dialog.row.as_mut()?;
        if w.viewport_size() != row.viewport {
            self.close_actions(w, cx);
            return None;
        }
        let session = &dialog.session;
        // Authorization replies can arrive in any order. Never move an
        // already highlighted command when another one becomes available.
        if row.cursor.is_none() {
            row.cursor = ITEMS
                .into_iter()
                .find(|&a| session.access(a) == Access::Allowed);
        }
        let selected = row.cursor;
        let title = format!(
            "{} actions for {} in {}",
            session.kind(),
            session.name(),
            session.namespace()
        );
        let name = selected.map_or_else(|| title.clone(), |a| format!("{title}, {}", a.label()));
        let left = (f32::from(row.point.x) - 218.).clamp(6., (self.width - 238.).max(6.));
        let y = f32::from(row.point.y);
        let mut menu = column()
            .id("workload-menu")
            .role(accesskit::Role::Menu)
            .track_focus(&row.focus)
            .focus_label(name, "menu")
            .absolute()
            .left(px(left))
            .w(px(232f32.min((self.width - 12.).max(0.))))
            .max_h(px((self.height - 12.).max(0.)))
            .when(y + 240. <= self.height || y < self.height / 2., |el| {
                el.top(px((y + 15.).min((self.height - 235.).max(6.))))
            })
            .when(y + 240. > self.height && y >= self.height / 2., |el| {
                el.bottom(px((self.height - y + 15.).min((self.height - 235.).max(6.))))
            })
            .overflow_y_scroll()
            .bg(rgb(WHITE))
            .border_1()
            .border_color(rgb(LINE))
            .rounded(px(10.))
            .shadow_md()
            .p_1()
            .on_mouse_down_out(cx.listener(|this, _, w, cx| this.close_actions(w, cx)))
            .on_key_down(cx.listener(Self::row_action_key));
        for (action, glyph) in [
            (Restart, "RefreshCw"),
            (Scale, "Maximize2"),
            (Delete, "Trash2"),
        ] {
            let access = session.access(action);
            let enabled = access == Access::Allowed;
            let label = action.label();
            let color = if action == Delete { 0xa72935 } else { INK };
            let button = line()
                .id(label)
                .role(accesskit::Role::MenuItem)
                .aria_label(label)
                .w_full()
                .h(px(32.))
                .gap_2()
                .px(px(10.))
                .rounded(px(6.))
                .text_color(rgb(color))
                .when(selected == Some(action), |el| el.bg(rgb(TINT)))
                .child(icon(glyph).text_color(rgb(color)))
                .child(label)
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .when(!enabled, |el| el.opacity(0.5))
                .when(enabled, |el| {
                    el.cursor_pointer().hover(|el| el.bg(rgb(TINT))).on_click(
                        cx.listener(move |this, _, w, cx| this.choose_action(action, w, cx)),
                    )
                });
            let reason = match access {
                Access::Allowed => None,
                Access::Checking => Some("Checking permissions…".to_string()),
                Access::Unknown => {
                    Some("Could not check permissions. Reopen to retry.".to_string())
                }
                Access::Denied => Some(format!(
                    "No permission to {} this {}.",
                    label.to_lowercase(),
                    session.kind()
                )),
            };
            menu = menu.child(
                column()
                    .flex_shrink_0()
                    .when(action == Delete, |el| {
                        el.mt_1().pt_1().border_t_1().border_color(rgb(LINE))
                    })
                    .child(button)
                    .when_some(reason, |el, reason| {
                        el.child(
                            div()
                                .px(px(10.))
                                .pb(px(7.))
                                .text_size(px(12.))
                                .text_color(rgb(MUTED))
                                .child(reason),
                        )
                    }),
            );
        }
        Some(
            column()
                .absolute()
                .inset_0()
                .occlude()
                .on_scroll(cx.listener(|this, _, w, cx| this.close_actions(w, cx)))
                .child(menu),
        )
    }
}

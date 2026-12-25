//! Secret values belong only to the current disclosure. Dropping it also
//! cancels its host read, deadline and any pending clipboard feedback.
use super::*;
use gpui_pods::{
    inspection::metadata::Document,
    inventory::Column,
    live_protocol::secrets::{LIFETIME, Target, ValueText},
};
use std::rc::Rc;
use web_time::Instant;

pub(super) struct Panel {
    target: Rc<Target>,
    list: ListState,
    active: Option<Disclosure>,
    focus: FocusHandle,
    close: FocusHandle,
    autofocus: bool,
    previous_focus: Option<FocusHandle>,
}

struct Disclosure {
    index: usize,
    attempt: Rc<()>,
    started: Instant,
    revealed: Option<Revealed>,
    error: Option<&'static str>,
    _read: Task<()>,
    _deadline: Task<()>,
    #[cfg(target_family = "wasm")]
    copy: Option<Task<()>>,
}

struct Revealed {
    value: ValueText,
    document: Document,
    scroll: ListState,
}

impl Panel {
    fn replace(&mut self, next: Option<Disclosure>) {
        for item in self.active.iter().chain(next.iter()) {
            self.list.remeasure_items(item.index..item.index + 1);
        }
        self.active = next;
    }

    fn current(&self, index: usize) -> Option<&Disclosure> {
        self.active
            .as_ref()
            .filter(|d| d.index == index && d.started.elapsed() < LIFETIME)
    }
}

fn visible(w: &Window) -> bool {
    #[cfg(target_family = "wasm")]
    {
        let _ = w;
        crate::adapter::secret_visible()
    }
    #[cfg(not(target_family = "wasm"))]
    {
        w.is_window_active() && w.is_visible()
    }
}

impl Explorer {
    pub(super) fn observe_conceal(w: &mut Window, cx: &mut Context<Self>) {
        cx.observe_window_activation(w, |this, w, cx| {
            if !w.is_window_active() {
                this.hide_secret(cx);
            }
        })
        .detach();
        cx.observe_window_visibility(w, |this, visibility, _, cx| {
            if !visibility.is_visible() {
                this.hide_secret(cx);
            }
        })
        .detach();
        #[cfg(target_family = "wasm")]
        {
            let weak = cx.weak_entity();
            let mut app = cx.to_async();
            crate::adapter::observe_conceal(move || {
                let _ = weak.update(&mut app, |this, cx| {
                    this.clear_yaml_selection(cx);
                    this.hide_secret(cx);
                });
            });
        }
    }

    pub(super) fn hide_secret(&mut self, cx: &mut Context<Self>) {
        if let Some(panel) = &mut self.state.secret
            && panel.active.is_some()
        {
            panel.replace(None);
            cx.notify();
        }
    }

    fn secret_ready(&self) -> bool {
        matches!(
            self.state.watch.health,
            Health::Loaded | Health::Live | Health::Manual
        )
    }

    pub(super) fn sync_secret(&mut self, cx: &mut Context<Self>) {
        let (Some(summary), Some(connection)) =
            (self.inv.secret_summary(), self.state.connection.as_deref())
        else {
            self.state.secret = None;
            return;
        };
        let generation = self.state.generation;
        if self
            .state
            .secret
            .as_ref()
            .is_some_and(|p| p.target.matches(&self.inv, connection, generation))
        {
            if !self.secret_ready() {
                self.hide_secret(cx);
            }
            return;
        }
        let count = summary.keys.len();
        let old = self.state.secret.take();
        self.state.secret =
            Target::selected(&self.inv, connection, generation).map(|target| Panel {
                target: Rc::new(target),
                list: ListState::new(count, ListAlignment::Top, px(48.)),
                active: None,
                // On rotation, restore focus only if the previous panel had it.
                autofocus: true,
                // Several rotations may arrive in the same frame. Only the
                // last rendered panel has a handle in the window's focus tree.
                previous_focus: old.and_then(|p| {
                    if p.autofocus {
                        p.previous_focus
                    } else {
                        Some(p.focus)
                    }
                }),
                focus: cx.focus_handle(),
                close: cx.focus_handle().tab_index(0).tab_stop(true),
            });
    }

    fn toggle_secret(
        &mut self,
        owner: &Rc<Target>,
        index: usize,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = &self.state.secret else {
            return;
        };
        if !Rc::ptr_eq(&panel.target, owner) {
            return;
        }
        let hide = panel
            .current(index)
            .is_some_and(|d| d.revealed.is_some() || d.error.is_none());
        self.hide_secret(cx);
        if hide || !visible(w) || !self.secret_ready() {
            return;
        }
        let (Some(host), Some(id)) = (self.state.host.clone(), self.state.connection.as_deref())
        else {
            return;
        };
        let Some(command) = owner.request(&self.inv, id, self.state.generation, index) else {
            return;
        };
        let started = Instant::now();
        let attempt = Rc::new(());
        let expiry = attempt.clone();
        let timer = cx.background_executor().timer(LIFETIME);
        let deadline = cx.spawn(async move |weak, cx| {
            timer.await;
            let _ = weak.update(cx, |this, cx| {
                if this
                    .state
                    .secret
                    .as_ref()
                    .and_then(|p| p.active.as_ref())
                    .is_some_and(|d| Rc::ptr_eq(&d.attempt, &expiry))
                {
                    this.hide_secret(cx);
                }
            });
        });
        let token = attempt.clone();
        let read = cx.spawn(async move |weak, cx| {
            let reply = host.call(command).await;
            let _ = weak.update(cx, |this, cx| {
                if !this.secret_ready() {
                    return;
                }
                let Some(panel) = &mut this.state.secret else {
                    return;
                };
                let Some(item) = &mut panel.active else {
                    return;
                };
                if !Rc::ptr_eq(&item.attempt, &token) {
                    return;
                }
                let Some(id) = this.state.connection.as_deref() else {
                    return;
                };
                if !panel.target.matches(&this.inv, id, this.state.generation)
                    || started.elapsed() >= LIFETIME
                {
                    this.hide_secret(cx);
                    return;
                }
                if let Some(value) = reply
                    .ok()
                    .and_then(|v| ValueText::parse(v, started.elapsed()))
                {
                    let document = Document::plain(&value.text);
                    let scroll = ListState::new(document.len(), ListAlignment::Top, px(20.));
                    item.revealed = Some(Revealed {
                        value,
                        document,
                        scroll,
                    });
                } else {
                    item.error = Some("Could not reveal this key. Check access or refresh.");
                }
                panel.list.remeasure_items(index..index + 1);
                cx.notify();
            });
        });
        if let Some(panel) = &mut self.state.secret {
            panel.replace(Some(Disclosure {
                index,
                attempt,
                started,
                revealed: None,
                error: None,
                _read: read,
                _deadline: deadline,
                #[cfg(target_family = "wasm")]
                copy: None,
            }));
        }
        cx.notify();
    }

    fn copy_secret(&mut self, token: &Rc<()>, w: &Window, cx: &mut Context<Self>) {
        if !visible(w) || !self.secret_ready() {
            return;
        }
        let Some(panel) = &mut self.state.secret else {
            return;
        };
        let Some(id) = self.state.connection.as_deref() else {
            return;
        };
        if !panel.target.matches(&self.inv, id, self.state.generation) {
            return;
        }
        let Some(item) = &mut panel.active else {
            return;
        };
        if !Rc::ptr_eq(token, &item.attempt) || item.started.elapsed() >= LIFETIME {
            return;
        }
        let Some(data) = &item.revealed else {
            return;
        };
        #[cfg(not(target_family = "wasm"))]
        cx.write_to_clipboard(ClipboardItem::new_string(data.value.text.clone()));
        #[cfg(target_family = "wasm")]
        {
            let token = token.clone();
            let text = data.value.text.clone();
            let started = item.started;
            item.copy = Some(cx.spawn(async move |weak, cx| {
                if started.elapsed() >= LIFETIME {
                    return;
                }
                let failed = crate::adapter::copy_text(&text).await.is_err();
                let _ = weak.update(cx, |this, cx| {
                    let Some(panel) = &mut this.state.secret else {
                        return;
                    };
                    let Some(item) = &mut panel.active else {
                        return;
                    };
                    if !Rc::ptr_eq(&item.attempt, &token) {
                        return;
                    }
                    item.error = failed.then_some("Could not copy to the clipboard.");
                    panel.list.remeasure_items(item.index..item.index + 1);
                    cx.notify();
                });
            }));
        }
    }

    pub(super) fn secret_details(
        &mut self,
        slot: usize,
        width: f32,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        if !visible(w) {
            self.hide_secret(cx);
        }
        let entry = self.inv.entry(slot);
        let row = &entry.row;
        let identity = format!(
            "{}/{}",
            row.namespace.as_deref().unwrap_or_default(),
            row.name
        );
        let root = column()
            .relative()
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(BORDER))
            .bg(rgb(WHITE))
            .when(self.state.expanded, |el| el.flex_1())
            .when(!self.state.expanded, |el| {
                el.h(px(self.panel_height())).child(self.divider(true, cx))
            });
        let Some(panel) = &mut self.state.secret else {
            return root.child("Secret summary unavailable. Refresh to retry.");
        };
        if std::mem::take(&mut panel.autofocus)
            && panel
                .previous_focus
                .take()
                .is_none_or(|focus| focus.contains_focused(w, cx))
        {
            w.focus(&panel.close, cx);
        }
        let close = control("close-secret", "Close details")
            .track_focus(&panel.close)
            .border_0()
            .child(icon("X"))
            .on_click(cx.listener(|this, _, w, cx| {
                this.close();
                w.focus(&this.focus, cx);
                cx.notify();
            }));
        let count = self.inv.secret_summary().unwrap().keys.len();
        let caption = format!(
            "{} · {count} {}",
            entry.value(Column::Config(0)),
            if count == 1 { "key" } else { "keys" }
        );
        let rows = panel.list.clone();
        let compact = width <= 600.;
        let identity_tip = identity.clone();
        let heading = line()
            .h(px(42.))
            .px_3()
            .child(
                div()
                    .id("secret-identity")
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(identity)
                    .tooltip(move |_, cx| cx.new(|_| Tip(identity_tip.clone())).into()),
            )
            .child(close);
        let region = Scroll::List(rows.clone()).with_keys(
            column()
                .id("secret-keys")
                .flex_1()
                .w_full()
                .aria_label("Secret keys"),
            cx,
        );
        root.child(
            column()
                .flex_1()
                .id("secret-details")
                .track_focus(&panel.focus)
                .aria_label("Secret details")
                .child(heading)
                .child(
                    line()
                        .h(px(32.))
                        .px_3()
                        .text_color(rgb(MUTED))
                        .child(caption),
                )
                .child(
                    region.child(
                        list(
                            rows,
                            cx.processor(move |this, i, _, cx| this.secret_row(i, compact, cx)),
                        )
                        .flex_1()
                        .w_full(),
                    ),
                ),
        )
    }

    fn secret_row(&self, index: usize, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let Some(panel) = &self.state.secret else {
            return div().into_any_element();
        };
        let Some(key) = self.inv.secret_summary().and_then(|s| s.keys.get(index)) else {
            return div().into_any_element();
        };
        let active = panel.current(index);
        let result = active.and_then(|d| d.revealed.as_ref());
        let label = if result.is_some() {
            "Hide"
        } else if active.is_some_and(|d| d.error.is_none()) {
            "Cancel"
        } else {
            "Reveal"
        };
        let owner = panel.target.clone();
        let toggle = control(("secret-toggle", index), format!("{label} {key}")).child(label);
        let mut actions = line().child(if self.secret_ready() {
            toggle.on_click(
                cx.listener(move |this, _, w, cx| this.toggle_secret(&owner, index, w, cx)),
            )
        } else {
            inactive(toggle)
        });
        let mut body = column()
            .min_w_0()
            .when(compact, |el| el.w_full())
            .when(!compact, |el| el.flex_1());
        if let Some(value) = result {
            let token = active.unwrap().attempt.clone();
            actions = actions.child(
                control(("secret-copy", index), format!("Copy {key}"))
                    .child("Copy")
                    .on_click(cx.listener(move |this, _, w, cx| this.copy_secret(&token, w, cx))),
            );
            if value.value.binary {
                body = body.child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(MUTED))
                        .child("Binary (base64)"),
                );
            }
            if value.document.len() == 1 {
                // Keep short values in the outer list's keyboard scroll region.
                body = body.child(chunk(&value.value.text));
            } else {
                let scroll = value.scroll.clone();
                body = body.child(
                    Scroll::List(scroll.clone())
                        .with_keys(column().id(("secret-text", index)).w_full(), cx)
                        .child(
                            list(
                                scroll,
                                cx.processor(move |this, i, _, _| {
                                    let text = this
                                        .state
                                        .secret
                                        .as_ref()
                                        .and_then(|p| p.current(index))
                                        .and_then(|a| a.revealed.as_ref())
                                        .and_then(|r| r.document.display_chunk(&r.value.text, i))
                                        .unwrap_or_default();
                                    chunk(text).into_any_element()
                                }),
                            )
                            .w_full()
                            .h(px(138.))
                            .flex_shrink_0(),
                        ),
                );
            }
        } else {
            body = body.child(div().text_color(rgb(MUTED)).child("••••••"));
        }
        if let Some(error) = active.and_then(|d| d.error) {
            body = body.child(
                div()
                    .text_color(rgb(ACCENT))
                    .whitespace_normal()
                    .child(error),
            );
        }
        let tip = key.clone();
        div()
            .id(("secret-key", index))
            .role(accesskit::Role::Group)
            .aria_label(key.clone())
            .flex()
            .items_start()
            .w_full()
            .px_3()
            .py_2()
            .gap_2()
            .border_t_1()
            .border_color(rgb(LINE))
            .when(compact, |el| el.flex_col())
            .child(
                div()
                    .id(("secret-name", index))
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(compact, |el| el.w_full())
                    .when(!compact, |el| el.w(relative(0.30)))
                    .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
                    .child(key.clone()),
            )
            .child(body)
            .child(actions)
            .into_any_element()
    }
}

fn chunk(text: &str) -> Div {
    div()
        .w_full()
        .min_h(px(18.))
        .text_size(px(13.))
        .whitespace_normal()
        .child(text.to_owned())
}

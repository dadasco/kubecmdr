//! A namespace discovery request belongs to a single open picker. Closing
//! the menu drops its stream even if a partial snapshot is still arriving.
use super::*;
use gpui_pods::namespaces::{Cursor, Discovery, Options};
use std::rc::Rc;

const ROW_HEIGHT: f32 = 28.;

pub(super) struct Picker {
    options: Options,
    scroll: UniformListScrollHandle,
    token: Rc<()>,
    task: Option<Task<()>>,
}
impl Picker {
    // A wheel gesture can move the focused checkbox out of the virtual list.
    // In that case the first activation only brings the choice back into view.
    fn reveal_hidden_row(&self) -> bool {
        let Cursor::Row(index) = self.options.cursor() else {
            return false;
        };
        let visible = {
            let scroll = self.scroll.0.borrow();
            let y = px(index as f32 * ROW_HEIGHT) + scroll.base_handle.offset().y;
            scroll.last_item_size.is_some_and(|size| {
                y >= px(-0.5) && y + px(ROW_HEIGHT) <= size.item.height + px(0.5)
            })
        };
        if !visible {
            self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        }
        !visible
    }

    pub(super) fn focus_search(&mut self) {
        self.options.focus_search();
    }
    pub(super) fn filter(&mut self, text: &str) {
        if self.options.filter(text) {
            self.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
        }
    }
}

pub(super) async fn discover_names(
    host: Host,
    id: &str,
    kind: Kind,
    generation: u64,
    active_only: bool,
) -> Option<Vec<String>> {
    let request = subscription(id, &kind, &[], generation);
    let mut stream = host.view(request, kind.clone(), vec![]).ok()?;
    let mut inv = Inventory::connected(generation, kind, vec![]);
    let mut watch = Watch::new(generation);
    while let Some(packet) = stream.next().await {
        if matches!(packet.payload, Payload::End) || !watch.accept(packet, &mut inv) {
            return None;
        }
        if inv.has_snapshot() {
            if active_only {
                return Some(
                    inv.visible
                        .iter()
                        .filter_map(|&slot| {
                            let row = &inv.entry(slot).row;
                            (row.status == "Active" && gpui_pods::namespaces::valid(&row.name))
                                .then(|| row.name.clone())
                        })
                        .collect(),
                );
            }
            return inv.into_namespace_names();
        }
    }
    None
}

impl Explorer {
    pub(in crate::workspace) fn sync_namespaces(&mut self, cx: &mut Context<Self>) {
        if self.menu != Some(Menu::Namespace) {
            self.state.namespaces = None;
            return;
        }
        let mut picker = Picker {
            options: Options::new(Discovery::Loading, &self.state.scope),
            scroll: UniformListScrollHandle::new(),
            token: Rc::new(()),
            task: None,
        };
        let kind = self
            .state
            .catalog
            .kinds
            .iter()
            .find(|k| k.namespaces())
            .cloned();
        if let (Some(kind), Some(host), Some(id)) =
            (kind, self.state.host.clone(), self.state.connection.clone())
        {
            let generation = self.state.generation;
            let token = picker.token.clone();
            picker.task = Some(cx.spawn(async move |weak, cx| {
                let names = discover_names(host, &id, kind, generation, false).await;
                let _ = weak.update_in(cx, |this, w, cx| {
                    if this.state.connection.as_ref() == Some(&id)
                        && let Some(p) = &mut this.state.namespaces
                        && Rc::ptr_eq(&p.token, &token)
                    {
                        p.options.finish(names);
                        if let Cursor::Row(i) = p.options.cursor() {
                            p.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
                        } else {
                            p.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
                            if p.options.cursor() == Cursor::Search
                                && this.state.popup_focus.is_focused(w)
                            {
                                w.focus(&this.state.namespace_search.read(cx).focus.clone(), cx);
                            }
                        }
                        cx.notify();
                    }
                });
            }));
        } else {
            picker.options.finish(None);
        }
        self.state.namespaces = Some(picker);
    }

    pub(in crate::workspace) fn select_namespaces(&mut self, scope: &[String]) {
        if let Some(p) = &mut self.state.namespaces
            && p.options.select(scope)
        {
            p.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
        }
    }
    pub(in crate::workspace) fn namespace_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = event.keystroke.key.as_str();
        if self.menu.is_none()
            && self.state.namespace_trigger.is_focused(w)
            && matches!(key, "up" | "down")
        {
            self.toggle(Menu::Namespace, w, cx);
            return true;
        }
        if self.menu != Some(Menu::Namespace) {
            return false;
        }
        let Some(p) = &mut self.state.namespaces else {
            return false;
        };
        let backwards = event.keystroke.modifiers.shift;
        let exit = match key {
            "escape" => true,
            "tab" if backwards && p.options.cursor() == Cursor::Search => true,
            "up" | "down" | "tab" => {
                let cursor = p
                    .options
                    .step(key == "down" || (key == "tab" && !backwards));
                if let Cursor::Row(index) = cursor {
                    p.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
                }
                key == "tab" && !backwards && cursor == Cursor::Search
            }
            "space" if p.options.cursor() == Cursor::Search => return false,
            "enter" | "space" if p.reveal_hidden_row() => return true,
            "enter" | "space" => {
                if let Some(name) = p.options.chosen().map(str::to_owned) {
                    self.choose_ns(name, cx);
                }
                false
            }
            _ => return false,
        };
        if exit {
            self.menu = None;
            self.sync_namespaces(cx);
            if key == "tab" && !backwards {
                w.focus(&self.search.read(cx).focus.clone(), cx);
            } else {
                w.focus(&self.state.namespace_trigger, cx);
            }
        } else if self
            .state
            .namespaces
            .as_ref()
            .is_some_and(|p| p.options.cursor() == Cursor::Search)
        {
            w.focus(&self.state.namespace_search.read(cx).focus.clone(), cx);
        } else {
            // Virtual rows can leave the viewport. Keep keyboard focus on their stable parent.
            w.focus(&self.state.popup_focus, cx);
        }
        true
    }

    #[cfg(target_family = "wasm")]
    pub(in crate::workspace) fn namespace_focus(&self, query: &crate::web_focus::DescribeFocus) {
        let Some(p) = &self.state.namespaces else {
            return;
        };
        let (name, checked) = match p.options.cursor() {
            Cursor::Search => return,
            Cursor::All => ("All namespaces", self.state.scope.is_empty()),
            Cursor::Row(index) => {
                let Some(row) = p.options.row(index) else {
                    return;
                };
                if row.manual {
                    query.label(row.name, "use typed namespace");
                    return;
                }
                (row.name, row.selected)
            }
        };
        query.label(name, if checked { "checked" } else { "unchecked" });
    }

    fn namespace_button(
        &self,
        name: &str,
        active: bool,
        manual: bool,
        highlighted: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let name = name.to_owned();
        let label = if name.is_empty() {
            "All namespaces".to_owned()
        } else if manual {
            format!("Use “{name}”")
        } else {
            name.clone()
        };
        let full = SharedString::from(label);
        let mut button = line()
            .id(SharedString::from(format!("ns-{name}")))
            .aria_label(full.clone())
            .cursor_pointer()
            .h(px(ROW_HEIGHT))
            .w_full()
            .gap(px(7.))
            .px(px(5.))
            .rounded(px(7.))
            .border_1()
            .border_color(transparent_black())
            .when(highlighted, |b| {
                b.aria_active_descendant().border_color(rgb(ACCENT))
            })
            .when(active, |b| b.bg(rgb(TINT)).text_color(rgb(ACCENT)))
            .hover(|b| b.bg(rgb(TINT)).text_color(rgb(ACCENT)))
            .map(|b| {
                if manual {
                    b.role(accesskit::Role::Button)
                } else {
                    b.role(accesskit::Role::CheckBox)
                        .aria_toggled(if active {
                            accesskit::Toggled::True
                        } else {
                            accesskit::Toggled::False
                        })
                        .child(
                            line()
                                .justify_center()
                                .size(px(15.))
                                .rounded(px(3.))
                                .border_1()
                                .border_color(rgb(MUTED))
                                .bg(rgb(WHITE))
                                .when(active, |b| {
                                    b.bg(rgb(ACCENT))
                                        .border_color(rgb(ACCENT))
                                        .child(icon("Check").size(px(13.)).text_color(rgb(WHITE)))
                                }),
                        )
                }
            })
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(full.clone()),
            )
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(move |this, _, w, cx| {
                this.choose_ns(name.clone(), cx);
                w.focus(&this.state.namespace_search.read(cx).focus.clone(), cx);
            }));
        if full.len() > 23 {
            button = button.tooltip(move |_, cx| cx.new(|_| Tip(full.to_string())).into());
        }
        button
    }
    pub(in crate::workspace) fn namespace_options(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(p) = &self.state.namespaces else {
            return div().into_any_element();
        };
        let message = match p.options.discovery {
            Discovery::Loading => "Loading namespaces…",
            Discovery::Denied => "Cannot list namespaces. Type a name and press Enter.",
            Discovery::Loaded
                if !p.options.has_matches()
                    && self.state.namespace_search.read(cx).text.trim().is_empty() =>
            {
                "No namespaces found."
            }
            Discovery::Loaded if !p.options.has_matches() => "No matching namespaces.",
            Discovery::Loaded => "",
        };
        let count = p.options.len();
        let mut out = column()
            .child(self.namespace_button(
                "",
                self.state.scope.is_empty(),
                false,
                p.options.cursor() == Cursor::All,
                cx,
            ))
            .child(
                div()
                    .mt(px(3.))
                    .mb(px(3.))
                    .h(px(1.))
                    .bg(rgb(LINE))
                    .flex_shrink_0(),
            );
        if !message.is_empty() {
            out = out.child(
                div()
                    .px_2()
                    .py_1()
                    .text_size(px(12.))
                    .text_color(rgb(MUTED))
                    .child(message),
            );
        }
        if count > 0 {
            let notice = if message.is_empty() { 0. } else { 42. };
            let height = ((self.height - 100.).min(440.) - 80. - notice)
                .max(ROW_HEIGHT)
                .min(ROW_HEIGHT * count as f32);
            out = out.child(
                uniform_list(
                    "namespace-options",
                    count,
                    cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                        let Some(p) = &this.state.namespaces else {
                            return Vec::new();
                        };
                        range
                            .filter_map(|index| {
                                p.options.row(index).map(|row| {
                                    this.namespace_button(
                                        row.name,
                                        row.selected,
                                        row.manual,
                                        p.options.cursor() == Cursor::Row(index),
                                        cx,
                                    )
                                })
                            })
                            .collect()
                    }),
                )
                .track_scroll(&p.scroll)
                .h(px(height))
                .w_full()
                .min_h_0(),
            );
        }
        out.into_any_element()
    }
}

//! A namespace discovery request belongs to a single open picker. Closing
//! the menu drops its stream even if a partial snapshot is still arriving.
use super::*;
use gpui_pods::namespaces::{Discovery, Options};
use std::rc::Rc;

pub(super) struct Picker {
    options: Options,
    scroll: UniformListScrollHandle,
    token: Rc<()>,
    task: Option<Task<()>>,
}
impl Picker {
    pub(super) fn blur(&mut self) {
        self.options.highlight = None;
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
                let _ = weak.update(cx, |this, cx| {
                    if this.state.connection.as_ref() == Some(&id)
                        && let Some(p) = &mut this.state.namespaces
                        && Rc::ptr_eq(&p.token, &token)
                    {
                        p.options.finish(names);
                        p.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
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
        if self.menu != Some(Menu::Namespace) || !self.picker.read(cx).focus.is_focused(w) {
            return false;
        }
        let Some(p) = &mut self.state.namespaces else {
            return false;
        };
        let key = event.keystroke.key.as_str();
        match key {
            "up" | "down" => {
                if let Some(index) = p.options.step(key == "down") {
                    p.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
                }
            }
            "enter" => {
                if let Some(name) = p.options.chosen().map(str::to_owned) {
                    self.choose_ns(name, cx)
                }
            }
            _ => return false,
        }
        true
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
        let mut button = control(SharedString::from(format!("ns-{name}")), full.clone())
            .border_color(rgb(if highlighted { ACCENT } else { WHITE }))
            .w_full()
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(full.clone()),
            )
            .when(active, |el| el.bg(rgb(TINT)).child(icon("Check")))
            .on_click(cx.listener(move |this, _, w, cx| {
                this.choose_ns(name.clone(), cx);
                w.focus(&this.picker.read(cx).focus.clone(), cx);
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
                if p.options.is_empty() && self.picker.read(cx).text.trim().is_empty() =>
            {
                "No namespaces found."
            }
            Discovery::Loaded if p.options.is_empty() => "No matching namespaces.",
            Discovery::Loaded => "",
        };
        let count = p.options.len();
        let mut out = column().mt_1().child(self.namespace_button(
            "",
            self.state.scope.is_empty(),
            false,
            false,
            cx,
        ));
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
            let height = (self.height - 220.)
                .clamp(28., 290.)
                .min(28. * count as f32);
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
                                        p.options.highlight == Some(index),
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

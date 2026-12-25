use super::*;
use gpui_pods::{
    inventory::flux::{Object, STATES},
    status::{Status, Tone},
};

fn tone(label: &str) -> Tone {
    match label {
        "Suspended" | "Reconciling" => Tone::Warning,
        _ => Status::phase(label).tone(),
    }
}
fn note(s: &str, warning: bool) -> Div {
    line()
        .px_3()
        .w_full()
        .overflow_hidden()
        .text_color(rgb(if warning { 0x884109 } else { MUTED }))
        .when(warning, |el| el.bg(rgb(0xfff7e6)))
        .child(clipped_label("note", s))
}
fn secondary(id: &'static str, text: &str) -> Stateful<Div> {
    clipped_label(id, text)
        .text_size(px(12.))
        .text_color(rgb(MUTED))
}
impl Explorer {
    pub(in crate::workspace) fn flux_toolbar(
        &self,
        bar: Div,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        bar.child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .text_size(px(12.))
                .text_color(rgb(MUTED))
                .child("All namespaces"),
        )
        .child(
            control("refresh-flux", "Refresh")
                .child(icon("RefreshCw"))
                .when(!compact, |el| el.child("Refresh"))
                .on_click(cx.listener(|this, _, _, cx| this.refresh_flux(cx))),
        )
    }

    pub(in crate::workspace::connected) fn flux_area(
        &mut self,
        area: Div,
        width: f32,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        if self.state.flux.as_ref().is_some_and(|v| v.graph.is_some()) {
            return self.graph_area(area, width, w, cx);
        }
        let mut area = area.min_w_0().child(self.toolbar(cx));
        let view = self.state.flux.as_mut().unwrap();
        let tree = &view.tree;
        if !self.state.expanded {
            let mut counts = line()
                .flex_wrap()
                .w_full()
                .p_2()
                .bg(rgb(BG))
                .border_b_1()
                .border_color(rgb(LINE))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Flux objects"),
                );
            for (name, count) in STATES.into_iter().zip(tree.counts) {
                counts = counts.child(colored_badge(&format!("{name}  {count}"), tone(name), None));
            }
            area = area.child(counts);
            if tree.loading() {
                area = area.child(note("Loading Flux objects…", false).h(px(26.)));
            }
            if tree.stale() {
                area = area.child(note("Stale results", true).h(px(26.)));
            }
            if tree.failed() {
                area = area
                    .child(note("Failed to load Flux objects. Refresh to retry.", true).h(px(26.)));
            }
            if tree.lines.is_empty() && !tree.failed() && !tree.loading() {
                area = area.child(note("No Flux objects found.", false).h(px(42.)));
            }
            let compact = width < 610.;
            let height = px(if compact { 72. } else { 50. });
            // Keep the first visible resource anchored when switching row heights.
            if view.height > px(0.) && view.height != height {
                let top = -view.scroll.0.borrow().base_handle.offset().y / view.height;
                if view.scroll.is_scrolled_to_end() == Some(true) {
                    view.scroll.scroll_to_item_strict(
                        tree.lines.len().saturating_sub(1),
                        ScrollStrategy::Bottom,
                    );
                } else {
                    view.scroll
                        .scroll_to_item_strict(top as usize, ScrollStrategy::Top);
                }
            }
            view.height = height;
            let rows = uniform_list(
                "flux-rows",
                tree.lines.len(),
                cx.processor(move |this, range: std::ops::Range<usize>, w, cx| {
                    let view = this.state.flux.as_ref().unwrap();
                    range
                        .map(|pos| {
                            let Some(row) = view.tree.lines.get(pos) else {
                                return div().h(height).into_any_element();
                            };
                            let cell = match row {
                                Line::Object(e) => {
                                    return this
                                        .flux_object(view, e, width, compact, w, cx)
                                        .h(height)
                                        .into_any_element();
                                }
                                Line::Warning(s) => note(s, true),
                                Line::Note(s) => note(s, false),
                                Line::Unlinked => line()
                                    .px_3()
                                    .child(div().font_weight(FontWeight::BOLD).child("Unlinked"))
                                    .child(secondary(
                                        "unlinked",
                                        "No reachable source or a circular reference.",
                                    )),
                            };
                            cell.id(("flux-note", pos)).h(height).into_any_element()
                        })
                        .collect()
                }),
            )
            .w_full()
            .flex_1()
            .min_h_0()
            .track_scroll(&view.scroll);
            area = area.child(
                column()
                    .id("flux-list")
                    .track_focus(&view.focus)
                    .role(accesskit::Role::Tree)
                    .aria_label(
                        "Flux objects. Arrow keys navigate and expand. Enter opens details. G opens a graph.",
                    )
                    .flex_1()
                    .overflow_hidden()
                    .child(rows),
            );
        }
        if let Some(slot) = self.inv.selected() {
            area = area.child(self.live_details(slot, width, w, cx));
        }
        area
    }

    fn flux_object(
        &self,
        view: &Browse,
        e: &Object,
        width: f32,
        compact: bool,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let row = &e.node.row;
        let catalog = &self.state.catalog.kinds;
        let kind = catalog
            .iter()
            .find(|k| k.id == e.node.resource)
            .map_or(e.node.resource.as_str(), |k| k.kind.as_str());
        let available = e.node.resource(catalog).is_some();
        let focused = view.focus.is_focused(w) && view.cursor.as_ref() == Some(&e.path);
        let selected = self
            .inv
            .selected()
            .is_some_and(|i| self.inv.entry(i).row.uid == row.uid);
        let indent = if compact { 14. } else { 24. };
        let pad = (e.depth as f32 * indent).min((width * 0.25).max(0.));
        let mut root = line()
            .id(SharedString::from(format!("flux:{}", e.path)))
            .role(accesskit::Role::TreeItem)
            .aria_label(format!(
                "{kind} {} {} {}",
                row.name,
                row.namespace.as_deref().unwrap_or("Cluster-wide"),
                row.status
            ))
            .w_full()
            .gap_0()
            .px_2()
            .overflow_hidden()
            .whitespace_nowrap()
            .border_b_1()
            .border_color(rgb(LINE))
            .hover(|el| el.bg(rgb(TINT)))
            .when(focused || selected, |el| el.bg(rgb(TINT)))
            .when(focused, |el| el.border_color(rgb(ACCENT)));
        if e.depth > 0 {
            root = root.child(
                div()
                    .w(px(pad))
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .h_full()
                    .child(
                        div()
                            .w(px(indent - 6.))
                            .h(relative(0.5))
                            .border_l_1()
                            .border_b_1()
                            .rounded_bl_md()
                            .border_color(rgb(BORDER)),
                    ),
            );
        }
        let toggle = line().w(px(28.)).justify_center().h_full();
        if e.toggle {
            let path = e.path.clone();
            root = root.child(
                toggle
                    .id("toggle")
                    .cursor_pointer()
                    .role(accesskit::Role::Button)
                    .aria_label(format!(
                        "{} {}",
                        if e.open { "Collapse" } else { "Expand" },
                        row.name
                    ))
                    .child(
                        icon(if e.open {
                            "ChevronDown"
                        } else {
                            "ChevronRight"
                        })
                        .size(px(15.)),
                    )
                    .on_click(
                        cx.listener(move |this, _, w, cx| this.activate_flux(&path, true, w, cx)),
                    ),
            );
        } else {
            root = root.child(toggle);
        }
        let mut name = clipped_label("name", &row.name).font_weight(FontWeight::SEMIBOLD);
        if available {
            let path = e.path.clone();
            name = name
                .cursor_pointer()
                .role(accesskit::Role::Button)
                .aria_label(row.name.clone())
                .text_color(rgb(ACCENT))
                .hover(|el| el.underline())
                .on_click(
                    cx.listener(move |this, _, w, cx| this.activate_flux(&path, false, w, cx)),
                );
        }
        let identity = column()
            .flex_1()
            .px_1()
            .child(secondary(
                "kind",
                &if e.cycle {
                    format!("{kind} · Cycle reference")
                } else {
                    kind.to_owned()
                },
            ))
            .child(name);
        let ns = row.namespace.as_deref().unwrap_or("Cluster-wide");
        let revision = e.node.revision.as_deref();
        let health = column()
            .w(relative(if compact { 0.39 } else { 0.27 }))
            .items_start()
            .px_1()
            .child(colored_badge(&row.status, tone(&row.status), None))
            .when_some(
                e.node.reason.as_deref().filter(|s| *s != row.status),
                |el, s| el.child(secondary("reason", s)),
            );
        let root = if compact {
            let mut meta = ns.to_owned();
            if let Some(r) = revision {
                meta.push_str(" · ");
                meta.push_str(r);
            }
            root.child(
                column()
                    .flex_1()
                    .child(line().w_full().child(identity).child(health))
                    .child(secondary("meta", &meta).px_1()),
            )
        } else {
            root.child(identity)
                .child(
                    column()
                        .w(relative(0.28))
                        .px_1()
                        .child(clipped_label("namespace", ns))
                        .when_some(revision, |el, r| el.child(secondary("revision", r))),
                )
                .child(health)
        };
        if !e.cycle && e.node.graph_root(catalog) {
            let path = e.path.clone();
            root.child(
                control("show-graph", format!("Graph for {ns}/{}", row.name))
                    .child("Graph")
                    .text_color(rgb(ACCENT))
                    .on_click(cx.listener(move |this, _, w, cx| this.open_graph(&path, w, cx))),
            )
        } else {
            root.child(div().flex_shrink_0().w(px(if compact { 0. } else { 63. })))
        }
    }
}

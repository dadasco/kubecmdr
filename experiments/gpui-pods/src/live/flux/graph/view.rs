use super::*;
use gpui_pods::status::Status;

fn icon_button(id: &'static str, label: &'static str, name: &'static str) -> Stateful<Div> {
    control(id, label)
        .px_1()
        .w(px(28.))
        .justify_center()
        .child(icon(name))
        .tooltip(move |_, cx| cx.new(|_| Tip(label.into())).into())
}
impl Session {
    fn warning(&self) -> Option<&'static str> {
        if self.removed() {
            return Some("This resource was removed or replaced.");
        }
        let title = if self.failure.is_some() {
            if self.source.is_some() {
                "Stale graph · Refresh to retry"
            } else {
                "Graph unavailable · Check access and refresh"
            }
        } else if !self.graph.warnings.is_empty() {
            "Partial graph"
        } else {
            return None;
        };
        Some(title)
    }
}
impl Explorer {
    pub(in crate::workspace::connected::flux) fn graph_area(
        &mut self,
        area: Div,
        width: f32,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut area = area.min_w_0();
        let compact = width < 715.;
        let view = self.state.flux.as_ref().unwrap();
        let s = view.graph.as_ref().unwrap();
        let root = &s.root;
        let kind = root
            .resource(&self.state.catalog.kinds)
            .map_or("FluxCD", |k| k.kind.as_str());
        let title = format!(
            "{} · {}/{}",
            kind,
            root.row.namespace.as_deref().unwrap_or_default(),
            root.row.name
        );
        let mut head = line()
            .w_full()
            .h(px(42.))
            .px_2()
            .border_b_1()
            .border_color(rgb(LINE))
            .child(
                control("back-flux", "Back to FluxCD")
                    .child(icon("ArrowLeft"))
                    .child("Back")
                    .on_click(cx.listener(|this, _, w, cx| this.back_tree(w, cx))),
            )
            .child(
                clipped_label("graph-title", &title)
                    .flex_1()
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD),
            );
        if let Some(source) = &s.source {
            head = head.child(badge(Status::phase(&source.root.row.status)));
        }
        if !s.removed() {
            head = head.child(
                control("refresh-graph", "Refresh graph")
                    .child(icon("RefreshCw"))
                    .when(!compact, |el| {
                        el.child(if s.pending.is_empty() {
                            "Refresh"
                        } else {
                            "Refreshing…"
                        })
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.refresh_graph(cx))),
            );
        }
        area = area.child(head);
        if !self.state.expanded {
            let mut height = self.height - crate::HEADER_HEIGHT - 42.;
            if self.inv.selected().is_some() {
                height -= self.panel_height();
            }
            if let Some(title) = s.warning() {
                let count = s.graph.warnings.len();
                let h = 24. * (1 + count.min(3)) as f32;
                height -= h;
                let rows = uniform_list(
                    "graph-warnings",
                    count + 1,
                    cx.processor(move |this, range: std::ops::Range<usize>, _, _| {
                        let s = this.state.flux.as_ref().unwrap().graph.as_ref().unwrap();
                        range
                            .map(|i| {
                                let text = if i == 0 {
                                    title
                                } else {
                                    &s.graph.warnings[i - 1]
                                };
                                line()
                                    .id(("graph-issue", i))
                                    .w_full()
                                    .px_3()
                                    .h(px(24.))
                                    .child(clipped_label("issue", text))
                                    .when(i == 0, |el| el.font_weight(FontWeight::SEMIBOLD))
                            })
                            .collect()
                    }),
                )
                .h(px(h))
                .w_full()
                .flex_shrink_0()
                .bg(rgb(0xfff7e6))
                .text_color(rgb(0x884109));
                area = area.child(rows);
            }
            if s.graph.items.is_empty() {
                let message = if s.pending.contains_key(&None) {
                    "Loading graph…"
                } else if s.source.is_some() && s.graph.warnings.is_empty() && !s.graph.truncated {
                    "No applied resources in this inventory."
                } else {
                    ""
                };
                area = area.child(div().flex_1().p_3().text_color(rgb(MUTED)).child(message));
            } else {
                let controls_h = if compact { 78. } else { 44. };
                let legend = height - controls_h > 206.;
                let stage_h = (height - controls_h - if legend { 30. } else { 0. }).max(60.);
                area = area.child(self.graph_filters(s, width, controls_h, cx));
                let s = self.graph_mut().unwrap();
                if s.fit {
                    s.camera = Camera::fit(&s.diagram, width, stage_h);
                } else if s.size != (width, stage_h) {
                    s.camera.x += (width - s.size.0) * 0.5;
                    s.camera.y += (stage_h - s.size.1) * 0.5;
                    s.camera.constrain(&s.diagram, width, stage_h);
                }
                s.size = (width, stage_h);
                area = area.child(self.graph_stage(cx));
                if legend {
                    area = area.child(
                        line()
                            .h(px(30.))
                            .w_full()
                            .px_2()
                            .text_size(px(12.))
                            .text_color(rgb(MUTED))
                            .border_t_1()
                            .border_color(rgb(LINE))
                            .child(div().w(px(18.)).h(px(2.)).bg(rgb(ACCENT)))
                            .child("Ownership")
                            .child(div().w(px(18.)).h(px(2.)).bg(rgb(0x779099)))
                            .child("Reference")
                            .child(
                                div()
                                    .border_1()
                                    .border_color(rgb(BORDER))
                                    .px_1()
                                    .child("External"),
                            )
                            .child(clipped_label(
                                "traffic",
                                "Selector matches do not confirm live traffic.",
                            )),
                    );
                }
            }
        }
        if let Some(slot) = self.inv.selected() {
            area = area.child(self.live_details(slot, width, w, cx));
        }
        area
    }
    fn graph_filters(&self, s: &Session, width: f32, height: f32, cx: &mut Context<Self>) -> Div {
        let compact = width < 715.;
        let choices = |which: Choice, label: &str, default: &'static str| {
            let text = if label.is_empty() { default } else { label };
            control(default, default)
                .w(px(if compact {
                    (width * 0.28).clamp(84., 140.)
                } else {
                    131.
                }))
                .when(s.picker == Some(which), |el| el.border_color(rgb(ACCENT)))
                .child(clipped_label("choice", text).flex_1())
                .child(icon("ChevronDown").size(px(13.)))
                .on_click(cx.listener(move |this, _, w, cx| this.graph_choice(which, w, cx)))
        };
        let search = div().min_w_0().flex_1().child(self.search.clone());
        let nav = line()
            .child(clipped_label(
                "graph-count",
                &format!("{} of {}", s.matches.len(), s.graph.items.len()),
            ))
            .child(
                icon_button("prev-graph", "Previous match", "ChevronLeft")
                    .on_click(cx.listener(|this, _, _, cx| this.jump_graph(true, cx))),
            )
            .child(
                icon_button("next-graph", "Next match", "ChevronRight")
                    .on_click(cx.listener(|this, _, _, cx| this.jump_graph(false, cx))),
            )
            .child(
                icon_button("clear-graph", "Clear filters", "X")
                    .on_click(cx.listener(|this, _, _, cx| this.clear_graph_filters(cx))),
            );
        let pickers = line()
            .child(choices(Choice::Kind, &s.filter.kind, "All kinds"))
            .child(choices(Choice::Status, &s.filter.status, "All statuses"));
        let bar = line()
            .h(px(height))
            .w_full()
            .px_2()
            .border_b_1()
            .border_color(rgb(LINE))
            .text_color(rgb(MUTED));
        if compact {
            bar.child(
                column()
                    .flex_1()
                    .gap_1()
                    .child(line().w_full().child(search).child(nav))
                    .child(pickers),
            )
        } else {
            bar.child(search).child(pickers).child(nav)
        }
    }
    pub(super) fn graph_options(
        &self,
        s: &Session,
        choice: Choice,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (width, height) = s.size;
        let left = if width < 715. {
            if choice == Choice::Kind {
                8.
            } else {
                (width * 0.28).clamp(84., 140.) + 14.
            }
        } else if choice == Choice::Kind {
            width - 454.
        } else {
            width - 315.
        };
        let count = s.options.len();
        column()
            .id("graph-options")
            .absolute()
            .top_0()
            .left(px(left.max(4.).min((width - 211.).max(4.))))
            .w(px(206.))
            .h(px((count as f32 * 28. + 6.).min(height).min(255.)))
            .bg(rgb(WHITE))
            .border_1()
            .border_color(rgb(BORDER))
            .rounded_md()
            .shadow_md()
            .occlude()
            .child(
                uniform_list(
                    "graph-values",
                    count,
                    cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                        let s = this.state.flux.as_ref().unwrap().graph.as_ref().unwrap();
                        range
                            .map(|i| {
                                let name = if i == 0 {
                                    if choice == Choice::Kind {
                                        "All kinds"
                                    } else {
                                        "All statuses"
                                    }
                                } else {
                                    &s.options[i]
                                };
                                line()
                                    .w_full()
                                    .id(("graph-option", i))
                                    .px_2()
                                    .h(px(28.))
                                    .when(s.option == i, |el| el.bg(rgb(TINT)))
                                    .hover(|el| el.bg(rgb(BG)))
                                    .cursor_pointer()
                                    .child(clipped_label("option", name))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.choose_graph_option(i, cx)
                                    }))
                            })
                            .collect()
                    }),
                )
                .flex_1()
                .w_full()
                .track_scroll(&s.option_scroll),
            )
    }
}

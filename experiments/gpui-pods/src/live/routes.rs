//! A manual, read-only snapshot of route matches. Only the supporting
//! Services and Pods use watches. Source details use the existing inspector.
use super::*;
use crate::table::{reveal_child, table_focus};
use gpui_pods::inventory::{
    Column,
    related::route_table::{Id, Snapshot, Table, supported},
};

#[derive(Default)]
pub(in crate::workspace) struct Browse {
    pub(super) table: Option<Table>,
    query: String,
    horizontal: ScrollHandle,
    sort: Option<(Column, bool)>,
    open: Option<Id>,
    facts: Vec<String>,
    scroll: UniformListScrollHandle,
}

async fn read(host: Host, request: Value, generation: u64) -> Option<Snapshot> {
    let mut stream = host.stream(request).ok()?;
    let first = stream.next().await?;
    if first.sequence != 1 || first.generation != generation {
        return None;
    }
    let Payload::Routes { snapshot } = first.payload else {
        return None;
    };
    let last = stream.next().await?;
    (last.sequence == 2 && last.generation == generation && matches!(last.payload, Payload::End))
        .then_some(snapshot)
}

impl Explorer {
    pub(in crate::workspace) fn resource_scope(&self) -> &[String] {
        if self.state.routes.is_some() {
            &self.state.scope
        } else {
            &self.inv.scope
        }
    }
    pub(in crate::workspace) fn route_count(&self) -> Option<String> {
        let n = self.state.routes.as_ref()?.table.as_ref()?.group_count();
        Some(format!("{n} hostname{}", if n == 1 { "" } else { "s" }))
    }
    pub(super) fn open_routes(&mut self, cx: &mut Context<Self>) {
        self.overlay = false;
        self.menu = None;
        self.state.namespaces = None;
        self.state.calendar = None;
        self.state.info = None;
        self.search.update(cx, |field, cx| {
            field.placeholder = "Search host, path, backend…";
            field.clear(cx);
        });
        self.refresh_routes(cx);
    }
    pub(super) fn refresh_routes(&mut self, cx: &mut Context<Self>) {
        let (Some(host), Some(id)) = (self.state.host.clone(), self.state.connection.clone())
        else {
            return;
        };
        self.close();
        self.state.task = None;
        self.state.related = None;
        self.state.dependencies = None;
        self.state.failed_support = None;
        self.state.usage.clear();
        self.state.generation += 1;
        let generation = self.state.generation;
        let scope = self.state.scope.clone();
        let request = json!({"type":"routes","view":{"connection":id,"generation":generation},"namespaces":scope});
        self.state.watch = Watch::new(generation);
        self.inv = Inventory::new(generation);
        let sort = self.state.routes.as_ref().and_then(|v| v.sort);
        self.state.routes = Some(Browse {
            sort,
            ..Default::default()
        });
        self.state.task = Some(cx.spawn(async move |weak, cx| {
            let table = if let Some(snapshot) = read(host, request, generation).await {
                Some(
                    cx.background_executor()
                        .spawn(async move { Table::new(generation, scope, snapshot) })
                        .await,
                )
            } else {
                None
            };
            let _ = weak.update(cx, |this, cx| {
                if this.state.generation != generation {
                    return;
                }
                let Some(routes) = &mut this.state.routes else {
                    return;
                };
                if let Some(mut table) = table {
                    routes.query = this.search.read(cx).text.trim().to_lowercase();
                    if !routes.query.is_empty() {
                        table.filter(&routes.query);
                    }
                    table.sort = routes.sort;
                    routes.table = Some(table);
                    this.state.watch.health = Health::Loaded;
                    this.sync_usage(cx);
                } else {
                    this.state.watch.fail();
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    pub(super) fn filter_routes(&mut self, q: &str, cx: &mut Context<Self>) {
        let Some(view) = &mut self.state.routes else {
            return;
        };
        let Some(table) = &mut view.table else {
            return;
        };
        if q == view.query {
            return;
        }
        view.query = q.into();
        table.filter(q);
        view.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
        if view.open.is_some_and(|id| table.position(id).is_none()) {
            view.open = None;
            view.facts.clear();
            self.close();
        }
        self.sync_usage(cx);
        cx.notify();
    }
    fn toggle_route(&mut self, id: Id, cx: &mut Context<Self>) {
        let Some(view) = &mut self.state.routes else {
            return;
        };
        let Some(table) = &view.table else {
            return;
        };
        let Some(pos) = table.position(id) else {
            return;
        };
        if view.open == Some(id) {
            view.open = None;
            view.facts.clear();
        } else {
            view.open = Some(id);
            view.facts = table.row(pos).facts();
            view.scroll
                .scroll_to_item(table.notices.len() + pos + 1, ScrollStrategy::Nearest);
        }
        self.close();
        cx.notify();
    }
    fn inspect_route(&mut self, cx: &mut Context<Self>) {
        let Some(view) = &self.state.routes else {
            return;
        };
        let (Some(id), Some(t)) = (view.open, &view.table) else {
            return;
        };
        let Some(source) = t.inspector(id, &self.state.catalog.kinds) else {
            return;
        };
        self.inv = source;
        self.sync_panel(cx);
        cx.notify();
    }

    pub(super) fn routes_area(
        &mut self,
        area: Div,
        width: f32,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut area = area.child(self.toolbar(cx));
        let view = self.state.routes.as_ref().unwrap();
        let Some(t) = &view.table else {
            return area.child(div().p_3().text_color(rgb(MUTED)).child(
                if self.state.watch.health == Health::Failed {
                    "Unable to load routes. Check access and refresh."
                } else {
                    "Loading…"
                },
            ));
        };
        if self.state.failed_support.is_some() {
            area = area.child(warning(
                "Usage unavailable. Check access and refresh to retry.",
            ));
        } else if self.state.related.as_ref().is_some_and(|r| r.manual) {
            area = area.child(warning(
                "Related watch unavailable. Refresh manually to update usage.",
            ));
        }
        if !self.state.expanded {
            let width = width.max(1060.);
            let mut head = bar()
                .bg(rgb(BG))
                .text_color(rgb(MUTED))
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(div().w(px(HOST)).child("URL"))
                .child(div().flex_1().child("Matchers"));
            for (i, key, title) in [(0usize, Column::Cpu, "CPU"), (1, Column::Memory, "Memory")] {
                let focus = table_focus(("route-heading", i).into(), w, cx);
                if focus.is_focused(w) {
                    head = reveal_child(head, "route-heading-reveal", i + 2, &view.horizontal);
                }
                head = head.child(
                    line()
                        .w(px(METER))
                        .id(("route-sort", i))
                        .track_focus(&focus)
                        .role(accesskit::Role::Button)
                        .aria_label(title)
                        .h_full()
                        .cursor_pointer()
                        .hover(|el| el.bg(rgb(TINT)))
                        .focus_visible(|el| el.bg(rgb(TINT)))
                        .child(title)
                        .when_some(t.sort.filter(|(k, _)| *k == key), |el, (_, desc)| {
                            el.child(
                                icon(if desc { "ArrowDown" } else { "ArrowUp" })
                                    .size(px(13.))
                                    .text_color(rgb(ACCENT)),
                            )
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(view) = &mut this.state.routes
                                && let Some(table) = &mut view.table
                            {
                                table.sort(key);
                                view.sort = table.sort;
                                view.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
                                cx.notify();
                            }
                        })),
                );
            }
            let extra = if view.open.is_some() {
                view.facts.len() + 1
            } else {
                0
            };
            let count = t.notices.len() + t.len().max(1) + extra;
            let rows = uniform_list(
                "route-list",
                count,
                cx.processor(move |this, range: std::ops::Range<usize>, w, cx| {
                    let view = this.state.routes.as_ref().unwrap();
                    let t = view.table.as_ref().unwrap();
                    let open = view.open.and_then(|id| t.position(id));
                    range
                        .map(|pos| this.route_line(view, t, open, pos, w, cx))
                        .collect()
                }),
            )
            .w_full()
            .flex_1()
            .min_h_0()
            .track_scroll(&view.scroll);
            area = area.child(
                column()
                    .flex_1()
                    .id("route-scroll")
                    .track_scroll(&view.horizontal)
                    .overflow_x_scroll()
                    .child(
                        column()
                            .w(px(width))
                            .h_full()
                            .flex_shrink_0()
                            .child(head)
                            .child(rows),
                    ),
            );
        }
        if let Some(slot) = self.inv.selected() {
            area = area.child(self.live_details(slot, width, w, cx));
        }
        area
    }
    fn route_line(
        &self,
        view: &Browse,
        t: &Table,
        open: Option<usize>,
        pos: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Some(notice) = t.notices.get(pos) {
            return warning(notice).id(("route-issue", pos)).into_any_element();
        }
        if t.is_empty() {
            let empty = if t.has_matches() {
                "No matching routes."
            } else if !t.notices.is_empty() {
                "Routes unavailable."
            } else {
                "No routing rules found."
            };
            return bar().text_color(rgb(MUTED)).child(empty).into_any_element();
        }
        let mut index = pos - t.notices.len();
        if let Some(i) = open
            && index > i
        {
            let offset = index - i - 1;
            if offset == 0 {
                let row = t.row(i);
                let id = row.id;
                let available = self.state.catalog.kinds.iter().any(|k| {
                    supported(k) && k.id == row.source.resource && k.kind == row.source.kind
                });
                let button = control("open-source", "Open source")
                    .h(px(24.))
                    .child("Open source");
                return bar()
                    .bg(rgb(BG))
                    .pl(px(HOST + 16.))
                    .child(if available {
                        button.on_click(cx.listener(|this, _, _, cx| this.inspect_route(cx)))
                    } else {
                        button.opacity(0.5).cursor_default()
                    })
                    .child(
                        control("close-source", "Close")
                            .h(px(24.))
                            .child("Close")
                            .on_click(cx.listener(move |this, _, _, cx| this.toggle_route(id, cx))),
                    )
                    .into_any_element();
            }
            if let Some(fact) = view.facts.get(offset - 1) {
                return bar()
                    .id(("route-fact", offset))
                    .pl(px(HOST + 16.))
                    .bg(rgb(BG))
                    .child(label("fact", fact))
                    .into_any_element();
            }
            index -= view.facts.len() + 1;
        }
        let row = t.row(index);
        let id = row.id;
        let first = index == 0 || t.row(index - 1).host != row.host;
        let selected = open == Some(index);
        let action = row.action();
        // A usage update can move an otherwise unchanged matcher. Never
        // transfer its focus or hover state to a different source.
        let key = SharedString::from(format!("route:{}:{id:?}", self.state.generation));
        let focus = table_focus(key.clone().into(), w, cx);
        let mut line = bar()
            .when(focus.is_focused(w), |el| {
                reveal_child(el, "route-match-reveal", 1, &view.horizontal)
            })
            .id(key)
            .child(
                div()
                    .w(px(HOST))
                    .font_weight(FontWeight::SEMIBOLD)
                    .flex_shrink_0()
                    .when(first, |el| el.child(label("host", row.host))),
            )
            .child(
                crate::style::line()
                    .id("matcher")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .track_focus(&focus)
                    .role(accesskit::Role::Button)
                    .aria_label(format!(
                        "{} {} {} {}",
                        row.host, row.matcher.method, row.matcher.path, action
                    ))
                    .cursor_pointer()
                    .hover(|e| e.bg(rgb(BG)))
                    .focus_visible(|e| e.bg(rgb(TINT)))
                    .when(selected, |e| e.bg(rgb(TINT)))
                    .child(
                        icon(if selected {
                            "ChevronDown"
                        } else {
                            "ChevronRight"
                        })
                        .size(px(14.)),
                    )
                    .when(!row.matcher.method.is_empty(), |el| {
                        el.child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(row.matcher.method.clone()),
                        )
                    })
                    .child(label("path", &row.matcher.path).text_color(rgb(ACCENT)))
                    .child("→")
                    .child(label("action", &action))
                    .child(div().flex_grow(1.))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(MUTED))
                            .child(row.summary()),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_route(id, cx))),
            );
        for key in [Column::Cpu, Column::Memory] {
            let meter = div().w(px(METER)).flex_shrink_0();
            line = line.child(if !first {
                meter
            } else if let Some(cell) = t.cell(row.host, key) {
                meter.child(crate::table::nodes::allocation(cell, key))
            } else {
                meter.text_color(rgb(MUTED)).child("—")
            });
        }
        line.into_any_element()
    }
}
const HOST: f32 = 214.;
const METER: f32 = 185.;
fn bar() -> Div {
    line()
        .h(px(30.))
        .w_full()
        .px(px(10.))
        .overflow_hidden()
        .whitespace_nowrap()
        .border_b_1()
        .border_color(rgb(LINE))
}
fn label(id: &'static str, value: &str) -> Stateful<Div> {
    let value = SharedString::from(value.to_owned());
    let styled = StyledText::new(value.clone());
    let layout = styled.layout().clone();
    div()
        .id(id)
        .min_w_0()
        .overflow_hidden()
        .text_ellipsis()
        .child(
            InteractiveText::new(value.clone(), styled).tooltip(move |_, _, cx| {
                (layout.text() != value.as_str()).then(|| cx.new(|_| Tip(value.to_string())).into())
            }),
        )
}
fn warning(text: &str) -> Div {
    bar().text_color(rgb(ACCENT)).child(label("warning", text))
}

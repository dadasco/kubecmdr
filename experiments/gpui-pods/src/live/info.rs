//! Cluster Info is an alternative to an inventory watch, never a background
//! subscription. Workloads and node metrics can fail independently.
use super::{
    cloud::{Source, Target},
    graphs::trend,
    *,
};
use crate::{adapter::timestamp, table::nodes::allocation};
use gpui_pods::trends::{CloudHistory, Series};
use gpui_pods::{
    cluster_info::{Chart, Summary, Usage, status},
    inventory::{
        Column,
        nodes::{NodeAllocation, node_cell},
        usage::amount,
    },
    status::Status,
};
use kubecmdr_model::WorkloadStatus;
use std::{collections::BTreeMap, rc::Rc};

#[derive(Default)]
pub(in crate::workspace) struct Dashboard {
    pub(super) summary: Option<Summary>,
    history: Series<3>,
    cloud: Source<3>,
    checked: Option<i64>,
    charts: Option<Vec<(Chart, Option<usize>)>>,
    allocations: Option<BTreeMap<String, NodeAllocation>>,
    workload_failed: bool,
    pub(super) pending: bool,
    scroll: UniformListScrollHandle,
}

impl Target<3> for Dashboard {
    fn active(this: &mut Explorer) -> Option<&mut Self> {
        this.state.info.as_mut()
    }
    fn command(this: &Explorer) -> Option<Value> {
        let id = this.state.connection.as_ref()?;
        Some(
            json!({"type":"clusterHistory","view":{"connection":id,"generation":this.state.generation}}),
        )
    }
    fn project(data: CloudHistory) -> Option<Series<3>> {
        Series::cluster(data)
    }
    fn source(&self) -> &Source<3> {
        &self.cloud
    }
    fn source_mut(&mut self) -> &mut Source<3> {
        &mut self.cloud
    }
    fn local(&self) -> &Series<3> {
        &self.history
    }
}

impl Dashboard {
    pub(super) fn accept(
        &mut self,
        command: &str,
        payload: Option<Payload>,
        now: i64,
        catalog: &Catalog,
    ) {
        if command == "clusterInfo" {
            self.pending = false;
            self.checked = Some(now);
            self.summary = match payload {
                Some(Payload::ClusterInfo {
                    nodes,
                    nodes_error,
                    metrics_error,
                }) => Some(Summary::new(nodes, nodes_error, metrics_error, now)),
                _ => None,
            };
            self.history.append(
                now,
                self.summary
                    .as_ref()
                    .map(Summary::values)
                    .unwrap_or_default(),
            );
        } else if let Some(Payload::Workloads {
            allocations,
            charts,
        }) = payload
        {
            self.charts = Some(
                charts
                    .into_iter()
                    .map(|chart| {
                        let resource = catalog.kinds.iter().position(|k| {
                            Some(&k.id) == chart.resource.as_ref()
                                && k.kind == chart.kind
                                && k.namespaced
                        });
                        (chart, resource)
                    })
                    .collect(),
            );
            self.allocations = allocations;
            self.workload_failed = false;
        } else {
            self.charts = None;
            self.allocations = None;
            self.workload_failed = true;
        }
    }
}

impl Explorer {
    pub(super) fn open_info(&mut self, cx: &mut Context<Self>) {
        self.overlay = false;
        self.menu = None;
        self.state.namespaces = None;
        self.close();
        self.state.task = None;
        self.state.flux = None;
        self.state.calendar = None;
        self.state.routes = None;
        self.state.info = Some(Dashboard::default());
        self.refresh_info(cx);
    }

    fn refresh_info(&mut self, cx: &mut Context<Self>) {
        self.state.generation += 1;
        self.state.usage.clear();
        self.state.related = None;
        self.state.failed_support = None;
        self.state.dependencies = None;
        self.state.watch = Watch::new(self.state.generation);
        self.inv = Inventory::new(self.state.generation);
        self.state.info.as_mut().unwrap().pending = true;
        self.poll_nodes(cx);
        Dashboard::poll(self, cx);
        cx.notify();
    }
    pub(in crate::workspace) fn info_toolbar(
        &self,
        bar: Div,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let pending = self.state.info.as_ref().unwrap().pending;
        bar.child(div().flex_1())
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(MUTED))
                    .child(if pending {
                        "Refreshing…"
                    } else if compact {
                        "30s"
                    } else if self.state.info.as_ref().unwrap().cloud.history.is_some() {
                        "Nodes · 30s"
                    } else {
                        "Auto-refresh · 30s"
                    }),
            )
            .child(
                control("refresh-info", "Refresh")
                    .child(icon("RefreshCw"))
                    .when(!compact, |e| e.child("Refresh"))
                    .when(pending, |e| e.opacity(0.6).cursor_default())
                    .when(!pending, |e| {
                        e.on_click(cx.listener(|this, _, _, cx| this.refresh_info(cx)))
                    }),
            )
    }
    pub(super) fn dashboard(&self, width: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let view = self.state.info.as_ref().unwrap();
        let width = (width - 32.).max(250.);
        let mut body = column()
            .id("info-scroll")
            .track_scroll(&view.cloud.chart_scroll)
            .flex_1()
            .overflow_y_scroll()
            .p(px(16.))
            .gap(px(12.))
            .child(
                line()
                    .flex_wrap()
                    .justify_between()
                    .child(
                        column()
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(18.))
                                    .child(self.state.cluster_identity.0.clone()),
                            )
                            .child(small(self.state.cluster_identity.1.clone())),
                    )
                    .when_some(view.checked, |el, t| {
                        el.child(small(format!("Checked {}", timestamp(t))))
                    }),
            );
        if self.state.gke {
            body = body.child(view.selector(cx));
        }
        let cloud = view.cloud.history.is_some();
        if cloud {
            body = body.child(trends(view, &self.state.chart_focus, width, None, cx));
        }
        if let Some(s) = &view.summary {
            for message in warnings(s) {
                body = body.child(alert(message));
            }
            if !cloud {
                body = body.child(trends(view, &self.state.chart_focus, width, Some(s), cx));
            }
        } else if view.checked.is_some() {
            body = body.child(alert(
                "Node inventory unavailable. Check access and refresh.",
            ));
        } else {
            body = body.child(small("Loading nodes…"));
        }
        body = body.child(heading("Workloads").child(small(
            "All namespaces · Select a status to see matching resources",
        )));
        if let Some(charts) = &view.charts {
            let cols = if width < 540. {
                2
            } else if width < 940. {
                4
            } else {
                7
            };
            let mut grid = column()
                .flex_shrink_0()
                .py_3()
                .gap_3()
                .rounded(px(9.))
                .border_1()
                .border_color(rgb(LINE));
            for (row, group) in charts.chunks(cols).enumerate() {
                let mut strip = line().items_start().gap_0();
                for (col, chart) in group.iter().enumerate() {
                    strip = strip.child(self.donut(chart, row * cols + col, cx));
                }
                for _ in group.len()..cols {
                    strip = strip.child(div().flex_1());
                }
                grid = grid.child(strip);
            }
            if charts.is_empty() {
                grid = grid.child(small("No workloads found."));
            }
            body = body.child(grid);
        } else if view.workload_failed {
            body = body.child(alert("Workloads unavailable. Check access and refresh."));
        } else {
            body = body.child(small("Loading workloads…"));
        }
        if let Some(s) = &view.summary {
            if s.rows.is_empty() {
                return body.child(small(if s.nodes_error.is_some() {
                    "No node data available."
                } else {
                    "No nodes found."
                }));
            }
            body = body
                .child(
                    heading("Nodes")
                        .child(small("Usage").text_color(rgb(0x087d70)))
                        .child(small("Requests").text_color(rgb(0x69469b)))
                        .child(small("Limits").text_color(rgb(0xb55b09)))
                        .child(small("Full bar = allocatable")),
                )
                .child(self.info_nodes(view, s.rows.len(), width, cx));
        }
        body
    }

    fn info_nodes(
        &self,
        view: &Dashboard,
        n: usize,
        width: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let width = width.max(868.);
        let height = (n as f32 * 34.).min((self.height * 0.52).clamp(170., 560.));
        let header = line()
            .w_full()
            .gap_0()
            .h(px(30.))
            .bg(rgb(BG))
            .text_color(rgb(MUTED))
            .text_size(px(12.))
            .child(div().pl_2().flex_1().child("Node"))
            .child(div().w(px(100.)).child("Status"))
            .child(div().w(px(194.)).child("CPU (cores)"))
            .child(div().w(px(194.)).child("Memory (GiB)"))
            .child(div().w(px(244.)).child("Sample time"));
        let list = uniform_list(
            "info-nodes",
            n,
            cx.processor(|this, range: std::ops::Range<usize>, _, _| {
                let view = this.state.info.as_ref().unwrap();
                let s = view.summary.as_ref().unwrap();
                range
                    .map(|i| {
                        let r = &s.rows[i];
                        let fallback = NodeAllocation::default();
                        let a = view
                            .allocations
                            .as_ref()
                            .map(|m| m.get(&r.name).unwrap_or(&fallback));
                        let at = r.sampled;
                        let stale = at.is_some_and(|t| t < s.checked - 120000);
                        let name = r.name.clone();
                        let sampled = at.map(timestamp).unwrap_or_else(|| "—".into());
                        let ready = match r.ready {
                            Some(true) => "Ready",
                            Some(false) => "Not ready",
                            None => "Unknown",
                        };
                        line()
                            .id(("summary-node", i))
                            .w_full()
                            .gap_0()
                            .h(px(34.))
                            .border_t_1()
                            .border_color(rgb(LINE))
                            .child(
                                div()
                                    .id("name")
                                    .pl_2()
                                    .pr_2()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .child(name.clone())
                                    .tooltip(move |_, cx| cx.new(|_| Tip(name.clone())).into()),
                            )
                            .child(line().w(px(100.)).child(badge(Status::phase(ready))))
                            .child(div().w(px(194.)).child(allocation(
                                node_cell(r.cpu, r.allocatable_cpu, a.map(|a| &a.cpu)),
                                Column::Cpu,
                            )))
                            .child(div().w(px(194.)).child(allocation(
                                node_cell(r.memory, r.allocatable_memory, a.map(|a| &a.memory)),
                                Column::Memory,
                            )))
                            .child(
                                div()
                                    .w(px(244.))
                                    .text_size(px(12.))
                                    .when(stale, |e| e.text_color(rgb(ACCENT)).child("Stale · "))
                                    .child(sampled),
                            )
                    })
                    .collect()
            }),
        )
        .track_scroll(&view.scroll)
        .h(px(height))
        .w_full();
        column()
            .id("node-overflow")
            .flex_shrink_0()
            .overflow_x_scroll()
            .border_1()
            .border_color(rgb(LINE))
            .rounded(px(7.))
            .child(
                column()
                    .flex_shrink_0()
                    .w(px(width))
                    .child(header)
                    .child(list),
            )
    }

    fn drilldown(
        &mut self,
        kind: usize,
        filter: WorkloadStatus,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.scope.clear();
        self.open_kind(kind, cx);
        self.inv.status_filter = Some(filter);
        w.focus(&self.focus, cx);
        cx.notify();
    }

    fn donut(
        &self,
        (chart, resource): &(Chart, Option<usize>),
        index: usize,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut card = column().flex_1().items_center().px(px(5.)).child(
            div()
                .font_weight(FontWeight::BOLD)
                .mb_2()
                .child(format!("{}s", chart.kind)),
        );
        let Some(kind) = resource.filter(|_| chart.error.is_none()) else {
            return card
                .child(small("Unavailable"))
                .child(small(match chart.error.as_deref() {
                    Some("forbidden") => "Access denied",
                    Some("unauthorized") => "Authentication failed",
                    Some("invalidResponse") => "Invalid list",
                    None | Some("notFound") => "Resource not found",
                    _ => "List failed",
                }));
        };
        let total = chart.total();
        let mut segments: Vec<_> = chart
            .segments()
            .map(|(s, n)| (status(s).1, n as f32 / total as f32))
            .collect();
        if total == 0 {
            segments.push((LINE, 1.));
        }
        let center = Rc::new(std::cell::Cell::new(None::<Point<Pixels>>));
        let canvas_center = center.clone();
        let ring = canvas(
            |_, _, _| (),
            move |bounds, _, w, _| {
                let at = bounds.center();
                canvas_center.set(Some(at));
                let mut start = 0.;
                for (color, length) in segments {
                    let mut path = PathBuilder::stroke(px(8.));
                    let steps = (length * 112.).ceil().max(1.) as usize;
                    for i in 0..=steps {
                        let t = (start + length * i as f32 / steps as f32) * std::f32::consts::TAU;
                        let p = at + point(px(39. * t.sin()), px(-39. * t.cos()));
                        if i == 0 {
                            path.move_to(p)
                        } else {
                            path.line_to(p)
                        }
                    }
                    if let Ok(p) = path.build() {
                        w.paint_path(p, rgb(color));
                    }
                    start += length;
                }
            },
        )
        .absolute()
        .size_full();
        card = card.child(
            line()
                .relative()
                .id(("workload-ring", index))
                .size(px(88.))
                .mb_2()
                .justify_center()
                .child(ring)
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px((100. / total.to_string().len() as f32).min(24.)))
                        .child(total.to_string()),
                )
                .when(total > 0, |el| {
                    el.cursor_pointer().on_click(cx.listener(
                        move |this, event: &ClickEvent, w, cx| {
                            let Some(at) = center.get() else { return };
                            let offset = event.position() - at;
                            let (x, y) = (
                                f64::from(f32::from(offset.x)),
                                f64::from(f32::from(offset.y)),
                            );
                            if !(32.0..=45.0).contains(&x.hypot(y)) {
                                return;
                            }
                            let fraction = (x.atan2(-y) / std::f64::consts::TAU).rem_euclid(1.);
                            if let Some(filter) = this
                                .state
                                .info
                                .as_ref()
                                .and_then(|i| i.charts.as_ref())
                                .and_then(|c| c.get(index))
                                .and_then(|(c, _)| c.status_at(fraction))
                            {
                                this.drilldown(kind, filter, w, cx);
                            }
                        },
                    ))
                }),
        );
        for (i, (filter, n)) in chart.segments().enumerate() {
            let (label, color) = status(filter);
            card = card.child(
                control(
                    ("workload-status", index * 16 + i),
                    format!("{}s, {label}, {n}", chart.kind),
                )
                .border_color(rgb(WHITE))
                .text_size(px(12.))
                .h(px(24.))
                .px(px(3.))
                .w_full()
                .max_w(px(122.))
                .child(div().size(px(8.)).rounded(px(2.)).bg(rgb(color)))
                .child(label)
                .child(div().flex_1())
                .child(div().font_weight(FontWeight::BOLD).child(n.to_string()))
                .on_click(cx.listener(move |this, _, w, cx| this.drilldown(kind, filter, w, cx))),
            );
        }
        card
    }
}

fn small(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .text_color(rgb(MUTED))
        .child(text.into())
}
fn alert(text: &'static str) -> Div {
    small(text).text_color(rgb(ACCENT))
}
fn heading(text: &'static str) -> Div {
    line()
        .flex_wrap()
        .child(div().font_weight(FontWeight::BOLD).mr_2().child(text))
}
fn warnings(s: &Summary) -> Vec<&'static str> {
    let mut list = vec![];
    for (error, metrics) in [(&s.nodes_error, false), (&s.metrics_error, true)] {
        if let Some(code) = error {
            list.push(match (code.as_str(), metrics) {
                ("forbidden", true) => "Access denied to nodes in metrics.k8s.io.",
                ("forbidden", false) => "Access denied to nodes in the core API.",
                ("unauthorized", _) => "Authentication failed. Reconnect to the cluster.",
                (_, true) => "Metrics API unavailable.",
                _ => "Node inventory unavailable.",
            });
        }
    }
    if s.metrics_error.is_none() && !s.rows.is_empty() && !s.has_usage {
        list.push("No usage samples returned.");
    }
    if s.invalid {
        list.push("Samples without a valid timestamp are excluded from totals.");
    }
    if s.stale {
        list.push("Samples older than 2 minutes are excluded from totals.");
    }
    list
}
fn trends(
    view: &Dashboard,
    focus: &[FocusHandle; 3],
    width: f32,
    summary: Option<&Summary>,
    cx: &mut Context<Explorer>,
) -> Div {
    let mut group = if width < 630. {
        column().flex_shrink_0().gap_2()
    } else {
        line().items_stretch().gap_2()
    };
    let metadata = [
        ("Server", "Ready nodes", "nodes", 0x169879),
        ("Cpu", "CPU usage", "cores", 0xe05c20),
        (
            "MemoryStick",
            if summary.is_some() {
                "Memory working set"
            } else {
                "Memory used"
            },
            "GiB",
            0x7960d5,
        ),
    ];
    let values = if let Some(s) = summary {
        cards(s)
    } else {
        std::array::from_fn(|i| {
            let latest = view.chart_data().most_recent(i);
            let value = latest.and_then(|p| p.values[i]).map_or_else(
                || "—".into(),
                |v| {
                    let unit = match i {
                        0 => "",
                        1 if v == 1. => " core",
                        1 => " cores",
                        _ => " GiB",
                    };
                    format!("{}{unit}", amount(v))
                },
            );
            let detail = latest.map_or_else(
                || "No samples".into(),
                |p| format!("Last sample · {}", timestamp(p.checked)),
            );
            (value, detail, None)
        })
    };
    for (i, (value, detail, percent)) in values.into_iter().enumerate() {
        let (glyph, label, unit, color) = metadata[i];
        let base = metric(glyph, label, color, value, detail, percent);
        group = group.child(trend(view, &focus[i], i, base, (label, unit, color), cx));
    }
    group
}
fn cards(s: &Summary) -> [(String, String, Option<f64>); 3] {
    let n = s.rows.len();
    let [ready, cpu, memory] = s.percentages();
    let usage = |u: &Usage, cpu: bool, pct: Option<f64>| {
        let format = |n: f64| {
            format!(
                "{} {}",
                amount(n),
                if !cpu {
                    "GiB"
                } else if n == 1. {
                    "core"
                } else {
                    "cores"
                }
            )
        };
        let value = if u.reporting > 0 {
            format(u.used)
        } else {
            "—".into()
        };
        let mut detail = if n > 0 && u.known == n {
            format!("{} allocatable", format(u.total))
        } else {
            "Allocatable unavailable".into()
        };
        if u.reporting > 0 && u.reporting < n {
            detail += &format!(" · {} of {n} reporting", u.reporting);
        }
        (value, detail, pct)
    };
    let value = if s.nodes_error.is_some() {
        "—".into()
    } else if n > 0 && s.unknown == n {
        format!("— / {n}")
    } else {
        format!("{} / {n}", s.ready)
    };
    let detail = if s.nodes_error.is_some() {
        "Total unavailable".into()
    } else if s.unknown > 0 {
        format!("{} unknown", s.unknown)
    } else {
        "Ready / total".into()
    };
    [
        (value, detail, ready),
        usage(&s.cpu, true, cpu),
        usage(&s.memory, false, memory),
    ]
}
fn metric(
    glyph: &'static str,
    label: &'static str,
    color: u32,
    value: String,
    detail: String,
    percent: Option<f64>,
) -> Div {
    column()
        .flex_grow(1.)
        .flex_basis(px(0.))
        .rounded(px(8.))
        .border_1()
        .border_color(rgb(LINE))
        .p_3()
        .gap(px(5.))
        .child(
            line()
                .text_size(px(12.))
                .font_weight(FontWeight::BOLD)
                .child(icon(glyph).text_color(rgb(color)))
                .child(label),
        )
        .child(
            line()
                .flex_wrap()
                .justify_between()
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(21.))
                        .child(value),
                )
                .when_some(percent, |e, v| e.child(format!("{}%", amount(v)))),
        )
        .when_some(percent, |e, v| {
            e.child(
                div().h(px(6.)).w_full().rounded_full().bg(rgb(LINE)).child(
                    div()
                        .rounded_full()
                        .h_full()
                        .bg(rgb(color))
                        .w(relative((v / 100.).clamp(0., 1.) as f32)),
                ),
            )
        })
        .child(small(detail))
}

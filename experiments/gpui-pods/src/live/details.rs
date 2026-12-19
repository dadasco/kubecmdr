//! Inspector for connected views. Commands share the list's connection and generation.
use super::*;
use crate::adapter::timestamp;
use gpui_pods::{
    inspection::{Inspection, Read, Snapshot},
    inventory::Column,
};
use std::rc::Rc;

#[path = "containers.rs"]
mod containers;
#[path = "logs.rs"]
mod logs;
#[path = "metrics.rs"]
mod metrics;
#[path = "search.rs"]
mod search;
struct Request {
    token: Rc<()>,
    _task: Task<()>,
}

pub(super) struct Panel {
    data: Inspection,
    opened: gpui_pods::pod_containers::Opened,
    target: Option<(String, bool)>,
    logs: Option<logs::Logs>,
    metrics: Option<metrics::View>,
    tab: &'static str,
    details: Option<Request>,
    events: Option<Request>,
    time: Option<String>,
    metadata: bool,
    yaml_scroll: UniformListScrollHandle,
    yaml_sensitive: bool,
    yaml_filter: bool,
    yaml_horizontal: ScrollHandle,
    yaml_reveal: Option<usize>,
}
impl Panel {
    pub(super) fn clear_chart(&mut self, i: usize) -> bool {
        self.metrics.as_mut().is_some_and(|v| v.clear_chart(i))
    }
    fn request(&mut self, read: Read) -> &mut Option<Request> {
        match read {
            Read::Details => &mut self.details,
            Read::Events => &mut self.events,
        }
    }
    pub(super) fn filter(&mut self, q: &str) {
        if let Some(s) = self.data.details.value.as_mut()
            && s.search(q, self.yaml_sensitive, self.yaml_filter)
        {
            self.show_yaml_match()
        }
    }
    fn show_yaml_match(&mut self) {
        self.yaml_reveal = self
            .data
            .details
            .value
            .as_ref()
            .and_then(Snapshot::active_row);
        if let Some(pos) = self.yaml_reveal {
            self.yaml_scroll
                .scroll_to_item(pos, ScrollStrategy::Nearest);
        } else {
            self.yaml_horizontal.set_offset(point(px(0.), px(0.)));
            self.yaml_scroll
                .scroll_to_item_strict(0, ScrollStrategy::Top);
        }
    }
}

fn property(name: impl Into<SharedString>, value: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .min_h(px(24.))
        .gap_2()
        .child(div().w(px(144.)).text_color(rgb(MUTED)).child(name.into()))
        .child(div().flex_1().min_w_0().child(value.into()))
}
fn section(name: impl Into<SharedString>) -> Div {
    div()
        .mt_2()
        .mb_1()
        .font_weight(FontWeight::SEMIBOLD)
        .child(name.into())
}
fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "—".into(),
        _ => v.to_string(),
    }
}
fn button(name: &'static str, glyph: &'static str) -> Stateful<Div> {
    control(name, name).border_0().px(px(6.)).child(icon(glyph))
}
fn formatted(v: &Value) -> String {
    v.as_str()
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|t| timestamp(t.timestamp_millis()))
        .unwrap_or_else(|| text(v))
}
impl Explorer {
    pub(super) fn rebind_panel(&mut self, cx: &mut Context<Self>) {
        let (Some(panel), Some(id)) = (self.state.panel.as_mut(), self.state.connection.as_deref())
        else {
            return;
        };
        if !panel.data.rebind(&self.inv, id, self.state.generation) {
            return;
        }
        panel.opened.hide();
        // Retain completed snapshots. Restart pending requests against the new view.
        let retry_details = panel.details.take().is_some();
        let retry_events = panel.events.take().is_some();
        if retry_details {
            self.fetch(Read::Details, cx)
        }
        if retry_events {
            self.fetch(Read::Events, cx)
        }
        self.resume_logs(cx);
        self.poll_metrics(cx);
    }
    pub(super) fn sync_panel(&mut self, cx: &mut Context<Self>) {
        let Some(connection) = self.state.connection.as_deref() else {
            return;
        };
        if self.inv.selected().is_none() {
            self.state.panel = None;
            self.state.expanded = false;
            return;
        }
        let generation = self.state.generation;
        if self
            .state
            .panel
            .as_ref()
            .is_some_and(|p| p.data.matches(&self.inv, connection, generation))
        {
            return;
        }
        let Some(data) = Inspection::selected(&self.inv, connection, generation) else {
            self.state.panel = None;
            return;
        };
        self.state.find.update(cx, |field, cx| field.clear(cx));
        self.state.panel = Some(Panel {
            data,
            tab: "Overview",
            opened: Default::default(),
            target: None,
            logs: None,
            metrics: None,
            details: None,
            events: None,
            time: None,
            metadata: false,
            yaml_scroll: UniformListScrollHandle::new(),
            yaml_sensitive: false,
            yaml_filter: false,
            yaml_horizontal: ScrollHandle::new(),
            yaml_reveal: None,
        });
        self.fetch(Read::Details, cx);
    }
    fn fetch(&mut self, read: Read, cx: &mut Context<Self>) {
        let (Some(panel), Some(host)) = (self.state.panel.as_mut(), self.state.host.clone()) else {
            return;
        };
        if panel.request(read).is_some() {
            return;
        }
        if read == Read::Details {
            panel.opened.hide()
        }
        let command = panel.data.command(read);
        let token = Rc::new(());
        let expected = token.clone();
        let task = cx.spawn(async move |weak, cx| {
            let result = host.call(command).await.ok();
            let _ =
                weak.update(cx, |this, cx| {
                    let (Some(panel), Some(connection)) =
                        (this.state.panel.as_mut(), this.state.connection.as_deref())
                    else {
                        return;
                    };
                    if !panel
                        .request(read)
                        .as_ref()
                        .is_some_and(|r| Rc::ptr_eq(&r.token, &expected))
                        || !panel
                            .data
                            .matches(&this.inv, connection, this.state.generation)
                    {
                        return;
                    }
                    *panel.request(read) = None;
                    panel.data.finish(read, result);
                    if read == Read::Details && !panel.data.details.failed {
                        let ms = web_time::SystemTime::now()
                            .duration_since(web_time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_millis();
                        panel.time = Some(timestamp(ms as i64));
                        panel.filter(&this.state.find.read(cx).text);
                        if this.inv.kind.as_ref().is_some_and(Kind::pods)
                            && let Some(s) = panel.data.details.value.as_ref()
                        {
                            panel.opened.refresh(&s.object);
                            if panel.target.as_ref().is_some_and(|(name, _)| {
                                !panel.data.containers().any(|n| n == name)
                            }) {
                                panel.target = None;
                                panel.logs = None;
                            }
                        }
                        this.open_logs(cx);
                    }
                    cx.notify()
                });
        });
        *panel.request(read) = Some(Request { token, _task: task });
        cx.notify()
    }
    fn change_tab(&mut self, tab: &'static str, cx: &mut Context<Self>) {
        self.open_tab(tab, None, cx)
    }
    fn open_tab(
        &mut self,
        tab: &'static str,
        target: Option<(String, bool)>,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = self.state.panel.as_mut() else {
            return;
        };
        if panel.tab == tab {
            return;
        }
        if let Some((name, _)) = &target
            && !panel.data.containers().any(|n| n == name)
        {
            return;
        }
        panel.opened.hide();
        panel.target = target;
        panel.tab = tab;
        panel.logs = None;
        panel.metrics = None;
        if tab == "Metrics" {
            self.poll_metrics(cx)
        } else if tab == "Logs" {
            self.open_logs(cx)
        } else if tab == "Events" && panel.data.events.value.is_none() {
            self.fetch(Read::Events, cx)
        }
        cx.notify()
    }
    pub(in crate::workspace) fn panel_height(&self) -> f32 {
        let height = self.layout.details(self.height);
        if self
            .state
            .panel
            .as_ref()
            .is_some_and(|p| p.logs.is_some() || p.tab == "YAML")
        {
            // Leave room for wrapping controls and at least a few rows when resizing.
            height.max((self.height - 160.).min(264.))
        } else {
            height
        }
    }
    pub(super) fn live_details(&mut self, slot: usize, width: f32, cx: &mut Context<Self>) -> Div {
        if let Some(logs) = self.state.panel.as_mut().and_then(|p| p.logs.as_mut()) {
            logs.resize(width)
        }
        let entry = self.inv.entry(slot);
        let row = &entry.row;
        let pods = self.inv.kind.as_ref().is_some_and(Kind::pods);
        let panel = self.state.panel.as_ref();
        let is_logs = panel.is_some_and(|p| p.logs.is_some());
        let is_metrics = panel.is_some_and(|p| p.tab == "Metrics");
        let events = panel.is_some_and(|p| p.tab == "Events");
        let read = if events { Read::Events } else { Read::Details };
        let heading = line()
            .h(px(42.))
            .px_3()
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(15.))
                    .child(row.name.clone()),
            )
            .when(width > 460., |el| {
                el.child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_color(rgb(MUTED))
                        .child(row.namespace.clone().unwrap_or_default()),
                )
            })
            .when(!entry.list_status().label.is_empty(), |el| {
                el.child(badge(entry.list_status()))
            })
            .when(pods && width > 660., |el| {
                el.child(format!(
                    "{} ready · {} restarts",
                    row.ready.as_deref().unwrap_or("—"),
                    row.restarts.unwrap_or(0)
                ))
            })
            .child(div().flex_1())
            .when_some(
                panel
                    .and_then(|p| p.time.clone())
                    .filter(|_| width > 860. && !events && !is_logs && !is_metrics),
                |el, t| {
                    el.child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(MUTED))
                            .child(format!("Snapshot · {t}")),
                    )
                },
            )
            .when(panel.is_some(), |el| {
                el.child(
                    button(
                        if is_metrics {
                            "Refresh Pod metrics"
                        } else if is_logs {
                            "Refresh logs"
                        } else {
                            "Refresh details"
                        },
                        "RefreshCw",
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if is_metrics {
                            this.poll_metrics(cx)
                        } else if is_logs {
                            this.stream_logs(false, cx)
                        } else {
                            this.fetch(read, cx)
                        }
                    })),
                )
            })
            .child(
                (if self.state.expanded {
                    button("Restore", "Minimize2")
                } else {
                    button("Expand", "Maximize2")
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.expanded = !this.state.expanded;
                    cx.notify()
                })),
            )
            .child(
                button("Close details", "X").on_click(cx.listener(|this, _, _, cx| {
                    this.close();
                    cx.notify()
                })),
            );
        let mut root = column()
            .relative()
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(BORDER))
            .bg(rgb(WHITE))
            .when(self.state.expanded, |el| el.flex_1())
            .when(!self.state.expanded, |el| {
                el.h(px(self.panel_height())).child(self.divider(true, cx))
            })
            .child(heading)
            .when_some(
                panel
                    .and_then(|p| p.time.clone())
                    .filter(|_| width <= 860. && !events && !is_logs && !is_metrics),
                |el, t| {
                    el.child(
                        line()
                            .px_3()
                            .text_size(px(12.))
                            .text_color(rgb(MUTED))
                            .child(format!("Snapshot · {t}")),
                    )
                },
            );
        if let Some(summary) = self.inv.secret_summary() {
            let count = summary.keys.len();
            let caption = format!(
                "{} · {count} {} · Values hidden",
                entry.value(Column::Config(0)),
                if count == 1 { "key" } else { "keys" }
            );
            let list = uniform_list(
                SharedString::from(format!(
                    "secret-keys:{}:{}",
                    row.uid, summary.resource_version
                )),
                count,
                cx.processor(|this, range: std::ops::Range<usize>, _, _| {
                    let Some(summary) = this.inv.secret_summary() else {
                        return Vec::new();
                    };
                    range
                        .filter_map(|index| summary.keys.get(index).map(|key| (index, key)))
                        .map(|(index, key)| {
                            let name = SharedString::from(key.clone());
                            line()
                                .id(("secret-key", index))
                                .role(accesskit::Role::Group)
                                .aria_label(name.clone())
                                .tooltip(move |_, cx| cx.new(|_| Tip(name.to_string())).into())
                                .h(px(32.))
                                .w_full()
                                .px_3()
                                .border_b_1()
                                .border_color(rgb(LINE))
                                .child(
                                    div()
                                        .min_w_0()
                                        .flex_1()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .child(key.clone()),
                                )
                                .child(div().text_color(rgb(MUTED)).child("••••••"))
                        })
                        .collect()
                }),
            )
            .flex_1()
            .min_h_0()
            .w_full();
            return root
                .child(
                    line()
                        .h(px(32.))
                        .px_3()
                        .bg(rgb(BG))
                        .text_color(rgb(MUTED))
                        .child(caption),
                )
                .child(list);
        }
        if let Some(p) = panel {
            let tabs: &[&str] = if pods {
                &[
                    "Overview",
                    "Containers",
                    "Networking",
                    "Storage",
                    "Scheduling",
                    "Events",
                    "Metrics",
                    "Logs",
                    "YAML",
                ]
            } else {
                &["Overview", "YAML", "Events"]
            };
            let mut strip = line()
                .id("detail-tabs")
                .overflow_x_scroll()
                .px_2()
                .gap(px(2.))
                .h(px(35.))
                .border_b_1()
                .border_color(rgb(LINE));
            for &tab in tabs {
                strip = strip.child(
                    control(tab, tab)
                        .border_0()
                        .child(tab)
                        .when(tab == p.tab, |el| {
                            el.bg(rgb(TINT))
                                .text_color(rgb(ACCENT))
                                .font_weight(FontWeight::SEMIBOLD)
                        })
                        .on_click(cx.listener(move |this, _, _, cx| this.change_tab(tab, cx))),
                );
            }
            root = root.child(strip);
            if let Some(metrics) = &p.metrics {
                return root.child(self.metric_view(metrics, width, cx));
            }
            if let Some(logs) = &p.logs {
                return root.child(self.log_view(p, logs, width, cx));
            }
            if p.tab == "Logs" && p.data.details.value.is_some() {
                return root.child(div().p_3().child("No containers found."));
            }
            let (busy, failed, retained) = if events {
                (
                    p.events.is_some(),
                    p.data.events.failed,
                    p.data.events.value.is_some(),
                )
            } else {
                (
                    p.details.is_some(),
                    p.data.details.failed,
                    p.data.details.value.is_some(),
                )
            };
            if busy {
                root = root.child(line().px_3().text_color(rgb(MUTED)).child(if retained {
                    "Refreshing…"
                } else {
                    "Loading…"
                }))
            } else if failed {
                root = root.child(
                    line()
                        .px_3()
                        .text_color(rgb(ACCENT))
                        .child(if retained {
                            "Refresh failed. Showing a stale snapshot."
                        } else if events {
                            "Unable to load related events."
                        } else {
                            "Unable to load details. Check access."
                        })
                        .child(
                            control("retry-read", "Retry")
                                .child("Retry")
                                .on_click(cx.listener(move |this, _, _, cx| this.fetch(read, cx))),
                        ),
                );
            }
            if p.tab == "YAML" {
                return if let Some(snapshot) = p.data.details.value.as_ref() {
                    root.child(self.yaml_view(snapshot, p, width, cx))
                } else {
                    root
                };
            }
        }
        let tab = panel.map_or("Overview", |p| p.tab);
        let mut content = column()
            .id(SharedString::from(format!("details-{tab}")))
            .flex_1()
            .overflow_scroll()
            .p_3()
            .gap_1();
        if events {
            if let Some(items) = panel.and_then(|p| p.data.events.value.as_ref()) {
                if items.is_empty() {
                    content = content.child("No related events.")
                }
                for event in items {
                    let when = event.time_ms.map(timestamp).unwrap_or_default();
                    let caption = [
                        when,
                        event.category.clone(),
                        event.source.clone(),
                        format!("×{}", event.count),
                    ]
                    .into_iter()
                    .filter(|v| !v.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ");
                    content = content
                        .child(section(event.reason.clone()))
                        .child(
                            div()
                                .text_color(rgb(MUTED))
                                .text_size(px(12.))
                                .child(caption),
                        )
                        .child(div().flex_shrink_0().child(event.message.clone()));
                }
            }
            return root.child(content);
        }
        if tab == "Overview" {
            // Keep the summary, conditions and YAML on one snapshot. The heading follows the watch.
            let entry = panel
                .and_then(|p| p.data.details.value.as_ref())
                .map(|s| &s.entry)
                .unwrap_or(entry);
            let row = &entry.row;
            if let Some(k) = &self.inv.kind {
                content = content.child(property("Kind", k.kind.clone()))
            }
            for (key, label) in self.inv.overview_columns().iter().cloned() {
                let value = match key {
                    Column::Age => formatted(&json!(row.created_at)),
                    Column::Restarts => row.restarts.unwrap_or_default().to_string(),
                    Column::Cpu | Column::Memory => continue,
                    _ => entry.value(key).to_owned(),
                };
                if !value.is_empty() {
                    content = content.child(property(
                        if key == Column::Age {
                            "Created".into()
                        } else {
                            label
                        },
                        value,
                    ))
                }
            }
            content = content.child(property("UID", row.uid.clone()));
        }
        if let Some(p) = panel
            && let Some(s) = p.data.details.value.as_ref()
        {
            let o = &s.object;
            if tab == "Overview" {
                let meta = &o["metadata"];
                for c in o["status"]["conditions"].as_array().into_iter().flatten() {
                    let state = ["status", "reason", "message"]
                        .into_iter()
                        .filter_map(|k| c[k].as_str())
                        .filter(|v| !v.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · ");
                    content = content.child(property(text(&c["type"]), state));
                }
                content = content.child(
                    control("show-meta", "Toggle metadata")
                        .child(icon(if p.metadata {
                            "ChevronDown"
                        } else {
                            "ChevronRight"
                        }))
                        .child("Metadata")
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(p) = this.state.panel.as_mut() {
                                p.metadata = !p.metadata;
                                cx.notify()
                            }
                        })),
                );
                if p.metadata {
                    for key in ["labels", "annotations"] {
                        if let Some(map) = meta[key].as_object() {
                            content = content.child(section(if key == "labels" {
                                "Labels"
                            } else {
                                "Annotations"
                            }));
                            for (name, value) in map {
                                content = content.child(property(name.clone(), text(value)))
                            }
                        }
                    }
                }
            } else if tab == "Containers" {
                content = self.container_view(content, p, o, width, cx);
            } else {
                for (title, fields) in pod_fields(tab, o) {
                    content = content.child(section(title));
                    for (label, value) in fields {
                        content = content.child(property(label, value))
                    }
                }
            }
        }
        root.child(content)
    }
    fn yaml_view(&self, s: &Snapshot, p: &Panel, width: f32, cx: &mut Context<Self>) -> Div {
        let tools = self.search_bar(p, cx).pt_1();
        let list = uniform_list(
            "yaml-lines",
            s.len(),
            cx.processor(|this, range: std::ops::Range<usize>, w, _| {
                let Some(panel) = this.state.panel.as_mut() else {
                    return Vec::new();
                };
                let Some(snap) = panel.data.details.value.as_ref() else {
                    return Vec::new();
                };
                range
                    .map(|pos| {
                        let (n, value) = snap.line(pos).unwrap_or_default();
                        let hits = snap.highlights(pos);
                        let reveal = if panel.yaml_reveal == Some(pos) {
                            panel.yaml_reveal = None;
                            Some(&panel.yaml_horizontal)
                        } else {
                            None
                        };
                        line()
                            .h(px(21.))
                            .whitespace_nowrap()
                            .child(
                                div()
                                    .w(px(56.))
                                    .pr_2()
                                    .text_right()
                                    .text_color(rgb(MUTED))
                                    .child(n.to_string()),
                            )
                            .child(search::yaml_line(snap, pos, value, hits, reveal, w))
                    })
                    .collect()
            }),
        )
        .track_scroll(&p.yaml_scroll)
        .size_full();
        column()
            .flex_1()
            .child(tools)
            .when(s.is_empty(), |el| {
                el.child(div().p_3().child("No matches."))
            })
            .child(
                column()
                    .id("yaml-scroll")
                    .track_scroll(&p.yaml_horizontal)
                    .flex_1()
                    .overflow_x_scroll()
                    .child(
                        div()
                            .h_full()
                            .w(px(search::scroll_width(width, s.longest, 56.)))
                            .child(list),
                    ),
            )
    }
}

type Fields = Vec<(String, String)>;
fn selected_fields(value: &Value, keys: &[(&str, &str)]) -> Fields {
    keys.iter()
        .filter(|(k, _)| !value[*k].is_null())
        .map(|(k, label)| (label.to_string(), text(&value[*k])))
        .collect()
}
fn pod_fields(tab: &str, o: &Value) -> Vec<(String, Fields)> {
    let spec = &o["spec"];
    let status = &o["status"];
    let mut groups = vec![];
    match tab {
        "Networking" => {
            let mut fields = selected_fields(status, &[("podIP", "Pod IP"), ("hostIP", "Host IP")]);
            fields.extend(selected_fields(
                spec,
                &[
                    ("hostNetwork", "Host network"),
                    ("dnsPolicy", "DNS policy"),
                    ("hostname", "Hostname"),
                    ("subdomain", "Subdomain"),
                ],
            ));
            for c in spec["containers"].as_array().into_iter().flatten() {
                for port in c["ports"].as_array().into_iter().flatten() {
                    fields.push((
                        text(&c["name"]),
                        format!(
                            "{}/{}",
                            text(&port["containerPort"]),
                            port["protocol"].as_str().unwrap_or("TCP")
                        ),
                    ));
                }
            }
            groups.push(("Network".into(), fields));
        }
        "Storage" => {
            for volume in spec["volumes"].as_array().into_iter().flatten() {
                let mut fields = Fields::new();
                for (key, source) in volume
                    .as_object()
                    .into_iter()
                    .flatten()
                    .filter(|(k, _)| k.as_str() != "name")
                {
                    fields.push(("Source".into(), key.clone()));
                    fields.extend(selected_fields(
                        source,
                        &[
                            ("claimName", "Claim"),
                            ("name", "Name"),
                            ("secretName", "Secret"),
                            ("readOnly", "Read only"),
                        ],
                    ));
                }
                for key in ["initContainers", "containers", "ephemeralContainers"] {
                    for c in spec[key].as_array().into_iter().flatten() {
                        for mount in c["volumeMounts"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter(|m| m["name"] == volume["name"])
                        {
                            fields.push((text(&c["name"]), text(&mount["mountPath"])));
                        }
                    }
                }
                groups.push((text(&volume["name"]), fields));
            }
        }
        "Scheduling" => {
            let fields = selected_fields(
                spec,
                &[
                    ("nodeName", "Node"),
                    ("schedulerName", "Scheduler"),
                    ("priorityClassName", "Priority class"),
                    ("priority", "Priority"),
                    ("serviceAccountName", "Service account"),
                    ("nodeSelector", "Node selector"),
                    ("tolerations", "Tolerations"),
                    ("affinity", "Affinity"),
                ],
            );
            groups.push(("Scheduling".into(), fields));
        }
        _ => {}
    }
    if groups.is_empty() {
        groups.push(("No entries.".into(), vec![]))
    }
    groups
}

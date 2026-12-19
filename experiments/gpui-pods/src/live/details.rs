//! Inspector for connected views. Commands share the list's connection and generation.
use super::*;
use crate::{adapter::timestamp, console_selection::Selection};
use gpui_pods::{
    inspection::{Inspection, Read, Snapshot},
    inventory::Column,
};
use std::rc::Rc;

#[path = "actions.rs"]
pub(super) mod actions;
#[path = "containers.rs"]
mod containers;
#[path = "edit.rs"]
pub(super) mod edit;
#[cfg(feature = "port-forwards")]
#[path = "forwards.rs"]
pub(super) mod forwards;
#[path = "logs.rs"]
mod logs;
#[path = "metadata.rs"]
mod metadata;
#[path = "metrics.rs"]
mod metrics;
#[path = "pod.rs"]
mod pod;
#[cfg(feature = "pod-files")]
#[path = "pod_files.rs"]
mod pod_files;
#[path = "search.rs"]
mod search;
#[cfg(feature = "pod-shells")]
#[path = "shells.rs"]
pub(super) mod shells;
#[path = "yaml_copy.rs"]
mod yaml_copy;
use yaml_copy::CopyStatus;

struct Request {
    token: Rc<()>,
    _task: Task<()>,
}

pub(super) struct Panel {
    data: Inspection,
    tabs: Vec<(&'static str, FocusHandle)>,
    tab_scroll: ScrollHandle,
    container_scroll: ScrollHandle,
    page: Option<pod::View>,
    opened: gpui_pods::pod_containers::Opened,
    target: Option<(String, bool)>,
    #[cfg(feature = "pod-files")]
    files: Option<Entity<pod_files::Browser>>,
    #[cfg(feature = "pod-files")]
    file_container: Option<String>,
    logs: Option<logs::Logs>,
    metrics: Option<metrics::View>,
    tab: &'static str,
    details: Option<Request>,
    events: Option<Request>,
    event_rows: ListState,
    time: Option<String>,
    metadata: Option<metadata::Metadata>,
    edit_result: Option<&'static str>,
    edit_trigger: FocusHandle,
    action_trigger: FocusHandle,
    restore_edit_focus: bool,
    yaml_selection: Selection,
    yaml_copy: CopyStatus,
    yaml_scroll: UniformListScrollHandle,
    yaml_sensitive: bool,
    yaml_filter: bool,
    yaml_horizontal: ScrollHandle,
    yaml_reveal: Option<usize>,
}
impl Panel {
    fn update_details(&mut self, query: &str, pods: bool) {
        let ms = web_time::SystemTime::now()
            .duration_since(web_time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        self.time = Some(timestamp(ms as i64));
        self.metadata = self
            .data
            .details
            .value
            .as_ref()
            .map(metadata::Metadata::new);
        self.filter(query);
        if pods && let Some(s) = self.data.details.value.as_ref() {
            self.page = pod::page(self.tab, &s.object);
            self.opened.refresh(&s.object);
            if self
                .target
                .as_ref()
                .is_some_and(|(name, _)| !self.data.containers().any(|n| n == name))
            {
                self.target = None;
                self.logs = None;
            }
        }
    }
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
            self.yaml_selection.clear();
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

fn event_row(event: &gpui_pods::inspection::Event, pods: bool) -> Div {
    let when = event.time_ms.map(timestamp).unwrap_or_default();
    let reason = div()
        .min_w_0()
        .font_weight(FontWeight::SEMIBOLD)
        .child(event.reason.clone());
    let row = column()
        .w_full()
        .py_1()
        .text_size(px(13.))
        .whitespace_normal();
    let row = if pods {
        let count = format!("×{}", event.count);
        let caption = [when.as_str(), &event.category, &event.source, &count]
            .into_iter()
            .filter(|v| !v.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        row.child(reason).child(
            div()
                .text_size(px(12.))
                .text_color(rgb(MUTED))
                .child(caption),
        )
    } else {
        row.child(line().flex_wrap().gap(px(4.)).child(reason).child(when))
    };
    row.child(div().text_color(rgb(MUTED)).child(event.message.clone()))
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
    v.as_str().map(format_timestamp).unwrap_or_else(|| text(v))
}
fn format_timestamp(s: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|t| timestamp(t.timestamp_millis()))
        .unwrap_or_else(|| s.to_owned())
}
// A transport timeout cannot establish whether a patch reached Kubernetes.
pub(super) async fn bounded(
    host: &Host,
    command: Value,
    deadline: Task<()>,
) -> Result<Value, String> {
    let mut request = std::pin::pin!(host.operation(command));
    let mut deadline = std::pin::pin!(deadline);
    std::future::poll_fn(|ctx| {
        if deadline.as_mut().poll(ctx).is_ready() {
            std::task::Poll::Ready(Err("timeout".into()))
        } else {
            request.as_mut().poll(ctx)
        }
    })
    .await
}

impl Explorer {
    fn write_cluster(&self) -> String {
        let (name, scope) = &self.state.cluster_identity;
        gpui_pods::inspection::write_cluster(
            &self.state.cluster,
            self.state.gke.then_some((name, scope)),
        )
    }
    fn current_inventory(&self) -> bool {
        self.state.flux.is_none()
            && self.state.info.is_none()
            && self.state.routes.is_none()
            && matches!(
                self.state.watch.health,
                Health::Loaded | Health::Live | Health::Manual
            )
            && self.state.connection.is_some()
    }
    fn current_target(&self, target: &Inspection) -> bool {
        self.current_inventory()
            && self
                .state
                .connection
                .as_ref()
                .is_some_and(|id| target.matches(&self.inv, id, self.state.generation))
    }

    pub(super) fn rebind_panel(&mut self, cx: &mut Context<Self>) {
        let (Some(panel), Some(id)) = (self.state.panel.as_mut(), self.state.connection.as_deref())
        else {
            return;
        };
        #[cfg(feature = "pod-files")]
        {
            panel.suspend_files(cx);
        }
        if !panel.data.rebind(&self.inv, id, self.state.generation) {
            return;
        }
        panel.opened.hide();
        if let Some(meta) = &mut panel.metadata {
            meta.collapse();
        }
        panel.yaml_selection.clear();
        panel.yaml_copy = CopyStatus::Idle;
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
        self.sync_secret(cx);
        self.guard_edit(cx);
        self.guard_actions(cx);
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
        let tabs: &[&str] = if self.inv.kind.as_ref().is_some_and(Kind::pods) {
            &[
                "Overview",
                "Containers",
                "Networking",
                "Storage",
                "Scheduling",
                "Events",
                "Metrics",
                "Logs",
                #[cfg(feature = "pod-files")]
                "Files",
                "YAML",
            ]
        } else {
            &["Overview", "YAML", "Events"]
        };
        self.state.panel = Some(Panel {
            tabs: tabs
                .iter()
                .map(|&name| (name, cx.focus_handle().tab_index(0).tab_stop(true)))
                .collect(),
            tab_scroll: ScrollHandle::new(),
            container_scroll: ScrollHandle::new(),
            page: None,
            data,
            tab: "Overview",
            opened: Default::default(),
            target: None,
            #[cfg(feature = "pod-files")]
            files: None,
            #[cfg(feature = "pod-files")]
            file_container: None,
            logs: None,
            metrics: None,
            details: None,
            events: None,
            // GPUI seeks by measured height. Keep a page plus a margin on both
            // sides so Page Up after End cannot skip across unmeasured rows.
            event_rows: ListState::new(0, ListAlignment::Top, px(Scroll::PAGE_STEP + 48.)),
            time: None,
            metadata: None,
            edit_result: None,
            edit_trigger: cx.focus_handle().tab_index(0).tab_stop(true),
            action_trigger: cx.focus_handle().tab_index(0).tab_stop(true),
            restore_edit_focus: false,
            yaml_selection: Selection::new(cx),
            yaml_copy: CopyStatus::Idle,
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
            panel.yaml_selection.clear();
            panel.yaml_copy = CopyStatus::Idle;
            #[cfg(feature = "pod-files")]
            {
                panel.suspend_files(cx);
            }
            panel.opened.hide();
            if let Some(meta) = &mut panel.metadata {
                meta.collapse();
            }
        }
        let command = panel.data.command(read);
        let token = Rc::new(());
        let expected = token.clone();
        let task = cx.spawn(async move |weak, cx| {
            let result = host.call(command).await.ok();
            let _ = weak.update(cx, |this, cx| {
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
                if read == Read::Details {
                    panel.yaml_selection.clear();
                    panel.yaml_copy = CopyStatus::Idle;
                }
                panel.data.finish(read, result);
                if read == Read::Events && !panel.data.events.failed {
                    panel
                        .event_rows
                        .reset(panel.data.events.value.as_ref().map_or(0, Vec::len));
                }
                if read == Read::Details && !panel.data.details.failed {
                    panel.edit_result = None;
                    panel.update_details(
                        &this.state.find.read(cx).text,
                        this.inv.kind.as_ref().is_some_and(Kind::pods),
                    );
                    this.open_logs(cx);
                    #[cfg(feature = "pod-files")]
                    this.open_files(cx);
                }
                cx.notify()
            });
        });
        *panel.request(read) = Some(Request { token, _task: task });
        cx.notify()
    }
    fn open_tab(
        &mut self,
        tab: &'static str,
        target: Option<(String, bool)>,
        w: &mut Window,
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
        if let Some(meta) = &mut panel.metadata {
            meta.collapse();
        }
        if let Some((_, focus)) = panel.tabs.iter().find(|(t, _)| *t == tab) {
            w.focus(focus, cx);
        }
        if self.inv.kind.as_ref().is_some_and(Kind::pods)
            && let Some(s) = panel.data.details.value.as_ref()
        {
            panel.page = pod::page(tab, &s.object);
            if tab == "Containers"
                && let Some((name, _)) = &target
            {
                panel.opened.inspect(name);
                if let Some(index) = gpui_pods::pod_containers::items(&s.object)
                    .iter()
                    .position(|c| c.name == name)
                {
                    panel.container_scroll.scroll_to_top_of_item(index);
                }
            }
        }
        panel.target = target;
        panel.yaml_selection.clear();
        panel.yaml_copy = CopyStatus::Idle;
        panel.tab = tab;
        #[cfg(feature = "pod-files")]
        {
            panel.files = None;
            panel.file_container = None;
        }
        panel.logs = None;
        panel.metrics = None;
        if tab == "Metrics" {
            self.poll_metrics(cx)
        } else if tab == "Logs" {
            self.open_logs(cx)
        } else if tab == "Events" && panel.data.events.value.is_none() {
            self.fetch(Read::Events, cx)
        }
        #[cfg(feature = "pod-files")]
        self.open_files(cx);
        cx.notify()
    }
    pub(in crate::workspace) fn panel_height(&self) -> f32 {
        let height = self.layout.details(self.height);
        if self
            .state
            .panel
            .as_ref()
            .is_some_and(|p| p.logs.is_some() || matches!(p.tab, "YAML" | "Files"))
        {
            // Leave room for wrapping controls and at least a few rows when resizing.
            height.max((self.height - 160.).min(264.))
        } else {
            height
        }
    }
    pub(super) fn live_details(
        &mut self,
        slot: usize,
        width: f32,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        if self.inv.secret_summary().is_some() {
            return self.secret_details(slot, width, w, cx);
        }
        // Apply refreshes the watch. Wait for the button to return, but
        // never reclaim focus if the user moved on during that refresh.
        if let Some(p) = self.state.panel.as_mut()
            && p.restore_edit_focus
        {
            if !self.focus.is_focused(w) || p.tab != "YAML" {
                p.restore_edit_focus = false;
            } else if self.state.watch.health != Health::Loading {
                p.restore_edit_focus = false;
                self.focus_edit_trigger(w, cx);
            }
        }
        if let Some(p) = self.state.panel.as_mut() {
            if let Some(logs) = &mut p.logs {
                logs.resize(width)
            }
            if let Some(view) = &mut p.page {
                view.resize(width)
            }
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
                    row.restarts.map_or_else(|| "—".into(), |n| n.to_string())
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
            .when_some(panel.filter(|_| self.workload_column()), |el, panel| {
                // A submission refreshes the inventory. Keep the same focus
                // handle mounted while waiting for the new generation.
                let enabled = self.actions_available();
                let label = if enabled {
                    "Workload actions"
                } else {
                    "Workload actions unavailable"
                };
                el.child(
                    control("workload-actions", label)
                        .track_focus(&panel.action_trigger)
                        .child("Actions")
                        .when(!enabled, inactive)
                        .when(enabled, |button| {
                            button.on_click(cx.listener(|this, _, w, cx| this.open_actions(w, cx)))
                        }),
                )
            })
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
                button("Close details", "X").on_click(cx.listener(|this, _, w, cx| {
                    this.close();
                    if let Some(view) = &this.state.flux {
                        w.focus(&view.focus, cx);
                    }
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

        if let Some(p) = panel {
            let mut strip = line()
                .px_2()
                .gap(px(2.))
                .h(px(35.))
                .border_b_1()
                .border_color(rgb(LINE));
            for (i, &(tab, ref focus)) in p.tabs.iter().enumerate() {
                if focus.is_focused(w) {
                    // A tracked scroll handle owns its direct children's bounds.
                    // Reveal on focus entry or resize, leaving wheel gestures alone.
                    w.with_global_id(("detail-tab-reveal", i).into(), |id, w| {
                        w.with_element_state(id, |previous: Option<f32>, _| {
                            if previous != Some(width) {
                                p.tab_scroll.scroll_to_item(i);
                            }
                            ((), width)
                        });
                    });
                }
                strip = strip.child(
                    control(tab, tab)
                        .track_focus(focus)
                        .border_color(transparent_black())
                        .px(px(7.))
                        .focus_visible(|el| el.border_color(rgb(ACCENT)))
                        .child(tab)
                        .when(tab == p.tab, |el| {
                            el.bg(rgb(TINT))
                                .text_color(rgb(ACCENT))
                                .font_weight(FontWeight::SEMIBOLD)
                        })
                        .on_click(
                            cx.listener(move |this, _, w, cx| this.open_tab(tab, None, w, cx)),
                        ),
                );
            }
            root = root.child(
                strip
                    .id("detail-tabs")
                    .track_scroll(&p.tab_scroll)
                    .overflow_x_scroll(),
            );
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
            #[cfg(feature = "pod-files")]
            if p.tab == "Files" {
                if !busy && !failed && p.files.is_none() {
                    return root.child(div().p_3().child("Waiting for a current Pod snapshot."));
                }
                return root.when_some(p.files.clone(), |el, files| el.child(files));
            }
            if events {
                return match p.data.events.value.as_deref() {
                    None => root,
                    Some([]) => root.child(div().px_3().py_2().child("No related events.")),
                    Some(_) => root.child(self.event_view(p, pods, cx)),
                };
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
        if let Some(p) = panel
            && let Some(page) = &p.page
        {
            content = self.pod_page(content, page, cx);
            if tab == "Overview"
                && let Some(metadata) = &p.metadata
            {
                content = content.child(self.metadata_view(metadata, width, cx));
            }
            return root.child(content);
        }
        // An initial Pod read can be pending or denied. Only the heading
        // follows the watch. Never substitute a row for a details snapshot.
        if pods && tab == "Overview" {
            return root;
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
                for c in o["status"]["conditions"].as_array().into_iter().flatten() {
                    let state = ["status", "reason", "message"]
                        .into_iter()
                        .filter_map(|k| c[k].as_str())
                        .filter(|v| !v.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · ");
                    content = content.child(property(text(&c["type"]), state));
                }
                if let Some(metadata) = &p.metadata {
                    content = content.child(self.metadata_view(metadata, width, cx));
                }
            } else if tab == "Containers" {
                content =
                    self.container_view(content.track_scroll(&p.container_scroll), p, o, width, cx);
            }
        }
        root.child(content)
    }
    fn event_view(&self, panel: &Panel, pods: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let region = column()
            .id("details-events")
            .aria_label("Related events")
            .flex_1()
            .overflow_hidden()
            .border_1()
            .border_color(rgb(WHITE))
            .focus_visible(|el| el.border_color(rgb(ACCENT)))
            .px_3()
            .py_2();
        Scroll::List(panel.event_rows.clone())
            .with_keys(region, cx)
            .child(
                list(
                    panel.event_rows.clone(),
                    cx.processor(move |this, i: usize, _, _| {
                        let Some(event) = this
                            .state
                            .panel
                            .as_ref()
                            .and_then(|p| p.data.events.value.as_ref())
                            .and_then(|items| items.get(i))
                        else {
                            return div().into_any_element();
                        };
                        event_row(event, pods).into_any_element()
                    }),
                )
                .size_full(),
            )
    }

    fn selected_text(&self, w: &Window) -> Option<String> {
        let panel = self.state.panel.as_ref()?;
        if self.state.editor.is_some() {
            return None;
        }
        match panel.tab {
            "YAML" => {
                let span = panel.yaml_selection.selected(w)?;
                let snap = panel.data.details.value.as_ref()?;
                span.text(snap.len(), |row| snap.raw_row(row))
            }
            "Logs" => {
                let logs = panel.logs.as_ref()?;
                let span = logs.selection.selected(w)?;
                span.text(logs.tail.len(), |row| logs.tail.raw_row(row))
            }
            _ => None,
        }
    }

    fn yaml_view(&self, s: &Snapshot, p: &Panel, width: f32, cx: &mut Context<Self>) -> Div {
        let last = s.line(s.len().saturating_sub(1)).map_or(0, |(n, _)| n);
        let gutter = console::gutter_width(last);
        let text_left = gutter + console::GAP;
        let list = uniform_list(
            "yaml-lines",
            s.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, w, _| {
                let Some(panel) = this.state.panel.as_mut() else {
                    return Vec::new();
                };
                let Some(snap) = panel.data.details.value.as_ref() else {
                    return Vec::new();
                };
                panel.yaml_selection.begin(
                    w,
                    gpui_pods::selection::Span::all(snap.len(), |row| snap.raw_row(row)),
                );
                range
                    .map(|pos| {
                        let (n, value) = snap.line(pos).unwrap_or_default();
                        let content = if panel.yaml_copy.selected() {
                            StyledText::new(value.to_owned()).with_highlights([(
                                0..value.len(),
                                HighlightStyle {
                                    background_color: Some(rgb(console::SELECTED).into()),
                                    ..Default::default()
                                },
                            )])
                        } else {
                            let hits = snap.highlights(pos);
                            let reveal = if panel.yaml_reveal == Some(pos) {
                                panel.yaml_reveal = None;
                                Some((&panel.yaml_horizontal, text_left))
                            } else {
                                None
                            };
                            search::yaml_line(snap, pos, value, hits, reveal, w)
                        };
                        console::numbered(n, gutter).child(panel.yaml_selection.row(pos, content))
                    })
                    .collect()
            }),
        )
        .track_scroll(&p.yaml_scroll)
        .size_full();
        column()
            .flex_1()
            .child(self.yaml_actions(p, cx))
            .child(self.search_bar(p, cx))
            .when_some(p.edit_result, |el, msg| {
                el.child(line().px_3().text_color(rgb(GREEN)).child(msg))
            })
            .when(s.is_empty(), |el| {
                el.child(div().p_3().child("No matches."))
            })
            .child(
                p.yaml_selection
                    .bind(
                        console::inspector()
                            .id("yaml-scroll")
                            .track_scroll(&p.yaml_horizontal),
                        cx,
                        |this| Some(&mut this.state.panel.as_mut()?.yaml_selection),
                        Self::selected_text,
                    )
                    .overflow_x_scroll()
                    .child(
                        div()
                            .h_full()
                            .w(px(search::scroll_width(
                                width - 2. * console::MARGIN,
                                s.longest,
                                text_left,
                            )))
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

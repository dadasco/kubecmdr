use crate::{style::*, workspace::Explorer};
use gpui::{prelude::*, *};
use gpui_pods::{
    fixture::NOW,
    inspector::{Inspector, TABS},
    metrics::Sample,
};
use kubecmdr_model::resource_row;
use serde_json::Value;

fn clock(seconds: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        (12 + seconds / 3600) % 24,
        seconds / 60 % 60,
        seconds % 60
    )
}
fn label(key: &'static str, value: impl Into<SharedString>) -> Div {
    line()
        .min_h(px(26.))
        .child(div().w(px(134.)).text_color(rgb(MUTED)).child(key))
        .child(value.into())
}
fn text(v: &Value) -> String {
    v.as_str().unwrap_or("—").into()
}
fn button(id: &'static str, glyph: &'static str) -> Stateful<Div> {
    control(id, id).border_0().px(px(6.)).child(icon(glyph))
}
impl Explorer {
    pub fn close(&mut self) {
        self.inv.deselect();
        self.panel = None;
    }
    fn change_panel(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut Inspector)) {
        if let Some(panel) = self.panel.as_mut() {
            edit(panel);
            cx.notify()
        }
    }
    fn refresh_panel(&mut self, cx: &mut Context<Self>) {
        let Some(slot) = self.inv.selected() else {
            return;
        };
        if let Some(panel) = self.panel.as_mut() {
            let result = if self.scenario == "stale" && panel.error.is_none() {
                Err("Pod refresh interrupted".into())
            } else {
                Ok(&self.inv.entry(slot).raw)
            };
            panel.refresh(result, self.tick / 10);
            cx.notify()
        }
    }
    pub fn details(&self, slot: usize, width: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = self.panel.as_ref().unwrap();
        let row = &self.inv.entry(slot).row;
        let heading =
            line()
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
                            .text_color(rgb(MUTED))
                            .child(row.namespace.clone().unwrap_or_default()),
                    )
                })
                .child(badge(gpui_pods::status::Status::phase(&row.status)))
                .when(width > 660., |el| {
                    el.child(format!(
                        "{} ready · {} restarts",
                        row.ready.as_deref().unwrap_or("—"),
                        row.restarts.unwrap_or(0)
                    ))
                })
                .child(div().flex_1())
                .when(width > 820., |el| {
                    el.child(
                        div()
                            .text_color(rgb(MUTED))
                            .text_size(px(12.))
                            .child(format!("Snapshot · {}", clock(panel.time))),
                    )
                })
                .child(
                    button("Refresh Pod", "RefreshCw")
                        .on_click(cx.listener(|this, _, _, cx| this.refresh_panel(cx))),
                )
                .child(
                    button(
                        if panel.expanded { "Restore" } else { "Expand" },
                        if panel.expanded {
                            "Minimize2"
                        } else {
                            "Maximize2"
                        },
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.change_panel(cx, |p| p.expanded = !p.expanded)
                    })),
                )
                .child(
                    button("Close details", "X").on_click(cx.listener(|this, _, w, cx| {
                        this.close();
                        w.focus(&this.focus, cx);
                        cx.notify()
                    })),
                );
        let mut tabs = line()
            .id("pod-tabs")
            .overflow_x_scroll()
            .px_2()
            .gap(px(2.))
            .h(px(35.))
            .border_b_1()
            .border_color(rgb(LINE));
        for tab in TABS {
            if tab == "Files" {
                tabs = tabs.child(
                    div()
                        .id("files")
                        .px_2()
                        .text_color(rgb(0x958b87))
                        .child("Files")
                        .tooltip(|_, cx| {
                            cx.new(|_| {
                                Tip("File access is unavailable in this read-only preview".into())
                            })
                            .into()
                        }),
                );
                continue;
            }
            tabs = tabs.child(
                control(tab, tab)
                    .border_0()
                    .when(panel.tab == tab, |el| {
                        el.bg(rgb(TINT))
                            .text_color(rgb(ACCENT))
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(tab)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.find.update(cx, |field, cx| field.clear(cx));
                        this.change_panel(cx, |p| p.tab = tab)
                    })),
            )
        }
        let mut root = column()
            .relative()
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(BORDER))
            .bg(rgb(WHITE))
            .when(panel.expanded, |el| el.flex_1())
            .when(!panel.expanded, |el| {
                el.h(px(self.layout.details(self.height - crate::HEADER_HEIGHT)))
            })
            .child(heading)
            .when(width <= 820., |el| {
                el.child(
                    line()
                        .px_3()
                        .text_color(rgb(MUTED))
                        .child(format!("Snapshot · {}", clock(panel.time))),
                )
            })
            .child(tabs);
        if let Some(error) = &panel.error {
            root = root.child(
                line()
                    .px_3()
                    .text_color(rgb(ACCENT))
                    .child(format!("Stale · {error}"))
                    .child(
                        control("retry", "Retry")
                            .child("Retry")
                            .on_click(cx.listener(|this, _, _, cx| this.refresh_panel(cx))),
                    ),
            )
        }
        let pod = &panel.pod;
        let m = &pod["metadata"];
        let spec = &pod["spec"];
        let status = &pod["status"];
        let containers = spec["containers"].as_array().unwrap();
        let mut content = column()
            .id(SharedString::from(format!("section-{}", panel.tab)))
            .flex_1()
            .overflow_scroll()
            .p_3()
            .gap_1();
        match panel.tab {
            "Overview" => {
                content = content
                    .child(label("Name", text(&m["name"])))
                    .child(label("Namespace", text(&m["namespace"])))
                    .child(label("Created", text(&m["creationTimestamp"])))
                    .child(label(
                        "Controlled by",
                        text(&m["ownerReferences"][0]["name"]),
                    ))
                    .child(label("Node", text(&spec["nodeName"])))
                    .child(label("Pod IP", text(&status["podIP"])))
                    .child(
                        line().child(
                            control("metadata", "Labels and metadata")
                                .border_0()
                                .text_color(rgb(ACCENT))
                                .child(icon(if panel.metadata {
                                    "ChevronDown"
                                } else {
                                    "ChevronRight"
                                }))
                                .child("Labels and metadata")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.change_panel(cx, |p| p.metadata = !p.metadata)
                                })),
                        ),
                    );
                if panel.metadata {
                    content = content
                        .child(label("Labels", m["labels"].to_string()))
                        .child(label("UID", text(&m["uid"])))
                        .child(label("Resource version", text(&m["resourceVersion"])))
                }
            }
            "Containers" => {
                for (i, c) in containers.iter().enumerate() {
                    let name = text(&c["name"]);
                    let s = &status["containerStatuses"][i];
                    content = content.child(
                        control(("container", i), name.clone())
                            .child(icon(if i == panel.container {
                                "ChevronDown"
                            } else {
                                "ChevronRight"
                            }))
                            .child(name)
                            .child(text(&c["image"]))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.change_panel(cx, |p| p.container = i)
                            })),
                    );
                    if i == panel.container {
                        content = content
                            .child(label("Ready", s["ready"].to_string()))
                            .child(label("Restarts", s["restartCount"].to_string()))
                            .child(label("State", s["state"].to_string()))
                            .child(label(
                                "Port",
                                format!("{}/TCP", c["ports"][0]["containerPort"]),
                            ))
                    }
                }
            }
            "Networking" => {
                content = content
                    .child(label("Pod IP", text(&status["podIP"])))
                    .child(label("DNS policy", text(&spec["dnsPolicy"])));
                for c in containers {
                    content = content.child(label(
                        "Container port",
                        format!(
                            "{} · {}/TCP",
                            text(&c["name"]),
                            c["ports"][0]["containerPort"]
                        ),
                    ))
                }
            }
            "Storage" => {
                content = content
                    .child(label("Volume", text(&spec["volumes"][0]["name"])))
                    .child(label("Type", "emptyDir"))
            }
            "Scheduling" => {
                content = content
                    .child(label("Node", text(&spec["nodeName"])))
                    .child(label("Service account", text(&spec["serviceAccountName"])))
                    .child(label("Restart policy", text(&spec["restartPolicy"])))
            }
            "Events" => {
                content = content
                    .child(label(
                        "Scheduled",
                        format!("Assigned to {}", text(&spec["nodeName"])),
                    ))
                    .child(label("Phase", text(&status["phase"])))
            }
            "Metrics" => content = content.child(self.metrics(panel, cx)),
            "Logs" | "YAML" => {
                let mut tools = line()
                    .id("text-tools")
                    .overflow_x_scroll()
                    .child(div().w(px(175.)).flex_shrink_0().child(self.find.clone()));
                let data = if panel.tab == "Logs" {
                    let selected = panel.container;
                    for (i, c) in containers.iter().enumerate() {
                        let name = text(&c["name"]);
                        tools = tools.child(
                            control(("log", i), name.clone())
                                .when(i == selected, |el| el.bg(rgb(TINT)))
                                .child(name)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.change_panel(cx, |p| p.container = i)
                                })),
                        )
                    }
                    tools = tools.child(
                        control("previous", "Previous logs")
                            .when(panel.previous, |el| el.bg(rgb(TINT)))
                            .child("Previous")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.change_panel(cx, |p| p.previous = !p.previous)
                            })),
                    );
                    let name = text(&containers[selected]["name"]);
                    if panel.previous {
                        if status["containerStatuses"][selected]["restartCount"] == 0 {
                            "No previous logs available.".into()
                        } else {
                            format!("11:59:58  {name}  Stopping previous instance")
                        }
                    } else {
                        let end = self.tick / 10;
                        (end.saturating_sub(99)..=end)
                            .rev()
                            .map(|t| {
                                format!("{}  {name}  GET /healthz  200  request={t}", clock(t))
                            })
                            .collect::<Vec<_>>()
                            .join("\n")
                    }
                } else {
                    panel.yaml.clone()
                };
                let q = self.find.read(cx).text.to_lowercase();
                let results = data
                    .lines()
                    .filter(|l| l.to_lowercase().contains(&q))
                    .collect::<Vec<_>>()
                    .join("\n");
                tools = tools.child(
                    control("copy", "Copy")
                        .child(icon("Copy"))
                        .child("Copy")
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(data.clone()))
                        })),
                );
                root = root.child(tools.px_3().mt_2());
                content = content.child(div().whitespace_nowrap().child(if results.is_empty() {
                    "No matches".into()
                } else {
                    results
                }));
            }
            _ => unreachable!(),
        }
        root.child(content)
            .when(!panel.expanded, |el| el.child(self.divider(true, cx)))
    }
    fn metrics(&self, p: &Inspector, cx: &mut Context<Self>) -> Div {
        let row = resource_row(&p.pod, Some(NOW)).into();
        let mut view = column().flex_shrink_0().gap_1();
        let time = self.tick / 10;
        let sample_time = p.metric_time + (time - p.metric_time) / 30 * 30;
        view = view.child(
            line()
                .child(format!("Readings · {} · every 30s", clock(sample_time)))
                .child(button("Refresh metrics", "RefreshCw").on_click(cx.listener(
                    move |this, _, _, cx| this.change_panel(cx, |p| p.metric_time = time),
                ))),
        );
        if let Some(sample) = Sample::fixture(&row, 0, (sample_time / 15) as u32) {
            for (name, cpu, mem) in sample.containers {
                view = view.child(
                    line()
                        .child(div().w(px(134.)).child(name.to_string()))
                        .child(format!("{cpu}m CPU · {mem} Mi memory")),
                )
            }
        } else {
            view = view.child("Container metrics unavailable")
        }
        if self.gke {
            if self.scenario == "metrics-denied" {
                return view.child("Cloud Monitoring denied. Showing local readings.");
            }
            view = view.child(
                line().child("Cloud Monitoring · 1 hour").child(
                    control("units", "Change metric")
                        .child(if p.memory { "Memory" } else { "CPU" })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.change_panel(cx, |p| p.memory = !p.memory)
                        })),
                ),
            );
            let mut bars = line().items_end().gap(px(2.)).h(px(75.));
            for i in 0..60 {
                let partial = self.scenario == "partial" && i % 5 == 1;
                let v = if p.memory {
                    (i * 19 + 73) % 100
                } else {
                    (i * 47 + 32) % 100
                };
                bars = bars.child(
                    div()
                        .id(("minute", i as usize))
                        .w(px(6.))
                        .h(px(if partial { 0. } else { v as f32 * 0.7 + 4. }))
                        .bg(rgb(0x169879))
                        .tooltip(move |_, cx| {
                            cx.new(|_| Tip(format!("{} minutes ago · {v}%", 60 - i)))
                                .into()
                        }),
                )
            }
            view = view.child(bars);
            if self.scenario == "partial" {
                view = view.child("Partial history · missing samples")
            }
        }
        view
    }
}

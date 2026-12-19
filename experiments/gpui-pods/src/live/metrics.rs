//! Periodic, cancellable metrics for the open inspector. Keep only the active tab alive.
use super::*;
use gpui_pods::{
    inventory::usage::amount,
    pod_metrics::{Metrics, Reading, scaled},
};

#[path = "cloud.rs"]
mod cloud;

#[derive(Default)]
pub(super) struct View {
    data: Metrics,
    cloud: cloud::Source,
    pending: bool,
    cursor: Option<(usize, i64)>,
    keyboard_cursor: bool,
    request: Option<Request>,
}
impl View {
    fn chart_data(&self) -> &Metrics {
        self.cloud.history.as_ref().unwrap_or(&self.data)
    }
}
async fn sample(host: &Host, command: &Value, generation: u64) -> Option<Reading> {
    let mut feed = host.stream(command.clone()).ok()?;
    let frame = feed.next().await?;
    if frame.generation != generation || frame.sequence != 1 {
        return None;
    }
    match frame.payload {
        Payload::PodMetrics(data) => Some(data),
        _ => None,
    }
}
impl Explorer {
    pub(super) fn poll_metrics(&mut self, cx: &mut Context<Self>) {
        let (Some(p), Some(host)) = (self.state.panel.as_mut(), self.state.host.clone()) else {
            return;
        };
        if p.tab != "Metrics" {
            return;
        }
        let Some(command) = p.data.metrics() else {
            return;
        };
        let generation = self.state.generation;
        let view = p.metrics.get_or_insert_with(View::default);
        view.pending = true;
        let token = Rc::new(());
        let expected = token.clone();
        let task = cx.spawn(async move |weak, cx| {
            loop {
                let reading = sample(&host, &command, generation).await;
                if !weak
                    .update(cx, |this, cx| {
                        let Some(view) = this.active_metrics(generation, &expected) else {
                            return false;
                        };
                        view.data.finish(reading, usage::now());
                        view.pending = false;
                        cx.notify();
                        true
                    })
                    .unwrap_or(false)
                {
                    return;
                }
                cx.background_executor()
                    .timer(Duration::from_secs(30))
                    .await;
                if !weak
                    .update(cx, |this, cx| {
                        let Some(view) = this.active_metrics(generation, &expected) else {
                            return false;
                        };
                        view.pending = true;
                        cx.notify();
                        true
                    })
                    .unwrap_or(false)
                {
                    return;
                }
            }
        });
        view.request = Some(Request { token, _task: task });
        self.poll_cloud(cx);
        cx.notify();
    }
    fn active_metrics(&mut self, generation: u64, token: &Rc<()>) -> Option<&mut View> {
        let p = self.state.panel.as_mut()?;
        if self.state.generation != generation
            || !p
                .data
                .matches(&self.inv, self.state.connection.as_deref()?, generation)
        {
            return None;
        }
        p.metrics.as_mut().filter(|v| {
            v.request
                .as_ref()
                .is_some_and(|request| Rc::ptr_eq(&request.token, token))
        })
    }
    pub(super) fn metric_view(
        &self,
        view: &View,
        width: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let data = &view.data;
        let status = if view.pending {
            "Refreshing…"
        } else {
            if view.cloud.history.is_some() {
                "Containers · 30s"
            } else {
                "Auto-refresh · 30s"
            }
        };
        let label = data.sampled.map_or_else(
            || status.to_owned(),
            |ms| format!("Sampled {} · {status}", timestamp(ms)),
        );
        let mut body = column()
            .id("pod-metrics")
            .overflow_y_scroll()
            .flex_1()
            .gap_2()
            .px_3()
            .py_2()
            .child(
                line()
                    .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(label))
                    .child(div().flex_1())
                    .child(
                        control("refresh-metrics", "Refresh Pod metrics")
                            .child(icon("RefreshCw"))
                            .child("Refresh")
                            .when(view.pending, |e| e.opacity(0.55))
                            .when(!view.pending, |e| {
                                e.on_click(cx.listener(|this, _, _, cx| this.poll_metrics(cx)))
                            }),
                    ),
            );
        if self.state.gke {
            body = body.child(view.cloud.selector(cx))
        }
        if let Some(problem) = data.problem {
            body = body.child(
                div()
                    .flex_shrink_0()
                    .text_color(rgb(ACCENT))
                    .child(problem.message()),
            );
        }
        if !view.chart_data().history.is_empty() {
            let charts = if width >= 550. {
                line().items_start()
            } else {
                column().gap_2().flex_shrink_0()
            };
            body = body.child(
                charts
                    .child(chart(view, 0, width, cx))
                    .child(chart(view, 1, width, cx)),
            )
        }
        if !data.containers.is_empty() {
            let mut list = column()
                .id("container-samples")
                .flex_shrink_0()
                .overflow_x_scroll()
                .border_1()
                .rounded_md()
                .border_color(rgb(LINE));
            list = list.child(
                sample_row("Container", "CPU (mCPU)", "Working set (MiB)")
                    .bg(rgb(BG))
                    .text_color(rgb(MUTED)),
            );
            let highlight = self
                .state
                .panel
                .as_ref()
                .and_then(|p| p.target.as_ref())
                .map(|(name, _)| name.as_str());
            for item in &data.containers {
                let [cpu, memory] = scaled(item).map(display);
                list = list.child(
                    sample_row(&item.name, &cpu, &memory)
                        .when(Some(item.name.as_str()) == highlight, |el| el.bg(rgb(TINT)))
                        .border_t_1()
                        .border_color(rgb(LINE)),
                );
            }
            body = body.child(list);
        }
        body
    }
}
fn sample_row(name: &str, cpu: &str, memory: &str) -> Div {
    line()
        .min_w(px(430.))
        .h(px(28.))
        .px_2()
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .child(name.to_owned()),
        )
        .child(div().w(px(100.)).text_right().child(cpu.to_owned()))
        .child(div().w(px(145.)).text_right().child(memory.to_owned()))
}
fn display(v: Option<f64>) -> String {
    v.map(amount).unwrap_or_else(|| "—".into())
}
fn chart(view: &View, index: usize, width: f32, cx: &mut Context<Explorer>) -> Stateful<Div> {
    let data = view.chart_data();
    let (glyph, label, unit, color) = if index == 0 {
        ("Cpu", "CPU usage", "mCPU", 0x087d70)
    } else {
        ("MemoryStick", "Memory working set", "MiB", 0x7555b3)
    };
    let cloud = data.window_end.is_some();
    let label = if cloud && index == 1 {
        "Memory used"
    } else {
        label
    };
    let recent = if cloud {
        data.most_recent(index)
    } else {
        Some(data.latest())
    };
    let latest = recent
        .and_then(|p| p.values[index])
        .map(|v| format!("{} {unit}", amount(v)))
        .unwrap_or_else(|| "—".to_owned());
    let segments = data.segments(index);
    let selected = view
        .cursor
        .filter(|(i, _)| *i == index)
        .and_then(|(_, at)| data.history.iter().find(|p| p.checked == at));
    let marker = selected.map(|p| data.position(p.checked));
    let point_to_read = selected.copied().unwrap_or_else(|| data.latest());
    let amount_read = point_to_read.values[index]
        .map_or_else(|| "No data".to_owned(), |v| format!("{} {unit}", amount(v)));
    let caption = if segments.is_empty() {
        "No samples".to_string()
    } else if selected.is_some() {
        format!("{} · {amount_read}", timestamp(point_to_read.checked))
    } else if data.history.len() == 1 {
        "First reading".to_string()
    } else {
        let peak = data
            .history
            .iter()
            .filter_map(|p| p.values[index])
            .fold(0., f64::max);
        format!("Peak · {} {unit}", amount(peak))
    };
    let geometry = Rc::new(std::cell::Cell::new(None::<Bounds<Pixels>>));
    let bounds_for_mouse = geometry.clone();
    let mut card = column()
        .id(("metric-trend", index))
        .role(accesskit::Role::Group)
        .aria_label(format!("{label} · {caption}"))
        .focusable()
        .tab_index(0)
        .focus_visible(|e| e.border_color(rgb(ACCENT)))
        .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
            let Some(view) = this.state.panel.as_mut().and_then(|p| p.metrics.as_mut()) else {
                return;
            };
            let Some(b) = bounds_for_mouse.get() else {
                return;
            };
            let fraction = f32::from(event.position.x - b.left() - px(3.))
                / f32::from((b.size.width - px(6.)).max(px(1.)));
            let cursor = view
                .chart_data()
                .nearest(fraction)
                .map(|p| (index, p.checked));
            view.keyboard_cursor = false;
            if cursor != view.cursor {
                view.cursor = cursor;
                cx.notify()
            }
        }))
        .on_hover(cx.listener(move |this, hover: &bool, _, cx| {
            if !*hover
                && let Some(view) = this.state.panel.as_mut().and_then(|p| p.metrics.as_mut())
                // GPUI ends hover when a key activates keyboard focus.
                && !view.keyboard_cursor
                && view.cursor.is_some_and(|(i, _)| i == index)
            {
                view.cursor = None;
                cx.notify()
            }
        }))
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
            let Some(view) = this.state.panel.as_mut().and_then(|p| p.metrics.as_mut()) else {
                return;
            };
            let history = &view.chart_data().history;
            let Some(last) = history.len().checked_sub(1) else {
                return;
            };
            let current = view
                .cursor
                .filter(|(i, _)| *i == index)
                .and_then(|(_, at)| history.iter().position(|p| p.checked == at))
                .unwrap_or(last);
            let next = match event.keystroke.key.as_str() {
                "escape" | "tab" => {
                    view.cursor = None;
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation()
                    }
                    cx.notify();
                    return;
                }
                "left" | "down" => current.saturating_sub(1),
                "right" | "up" => (current + 1).min(last),
                "home" => 0,
                "end" => last,
                _ => return,
            };
            view.cursor = Some((index, history[next].checked));
            view.keyboard_cursor = true;
            cx.stop_propagation();
            cx.notify()
        }))
        .flex_shrink_0()
        .when(width >= 550., |e| e.flex_1())
        .border_1()
        .rounded_md()
        .border_color(rgb(LINE))
        .p_2()
        .gap_1()
        .child(
            line()
                .child(icon(glyph))
                .child(label)
                .child(div().flex_1())
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(color))
                        .child(latest),
                ),
        );
    if cloud {
        card = card.child(div().text_size(px(11.)).text_color(rgb(MUTED)).child(
            recent.map_or_else(
                || "No samples".to_string(),
                |p| format!("Last sample · {}", timestamp(p.checked)),
            ),
        ))
    }
    if !segments.is_empty() {
        card = card
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        geometry.set(Some(bounds));
                        if let Some(at) = marker {
                            let top = point(
                                bounds.left() + px(3.) + (bounds.size.width - px(6.)) * at,
                                bounds.top(),
                            );
                            window.paint_quad(fill(
                                Bounds::new(top, size(px(1.), bounds.size.height)),
                                rgb(MUTED),
                            ));
                        }
                        for n in 0..=2 {
                            let origin = point(
                                bounds.left(),
                                bounds.top() + (bounds.size.height - px(1.)) * (n as f32 / 2.),
                            );
                            window.paint_quad(fill(
                                Bounds::new(origin, size(bounds.size.width, px(1.))),
                                rgb(LINE),
                            ));
                        }
                        for segment in segments {
                            let mut path = PathBuilder::stroke(px(2.));
                            for (i, (x, y)) in segment.iter().enumerate() {
                                let at = point(
                                    bounds.left() + px(3.) + (bounds.size.width - px(6.)) * *x,
                                    bounds.bottom() - px(4.) - (bounds.size.height - px(8.)) * *y,
                                );
                                if i == 0 {
                                    path.move_to(at);
                                } else {
                                    path.line_to(at);
                                }
                                if i + 1 == segment.len() {
                                    window.paint_quad(
                                        fill(
                                            Bounds::new(
                                                at - point(px(2.5), px(2.5)),
                                                size(px(5.), px(5.)),
                                            ),
                                            rgb(color),
                                        )
                                        .corner_radii(px(2.5)),
                                    );
                                }
                            }
                            if segment.len() > 1
                                && let Ok(path) = path.build()
                            {
                                window.paint_path(path, rgb(color))
                            }
                        }
                    },
                )
                .w_full()
                .h(px(54.)),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(MUTED))
                    .child(caption),
            )
    }
    card
}

//! Periodic, cancellable metrics for the open inspector. Keep only the active tab alive.
use super::*;
use gpui_pods::{
    inventory::usage::amount,
    pod_metrics::{Metrics, Reading, scaled},
};

use super::super::{
    cloud::{Source, Target},
    graphs::trend,
};
use gpui_pods::trends::{CloudHistory, Series};

#[derive(Default)]
pub(super) struct View {
    data: Metrics,
    cloud: Source<2>,
    pending: bool,
    request: Option<Request>,
}
impl Target<2> for View {
    fn active(this: &mut Explorer) -> Option<&mut Self> {
        let p = this.state.panel.as_mut()?;
        if p.tab != "Metrics"
            || !p.data.matches(
                &this.inv,
                this.state.connection.as_deref()?,
                this.state.generation,
            )
        {
            return None;
        }
        p.metrics.as_mut()
    }
    fn command(this: &Explorer) -> Option<Value> {
        this.state.panel.as_ref()?.data.history()
    }
    fn project(data: CloudHistory) -> Option<Series<2>> {
        Series::pod(data)
    }
    fn source(&self) -> &Source<2> {
        &self.cloud
    }
    fn source_mut(&mut self) -> &mut Source<2> {
        &mut self.cloud
    }
    fn local(&self) -> &Series<2> {
        &self.data.trend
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
        View::poll(self, cx);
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
            .track_scroll(&view.cloud.chart_scroll)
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
            body = body.child(view.selector(cx))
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
            let charts = if width >= 514. {
                line().items_stretch().gap_2()
            } else {
                column().gap_2().flex_shrink_0()
            };
            body = body.child(
                charts
                    .child(chart(view, &self.state.chart_focus[0], 0, width, cx))
                    .child(chart(view, &self.state.chart_focus[1], 1, width, cx)),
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
fn chart(
    view: &View,
    focus: &FocusHandle,
    index: usize,
    width: f32,
    cx: &mut Context<Explorer>,
) -> Stateful<Div> {
    let data = view.chart_data();
    let (glyph, label, unit, color) = if index == 0 {
        ("Cpu", "CPU usage", "mCPU", 0xe05c20)
    } else {
        ("MemoryStick", "Memory working set", "MiB", 0x7960d5)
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
    let mut card = column()
        .flex_shrink_0()
        .when(width >= 514., |e| e.flex_1())
        .border_1()
        .rounded(px(8.))
        .border_color(rgb(LINE))
        .px(px(10.))
        .py(px(5.))
        .gap_1()
        .child(
            line()
                .flex_wrap()
                .justify_between()
                .gap_1()
                .child(
                    line()
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(MUTED))
                        .child(icon(glyph).text_color(rgb(color)))
                        .child(label),
                )
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(17.))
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
    trend(view, focus, index, card, (label, unit, color), cx)
}

//! Google selections can use the engine's verified, one-hour Pod history.
//! Live container readings continue while the chart source changes.
use super::*;
use gpui_pods::{live_protocol::FeedFailure, pod_metrics::CloudHistory};

#[derive(Default)]
pub(super) struct Source {
    pub(super) history: Option<Metrics>,
    live: bool,
    notice: String,
    request: Option<Request>,
}
impl Source {
    pub(super) fn selector(&self, cx: &mut Context<Explorer>) -> Div {
        let mut row = line().flex_wrap();
        for (live, label) in [(false, "Cloud Monitoring · 1h"), (true, "Live")] {
            row = row.child(
                control(label, label)
                    .child(label)
                    .when(self.live == live, |el| {
                        el.bg(rgb(TINT)).text_color(rgb(ACCENT))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let Some(view) = this.state.panel.as_mut().and_then(|p| p.metrics.as_mut())
                        else {
                            return;
                        };
                        if view.cloud.live != live {
                            view.cursor = None;
                            view.cloud = Source {
                                live,
                                ..Default::default()
                            };
                            this.poll_cloud(cx);
                            cx.notify();
                        }
                    })),
            );
        }
        row.child(
            div()
                .text_size(px(12.))
                .text_color(rgb(MUTED))
                .child(self.notice.clone()),
        )
    }
    fn accept(&mut self, result: Result<CloudHistory, FeedFailure>) -> bool {
        let mut retry = true;
        self.history = None;
        self.notice = match result {
            Ok(data) => {
                let partial = data.partial;
                self.history = Metrics::from_history(data);
                if self.history.is_none() {
                    "No history yet. Showing live readings."
                } else if partial {
                    "Partial history"
                } else {
                    "1 min intervals"
                }
                .into()
            }
            Err(error) => {
                retry = error.retryable;
                format!("Showing live readings. {}", error.history_message())
            }
        };
        retry
    }
}

async fn read(host: &Host, command: &Value, generation: u64) -> Result<CloudHistory, FeedFailure> {
    let mut stream = host
        .stream(command.clone())
        .map_err(|_| FeedFailure::interrupted())?;
    let frame = stream.next_result().await?;
    if frame.generation == generation
        && frame.sequence == 1
        && let Payload::MetricHistory(data) = frame.payload
    {
        return Ok(data);
    }
    Err(FeedFailure::interrupted())
}

impl Explorer {
    pub(super) fn poll_cloud(&mut self, cx: &mut Context<Self>) {
        if !self.state.gke {
            return;
        }
        let (Some(p), Some(host)) = (self.state.panel.as_mut(), self.state.host.clone()) else {
            return;
        };
        let Some(view) = p.metrics.as_mut().filter(|v| !v.cloud.live) else {
            return;
        };
        let Some(command) = p.data.history() else {
            return;
        };
        let generation = self.state.generation;
        let token = Rc::new(());
        let expected = token.clone();
        if view.cloud.history.is_none() {
            view.cloud.notice = "Loading history…".to_string()
        }
        let task = cx.spawn(async move |weak, cx| {
            loop {
                let result = read(&host, &command, generation).await;
                if !weak
                    .update(cx, |this, cx| {
                        let Some(p) = this.state.panel.as_mut() else {
                            return false;
                        };
                        if this.state.generation != generation
                            || !this.state.gke
                            || !this
                                .state
                                .connection
                                .as_ref()
                                .is_some_and(|id| p.data.matches(&this.inv, id, generation))
                        {
                            return false;
                        }
                        let Some(view) = p.metrics.as_mut() else {
                            return false;
                        };
                        if !view
                            .cloud
                            .request
                            .as_ref()
                            .is_some_and(|r| Rc::ptr_eq(&r.token, &expected))
                        {
                            return false;
                        }
                        let using_history = view.cloud.history.is_some();
                        let retry = view.cloud.accept(result);
                        if using_history != view.cloud.history.is_some() {
                            view.cursor = None
                        }
                        cx.notify();
                        retry
                    })
                    .unwrap_or(false)
                {
                    return;
                }
                cx.background_executor()
                    .timer(Duration::from_secs(60))
                    .await;
            }
        });
        view.cloud.request = Some(Request { token, _task: task });
    }
}

#[cfg(test)]
mod tests {
    use super::{CloudHistory, FeedFailure, Source};
    use serde_json::json;
    #[test]
    fn no_retry_until_manual_refresh_after_denial() {
        let mut source = Source::default();
        let data: CloudHistory = serde_json::from_value(
            json!({"end":3_600_000,"partial":true,"points":[{"timestamp":3_600_000,"cpu":0.001}]}),
        )
        .unwrap();
        assert!(source.accept(Ok(data)));
        assert!(source.history.is_some());
        assert_eq!(source.notice, "Partial history");
        assert!(!source.accept(Err(FeedFailure {
            code: "forbidden".into(),
            retryable: false
        })));
        assert!(source.history.is_none());
        assert!(source.notice.contains("Showing live readings"));
        assert!(source.accept(Err(FeedFailure::interrupted())));
    }
}

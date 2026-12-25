//! One active source per view. Switching to live readings drops the pending
//! history stream. A denied read waits for a manual retry.
use super::*;
use gpui_pods::{
    live_protocol::FeedFailure,
    trends::{CloudHistory, Series},
};
use std::rc::Rc;

struct Request {
    token: Rc<()>,
    _task: Task<()>,
}

#[derive(Default)]
pub(super) struct Source<const N: usize> {
    pub(super) history: Option<Series<N>>,
    pub(super) cursor: Option<(usize, i64)>,
    pub(super) keyboard_cursor: bool,
    pub(super) chart_scroll: ScrollHandle,
    live: bool,
    notice: String,
    request: Option<Request>,
}

pub(super) trait Target<const N: usize>: Sized + 'static {
    fn active(this: &mut Explorer) -> Option<&mut Self>;
    fn command(this: &Explorer) -> Option<Value>;
    fn project(data: CloudHistory) -> Option<Series<N>>;
    fn source(&self) -> &Source<N>;
    fn source_mut(&mut self) -> &mut Source<N>;
    fn local(&self) -> &Series<N>;
    fn clear_chart(&mut self, index: usize) -> bool {
        let source = self.source_mut();
        if source.cursor.is_some_and(|(i, _)| i == index) {
            source.cursor = None;
            source.keyboard_cursor = false;
            return true;
        }
        false
    }
    fn chart_data(&self) -> &Series<N> {
        self.source()
            .history
            .as_ref()
            .unwrap_or_else(|| self.local())
    }
    fn selector(&self, cx: &mut Context<Explorer>) -> Div {
        let source = self.source();
        let mut row = line().flex_wrap();
        for (live, label) in [(false, "Cloud Monitoring · 1h"), (true, "Live")] {
            row = row.child(
                control(label, label)
                    .child(label)
                    .when(source.live == live, |el| {
                        el.bg(rgb(TINT)).text_color(rgb(ACCENT))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let Some(view) = Self::active(this) else {
                            return;
                        };
                        if view.source().live != live {
                            *view.source_mut() = Source {
                                chart_scroll: view.source().chart_scroll.clone(),
                                live,
                                ..Default::default()
                            };
                            Self::poll(this, cx);
                            cx.notify();
                        }
                    })),
            );
        }
        row.child(
            div()
                .text_size(px(12.))
                .text_color(rgb(MUTED))
                .child(source.notice.clone()),
        )
    }
    fn poll(this: &mut Explorer, cx: &mut Context<Explorer>) {
        if !this.state.gke {
            return;
        }
        let (Some(host), Some(command)) = (this.state.host.clone(), Self::command(this)) else {
            return;
        };
        let generation = this.state.generation;
        let Some(view) = Self::active(this) else {
            return;
        };
        let source = view.source_mut();
        if source.live {
            return;
        }
        let token = Rc::new(());
        let expected = token.clone();
        if source.history.is_none() {
            source.notice = "Loading history…".to_string()
        }
        let task = cx.spawn(async move |weak, cx| {
            loop {
                let result = read(&host, &command, generation).await;
                if !weak
                    .update(cx, |this, cx| {
                        if this.state.generation != generation || !this.state.gke {
                            return false;
                        }
                        let Some(view) = Self::active(this) else {
                            return false;
                        };
                        let source = view.source_mut();
                        if !source
                            .request
                            .as_ref()
                            .is_some_and(|r| Rc::ptr_eq(&r.token, &expected))
                        {
                            return false;
                        }
                        let using_history = source.history.is_some();
                        let retry = source.accept(result, Self::project);
                        if using_history != source.history.is_some() {
                            source.cursor = None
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
        source.request = Some(Request { token, _task: task });
    }
}

impl<const N: usize> Source<N> {
    fn accept(
        &mut self,
        result: Result<CloudHistory, FeedFailure>,
        project: fn(CloudHistory) -> Option<Series<N>>,
    ) -> bool {
        let mut retry = true;
        self.history = None;
        self.notice = match result {
            Ok(data) => {
                let partial = data.partial;
                self.history = project(data);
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
                format!("Showing live readings. {}", error.history_message(N == 2))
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

#[cfg(test)]
mod tests {
    use super::{CloudHistory, FeedFailure, Series, Source};
    use serde_json::json;
    #[test]
    fn no_retry_until_manual_refresh_after_denial() {
        let mut source = Source::default();
        let data: CloudHistory = serde_json::from_value(
            json!({"end":3_600_000,"partial":true,"points":[{"timestamp":3_600_000,"cpu":0.001}]}),
        )
        .unwrap();
        assert!(source.accept(Ok(data), Series::pod));
        assert!(source.history.is_some());
        assert_eq!(source.notice, "Partial history");
        assert!(!source.accept(
            Err(FeedFailure {
                code: "forbidden".into(),
                retryable: false
            }),
            Series::pod
        ));
        assert!(source.history.is_none());
        assert!(source.notice.contains("Showing live readings"));
        assert!(source.accept(Err(FeedFailure::interrupted()), Series::pod));
    }
}

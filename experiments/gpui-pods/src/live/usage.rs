//! Bound namespace fan-out and isolate optional usage failures from the list watch.
use super::*;
use gpui_pods::inventory::usage::{Batch, PodUsageSample, requests};

pub(super) fn now() -> i64 {
    web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

async fn batch(host: &Host, request: &Value, generation: u64) -> Option<Vec<PodUsageSample>> {
    let mut stream = host.stream(request.clone()).ok()?;
    let frame = stream.next().await?;
    if frame.generation != generation || frame.sequence != 1 {
        return None;
    }
    match frame.payload {
        Payload::PodUsage { samples } => Some(samples),
        _ => None,
    }
}

impl Explorer {
    pub(super) fn poll_usage(&mut self, cx: &mut Context<Self>) {
        let (Some(kind), Some(host), Some(id)) =
            (&self.inv.kind, &self.state.host, &self.state.connection)
        else {
            return;
        };
        let generation = self.state.generation;
        let requests = requests(id, kind, &self.inv.scope, generation);
        if requests.is_empty() {
            return;
        }
        let multiple = requests.len() > 1;
        // Let nearby namespace replies share a single pass and sort. Backpressure
        // limits queued batches when a large selection completes at once.
        let (tx, rx) = async_channel::bounded::<Batch>(64);
        self.state.usage.push(cx.spawn(async move |weak, cx| {
            while let Ok(first) = rx.recv().await {
                let mut batches = vec![first];
                if multiple {
                    cx.background_executor()
                        .timer(Duration::from_millis(75))
                        .await;
                    while let Ok(next) = rx.try_recv() {
                        // A suspended client can wake with more than one poll queued.
                        if let Some(old) =
                            batches.iter_mut().find(|b| b.namespace == next.namespace)
                        {
                            *old = next
                        } else {
                            batches.push(next)
                        }
                    }
                }
                if !weak
                    .update(cx, |this, cx| {
                        if !this.inv.update_batches(generation, batches, now()) {
                            return false;
                        }
                        cx.notify();
                        true
                    })
                    .unwrap_or(false)
                {
                    return;
                }
            }
        }));
        const WORKERS: usize = 4;
        let mut groups: [Vec<Value>; WORKERS] = std::array::from_fn(|_| vec![]);
        for (i, r) in requests.into_iter().enumerate() {
            groups[i % WORKERS].push(r)
        }
        for group in groups.into_iter().filter(|g| !g.is_empty()) {
            let host = host.clone();
            let tx = tx.clone();
            self.state.usage.push(cx.spawn(async move |_, cx| {
                loop {
                    let start = web_time::Instant::now();
                    for request in &group {
                        let samples = batch(&host, request, generation).await.unwrap_or_default();
                        let namespace = request["view"]["namespace"].as_str().map(str::to_owned);
                        if tx.send(Batch { namespace, samples }).await.is_err() {
                            return;
                        }
                    }
                    let delay = Duration::from_secs(15)
                        .saturating_sub(start.elapsed())
                        .max(Duration::from_secs(1));
                    cx.background_executor().timer(delay).await;
                }
            }))
        }
    }
}

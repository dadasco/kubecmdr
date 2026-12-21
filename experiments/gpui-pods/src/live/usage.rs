//! Bound namespace fan-out and isolate optional usage failures from the list watch.
use super::*;
use gpui_pods::inventory::usage::{Batch, PodUsageSample, requests};

pub(super) fn now() -> i64 {
    web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

async fn first(host: &Host, request: &Value, generation: u64) -> Option<Payload> {
    let mut stream = host.stream(request.clone()).ok()?;
    let frame = stream.next().await?;
    if frame.generation != generation || frame.sequence != 1 {
        return None;
    }
    Some(frame.payload)
}

async fn batch(host: &Host, request: &Value, generation: u64) -> Option<Vec<PodUsageSample>> {
    match first(host, request, generation).await? {
        Payload::PodUsage { samples } => Some(samples),
        _ => None,
    }
}

impl Explorer {
    pub(super) fn poll_nodes(&mut self, cx: &mut Context<Self>) {
        let (Some(host), Some(id)) = (&self.state.host, &self.state.connection) else {
            return;
        };
        let generation = self.state.generation;
        // A slow workload summary must not hold up the capacity and usage
        // display. Drop unfinished reads at the next tick or on navigation.
        for command in ["clusterInfo", "workloads"] {
            let host = host.clone();
            let request = json!({"type":command,"view":{"connection":id,"generation":generation}});
            self.state.usage.push(cx.spawn(async move |weak, cx| {
                loop {
                    let Ok(Some(poll)) = weak.update(cx, |this, cx| {
                        if this.state.generation != generation {
                            return None;
                        }
                        if command == "clusterInfo"
                            && let Some(view) = &mut this.state.info
                            && !view.pending
                        {
                            view.pending = true;
                            cx.notify();
                        }
                        Some(this.inv.node_poll(generation))
                    }) else {
                        return;
                    };
                    let start = web_time::Instant::now();
                    let payload = {
                        let mut read = std::pin::pin!(first(&host, &request, generation));
                        let mut timeout =
                            std::pin::pin!(cx.background_executor().timer(Duration::from_secs(30)));
                        std::future::poll_fn(|ctx| {
                            if timeout.as_mut().poll(ctx).is_ready() {
                                std::task::Poll::Ready(None)
                            } else {
                                read.as_mut().poll(ctx)
                            }
                        })
                        .await
                    };
                    if !weak
                        .update(cx, |this, cx| {
                            if this.state.generation != generation {
                                return false;
                            }
                            if let Some(info) = &mut this.state.info {
                                info.accept(command, payload, now(), &this.state.catalog);
                                cx.notify();
                                return true;
                            }
                            let accepted = match payload {
                                Some(Payload::ClusterInfo {
                                    nodes,
                                    nodes_error: None,
                                    metrics_error,
                                }) if command == "clusterInfo" => this.inv.node_metrics(
                                    poll,
                                    nodes,
                                    metrics_error.is_none(),
                                    now(),
                                ),
                                Some(Payload::Workloads { allocations, .. })
                                    if command == "workloads" =>
                                {
                                    this.inv.node_allocations(poll, allocations)
                                }
                                _ if command == "clusterInfo" => {
                                    this.inv.node_metrics(poll, vec![], false, now())
                                }
                                _ => this.inv.node_allocations(poll, None),
                            };
                            if accepted {
                                cx.notify();
                            }
                            accepted
                        })
                        .unwrap_or(false)
                    {
                        return;
                    }
                    let delay = Duration::from_secs(30).saturating_sub(start.elapsed());
                    cx.background_executor().timer(delay).await;
                }
            }));
        }
    }

    pub(super) fn poll_usage(&mut self, cx: &mut Context<Self>) {
        let source = self
            .state
            .related
            .as_ref()
            .map(|r| &r.pods)
            .unwrap_or(&self.inv);
        let (Some(kind), Some(host), Some(id)) =
            (&source.kind, &self.state.host, &self.state.connection)
        else {
            return;
        };
        let generation = self.state.generation;
        let epoch = self.state.support_epoch;
        let requests = requests(id, kind, source.scope(), generation);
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
                        if this.state.generation != generation || this.state.support_epoch != epoch
                        {
                            return false;
                        }
                        if let Some(source) = &mut this.state.related {
                            if !source.pods.update_batches(generation, batches, now()) {
                                return false;
                            }
                            this.refresh_totals(cx);
                        } else if this.inv.update_batches(generation, batches, now()) {
                            cx.notify();
                        } else {
                            return false;
                        }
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
            self.state.usage.push(cx.spawn(async move |weak, cx| {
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
                    if !weak
                        .read_with(cx, |this, _| {
                            this.state.generation == generation
                                && this.state.support_epoch == epoch
                                && this.state.related.as_ref().is_none_or(|r| !r.manual)
                        })
                        .unwrap_or(false)
                    {
                        return;
                    }
                }
            }))
        }
    }
}

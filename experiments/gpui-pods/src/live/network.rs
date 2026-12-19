//! Gateways and classes need complete, cluster-wide route membership before
//! the existing Service and Pod watches can resolve usage for visible rows.
use super::*;
use gpui_pods::inventory::related::{Plan, Projection, parents::Links};

pub(super) struct Network {
    links: Option<Links>,
    ready: Vec<bool>,
    force_sync: bool,
    pub(super) manual: bool,
    streams: Vec<Task<()>>,
    refresh: Option<Task<()>>,
}
impl Network {
    pub(super) fn freeze(&mut self) {
        self.manual = true;
        self.streams.clear();
        // A primary snapshot may already have cleared its bindings and
        // queued a rebuild. Let that rebuild use the frozen route inputs.
        if !self.force_sync {
            self.refresh = None;
        }
    }

    pub(super) fn failed(&self) -> bool {
        self.links.is_none()
    }
    fn complete(&self) -> bool {
        self.links.is_some() && self.ready.iter().all(|r| *r)
    }
}

impl Explorer {
    pub(super) fn primary_usage(&mut self, cx: &mut Context<Self>) {
        if !self.inv.needs_routes() {
            self.sync_usage(cx);
            return;
        }
        if self.inv.visible.is_empty() {
            self.state.network_epoch += 1;
            self.state.network = None;
            self.inv.clear_route_links();
            self.sync_usage(cx);
            return;
        }
        if let Some(network) = &self.state.network {
            if network.complete() {
                self.update_links(true, cx);
            }
            return;
        }
        let Some(kind) = self.inv.kind.as_ref() else {
            return;
        };
        let kinds = &self.state.catalog.kinds;
        // Don't read cluster-wide routes when the other dependencies
        // needed to produce the result are missing from discovery.
        if Plan::new(kind, kinds).is_none() {
            return;
        }
        let Some(links) = Links::new(self.state.generation, kind, kinds) else {
            return;
        };
        let streams = links
            .subscriptions()
            .enumerate()
            .map(|(i, (kind, mode))| self.network_watch(i, kind, mode, cx))
            .collect();
        self.state.network = Some(Network {
            ready: vec![false; links.sources.len()],
            links: Some(links),
            manual: false,
            force_sync: false,
            streams,
            refresh: None,
        });
    }

    fn network_watch(
        &self,
        index: usize,
        kind: Kind,
        mode: Projection,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let generation = self.state.generation;
        let epoch = self.state.network_epoch;
        let host = self.state.host.clone().unwrap();
        let request = subscription(
            self.state.connection.as_ref().unwrap(),
            &kind,
            &[],
            generation,
        );
        cx.spawn(async move |weak, cx| {
            let mut watch = Watch::new(generation);
            if let Ok(mut stream) = host.project(request, kind, vec![], mode) {
                while let Some(packet) = stream.next().await {
                    if matches!(packet.payload, Payload::End) {
                        break;
                    }
                    let result = weak.update(cx, |this, cx| {
                        if this.state.generation != generation || this.state.network_epoch != epoch
                        {
                            return None;
                        }
                        let network = this.state.network.as_mut()?;
                        let ready = network.complete();
                        let source = &mut network.links.as_mut()?.sources[index];
                        let before = source.related_revision();
                        let snapshot = matches!(
                            packet.payload,
                            Payload::Projected(_)
                                | Payload::Change {
                                    change: Change::Snapshot { .. }
                                }
                        );
                        if !watch.accept(packet, source) || watch.health == Health::Failed {
                            return Some(false);
                        }
                        network.ready[index] =
                            source.has_snapshot() && watch.health != Health::Stale;
                        let changed = snapshot || before != source.related_revision();
                        network.manual |= watch.health == Health::Manual;
                        let complete = network.complete();
                        let freeze = network.manual && complete;
                        if freeze {
                            network.streams.clear();
                        }
                        if complete && (!ready || changed || freeze) {
                            this.update_links(freeze, cx);
                        } else if ready && !complete {
                            network.refresh = None;
                            this.inv.clear_route_links();
                            this.sync_usage(cx);
                            cx.notify();
                        }
                        if freeze || watch.health == Health::Manual {
                            None
                        } else {
                            Some(true)
                        }
                    });
                    match result {
                        Ok(Some(true)) => {}
                        Ok(Some(false)) => break,
                        _ => return,
                    }
                }
            }
            let _ = weak.update(cx, |this, cx| {
                if this.state.generation == generation
                    && this.state.network_epoch == epoch
                    && let Some(network) = &mut this.state.network
                {
                    network.streams.clear();
                    network.links = None;
                    network.refresh = None;
                    this.inv.clear_route_links();
                    this.sync_usage(cx);
                    cx.notify();
                }
            });
        })
    }

    fn update_links(&mut self, force: bool, cx: &mut Context<Self>) {
        let Some(network) = &mut self.state.network else {
            return;
        };
        network.force_sync |= force;
        if network.refresh.is_some() {
            return;
        }
        let generation = self.state.generation;
        let epoch = self.state.network_epoch;
        network.refresh = Some(cx.spawn(async move |weak, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(100))
                .await;
            let _ = weak.update(cx, |this, cx| {
                if this.state.generation != generation || this.state.network_epoch != epoch {
                    return;
                }
                let Some(network) = &mut this.state.network else {
                    return;
                };
                network.refresh = None;
                let force = std::mem::take(&mut network.force_sync);
                if network.complete()
                    && let Some(links) = &network.links
                    && let Some(changed) = links.install(&mut this.inv)
                    && (changed || force)
                {
                    this.sync_usage(cx);
                    cx.notify();
                }
            });
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::{Network, Task};
    #[test]
    fn freezing_live_routes_preserves_a_pending_primary_rebuild() {
        for force_sync in [false, true] {
            let mut network = Network {
                links: None,
                ready: vec![],
                force_sync,
                manual: false,
                streams: vec![Task::ready(())],
                refresh: Some(Task::ready(())),
            };
            network.freeze();
            assert!(network.manual);
            assert!(network.streams.is_empty());
            assert_eq!(network.refresh.is_some(), force_sync);
        }
    }
}

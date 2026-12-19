//! Resolve the workloads or routes needed by the visible rows before
//! starting Pod watches. Invalidate superseded streams on a target change.
use super::*;
use gpui_pods::inventory::related::{Plan, Projection, Workload, dependencies::Links};

pub(super) struct Dependencies {
    links: Option<Links>,
    needed: Vec<Workload>,
    ready: Vec<bool>,
    force_sync: bool,
    pub(super) manual: bool,
    streams: Vec<Task<()>>,
    refresh: Option<Task<()>>,
}
impl Dependencies {
    pub(super) fn freeze(&mut self) {
        self.manual = true;
        self.streams.clear();
        // A primary snapshot may already have cleared its bindings and
        // queued a rebuild. Let that rebuild use the frozen inputs.
        if !self.force_sync {
            self.refresh = None;
        }
    }

    pub(super) fn failed(&self) -> bool {
        self.links.is_none()
    }
    pub(super) fn partial(&self) -> bool {
        self.links.as_ref().is_some_and(Links::partial)
    }
    fn complete(&self) -> bool {
        self.links.is_some() && self.ready.iter().all(|r| *r)
    }
}

impl Explorer {
    pub(super) fn primary_usage(&mut self, cx: &mut Context<Self>) {
        if !self.inv.needs_dependencies() {
            self.sync_usage(cx);
            return;
        }
        let needed = self.inv.scale_kinds();
        if self.inv.visible.is_empty()
            || self
                .state
                .dependencies
                .as_ref()
                .is_some_and(|d| d.needed != needed)
        {
            self.state.dependency_epoch += 1;
            self.state.dependencies = None;
            self.inv.clear_dependencies();
            self.sync_usage(cx);
            if self.inv.visible.is_empty() {
                return;
            }
        }
        if let Some(dependencies) = &self.state.dependencies {
            if dependencies.complete() {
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
        let Some(links) = Links::for_view(&self.inv, kinds) else {
            return;
        };
        let streams = links
            .subscriptions()
            .enumerate()
            .map(|(i, (kind, mode))| {
                self.dependency_watch(i, kind, links.sources[i].scope().to_vec(), mode, cx)
            })
            .collect();
        let direct = links.sources.is_empty();
        self.state.dependencies = Some(Dependencies {
            needed,
            ready: vec![false; links.sources.len()],
            links: Some(links),
            manual: false,
            force_sync: false,
            streams,
            refresh: None,
        });
        if direct {
            self.update_links(true, cx);
        }
    }

    fn dependency_watch(
        &self,
        index: usize,
        kind: Kind,
        scope: Vec<String>,
        mode: Projection,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let generation = self.state.generation;
        let epoch = self.state.dependency_epoch;
        let host = self.state.host.clone().unwrap();
        let request = subscription(
            self.state.connection.as_ref().unwrap(),
            &kind,
            &scope,
            generation,
        );
        cx.spawn(async move |weak, cx| {
            let mut watch = Watch::new(generation);
            if let Ok(mut stream) = host.project(request, kind, scope, mode) {
                while let Some(packet) = stream.next().await {
                    if matches!(packet.payload, Payload::End) {
                        break;
                    }
                    let result = weak.update(cx, |this, cx| {
                        if this.state.generation != generation
                            || this.state.dependency_epoch != epoch
                        {
                            return None;
                        }
                        let dependencies = this.state.dependencies.as_mut()?;
                        let ready = dependencies.complete();
                        let source = &mut dependencies.links.as_mut()?.sources[index];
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
                        dependencies.ready[index] =
                            source.has_snapshot() && watch.health != Health::Stale;
                        let changed = snapshot || before != source.related_revision();
                        dependencies.manual |= watch.health == Health::Manual;
                        let complete = dependencies.complete();
                        let freeze = dependencies.manual && complete;
                        if freeze {
                            dependencies.streams.clear();
                        }
                        if complete && (!ready || changed || freeze) {
                            this.update_links(freeze, cx);
                        } else if ready && !complete {
                            dependencies.refresh = None;
                            this.inv.clear_dependencies();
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
                    && this.state.dependency_epoch == epoch
                    && let Some(dependencies) = &mut this.state.dependencies
                {
                    if dependencies
                        .links
                        .as_mut()
                        .is_some_and(|links| links.fail_workload(index))
                    {
                        dependencies.ready[index] = true;
                        if dependencies.complete() {
                            if dependencies.manual {
                                dependencies.streams.clear();
                            }
                            this.update_links(true, cx);
                        }
                        cx.notify();
                        return;
                    }
                    dependencies.streams.clear();
                    dependencies.links = None;
                    dependencies.refresh = None;
                    this.inv.clear_dependencies();
                    this.sync_usage(cx);
                    cx.notify();
                }
            });
        })
    }

    fn update_links(&mut self, force: bool, cx: &mut Context<Self>) {
        let Some(dependencies) = &mut self.state.dependencies else {
            return;
        };
        dependencies.force_sync |= force;
        if dependencies.refresh.is_some() {
            return;
        }
        let generation = self.state.generation;
        let epoch = self.state.dependency_epoch;
        dependencies.refresh = Some(cx.spawn(async move |weak, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(100))
                .await;
            let _ = weak.update(cx, |this, cx| {
                if this.state.generation != generation || this.state.dependency_epoch != epoch {
                    return;
                }
                let Some(dependencies) = &mut this.state.dependencies else {
                    return;
                };
                dependencies.refresh = None;
                let force = std::mem::take(&mut dependencies.force_sync);
                if dependencies.complete()
                    && let Some(links) = &dependencies.links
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
    use super::{Dependencies, Task};
    #[test]
    fn freezing_live_routes_preserves_a_pending_primary_rebuild() {
        for force_sync in [false, true] {
            let mut dependencies = Dependencies {
                links: None,
                needed: vec![],
                ready: vec![],
                force_sync,
                manual: false,
                streams: vec![Task::ready(())],
                refresh: Some(Task::ready(())),
            };
            dependencies.freeze();
            assert!(dependencies.manual);
            assert!(dependencies.streams.is_empty());
            assert_eq!(dependencies.refresh.is_some(), force_sync);
        }
    }
}

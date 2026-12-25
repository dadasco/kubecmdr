//! Secondary watches are owned by the active resource view. The namespace picker
//! and Cluster Info never start these reads. A failing source cannot replace
//! a partial set of Pods with a smaller, apparently complete total.
use super::*;
use gpui_pods::inventory::related::{Plan, Projection};

pub(super) struct Sources {
    pub(super) pods: Inventory,
    parents: Option<Inventory>,
    pods_ready: bool,
    parents_ready: bool,
    refresh: Option<Task<()>>,
    pub(super) manual: bool,
    streams: Vec<Task<()>>,
}

impl Explorer {
    pub(super) fn sync_usage(&mut self, cx: &mut Context<Self>) {
        let scope = if let Some(routes) = &self.state.routes {
            routes.table.as_ref().and_then(|t| t.support_scope())
        } else {
            let Some(kind) = &self.inv.kind else {
                return;
            };
            if kind.pods() {
                if self.state.usage.is_empty() {
                    self.poll_usage(cx);
                }
                return;
            }
            self.inv.support_scope()
        };
        // Search and primary watch changes must not turn a rejected
        // subscription into an automatic retry loop.
        if self.state.failed_support.is_some() && self.state.failed_support == scope {
            return;
        }
        self.state.failed_support = None;
        if self
            .state
            .related
            .as_ref()
            .is_some_and(|r| Some(r.pods.scope()) == scope.as_deref())
        {
            if self.state.dependencies.as_ref().is_some_and(|n| n.manual)
                && let Some(r) = &mut self.state.related
            {
                r.manual = true;
                if r.pods_ready && r.parents_ready {
                    r.streams.clear();
                }
            }
            self.refresh_totals(cx);
            return;
        }
        // A route watch can change backend namespaces without changing
        // the primary generation. Invalidate all outstanding supporting IO.
        self.state.support_epoch += 1;
        self.state.usage.clear();
        self.state.related = None;
        self.clear_usage_totals();
        let Some(scope) = scope else {
            return;
        };
        let kinds = &self.state.catalog.kinds;
        let plan = if self.state.routes.is_some() {
            Plan::routes(kinds)
        } else {
            self.inv
                .kind
                .as_ref()
                .and_then(|kind| Plan::new(kind, kinds))
        };
        let Some(plan) = plan else {
            return;
        };
        let generation = self.state.generation;
        let members = plan.members();
        let owners = plan.owners();
        let pods = Inventory::projected(generation, plan.pods.clone(), scope.clone(), members);
        let parents = plan
            .parent
            .as_ref()
            .map(|k| Inventory::projected(generation, k.clone(), scope.clone(), owners));
        let mut streams = vec![self.related_watch(plan.pods, scope.clone(), members, cx)];
        if let Some(parent) = plan.parent {
            streams.push(self.related_watch(parent, scope, owners, cx));
        }
        self.state.related = Some(Sources {
            pods,
            parents_ready: parents.is_none(),
            parents,
            pods_ready: false,
            refresh: None,
            manual: self.state.dependencies.as_ref().is_some_and(|n| n.manual),
            streams,
        });
    }

    fn related_watch(
        &self,
        kind: Kind,
        scope: Vec<String>,
        mode: Projection,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let generation = self.state.generation;
        let epoch = self.state.support_epoch;
        let host = self.state.host.clone().unwrap();
        let command = subscription(
            self.state.connection.as_ref().unwrap(),
            &kind,
            &scope,
            generation,
        );
        cx.spawn(async move |weak, cx| {
            let mut watch = Watch::new(generation);
            if let Ok(mut stream) = host.project(command, kind, scope, mode) {
                while let Some(packet) = stream.next().await {
                    let end = matches!(packet.payload, Payload::End);
                    let mut frozen = false;
                    let accepted = weak
                        .update(cx, |this, cx| {
                            if this.state.generation != generation
                                || this.state.support_epoch != epoch
                            {
                                return false;
                            }
                            let Some(r) = &mut this.state.related else {
                                return false;
                            };
                            let was_ready = r.pods_ready && r.parents_ready;
                            let (inv, ready) = match mode {
                                Projection::Members(_) => (&mut r.pods, &mut r.pods_ready),
                                Projection::Owners(_) => {
                                    (r.parents.as_mut().unwrap(), &mut r.parents_ready)
                                }
                                Projection::Table
                                | Projection::Links(_)
                                | Projection::Workload(_) => unreachable!(),
                            };
                            let revision = inv.related_revision();
                            let snapshot = matches!(
                                packet.payload,
                                Payload::Projected(_)
                                    | Payload::Change {
                                        change: Change::Snapshot { .. }
                                    }
                            );
                            if !watch.accept(packet, inv) {
                                return false;
                            }
                            *ready = inv.has_snapshot()
                                && !matches!(watch.health, Health::Failed | Health::Stale);
                            let changed = snapshot || inv.related_revision() != revision;
                            if watch.health == Health::Manual && !r.manual {
                                r.manual = true;
                                if let Some(dependencies) = &mut this.state.dependencies {
                                    dependencies.freeze();
                                }
                                cx.notify();
                            }
                            if r.pods_ready && r.parents_ready {
                                // Once a watch is forbidden, freeze both inputs together
                                // and use just the first metrics batch until manual refresh.
                                if r.manual {
                                    frozen = true;
                                    r.streams.clear();
                                }
                                if this.state.usage.is_empty() {
                                    this.poll_usage(cx);
                                }
                                if !was_ready || changed {
                                    this.refresh_totals(cx);
                                }
                            } else if was_ready {
                                this.state.usage.clear();
                                this.clear_usage_totals();
                                cx.notify();
                            }
                            true
                        })
                        .unwrap_or(false);
                    if !accepted {
                        break;
                    }
                    // Dropping the current task only takes effect when the
                    // future yields. A native stream may have buffered events.
                    if frozen || watch.health == Health::Manual {
                        return;
                    }
                    if end {
                        break;
                    }
                }
            }
            let _ = weak.update(cx, |this, cx| {
                if this.state.generation == generation && this.state.support_epoch == epoch {
                    this.state.support_epoch += 1;
                    this.state.usage.clear();
                    this.state.failed_support =
                        this.state.related.take().map(|r| r.pods.into_scope());
                    this.clear_usage_totals();
                    cx.notify();
                }
            });
        })
    }

    fn clear_usage_totals(&mut self) {
        if let Some(routes) = &mut self.state.routes {
            if let Some(t) = &mut routes.table {
                t.clear_totals();
            }
        } else {
            self.inv.clear_totals();
        }
    }
    // Batch bursts of owner changes and metrics arrivals into one table sort.
    pub(super) fn refresh_totals(&mut self, cx: &mut Context<Self>) {
        let Some(r) = &mut self.state.related else {
            return;
        };
        if r.refresh.is_some() {
            return;
        }
        let generation = self.state.generation;
        let epoch = self.state.support_epoch;
        r.refresh = Some(cx.spawn(async move |weak, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(100))
                .await;
            let _ = weak.update(cx, |this, cx| {
                if this.state.generation != generation || this.state.support_epoch != epoch {
                    return;
                }
                let Some(r) = &mut this.state.related else {
                    return;
                };
                r.refresh = None;
                if !r.pods_ready || !r.parents_ready {
                    return;
                }
                let now = usage::now();
                let changed = if let Some(routes) = &mut this.state.routes {
                    routes
                        .table
                        .as_mut()
                        .is_some_and(|t| t.aggregate(&r.pods, r.parents.as_ref(), now))
                } else {
                    this.inv.aggregate(&r.pods, r.parents.as_ref(), now)
                };
                if changed {
                    cx.notify();
                }
            });
        }));
    }
}

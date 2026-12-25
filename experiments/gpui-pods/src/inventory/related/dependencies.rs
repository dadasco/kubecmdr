//! Assemble one consistent set of dependencies for the current table.
//! Route parents span namespaces. Autoscaler targets stay in the selected scope.
use super::{Inventory, Kind, Projection, Workload, autoscaling, parents};

pub struct Links {
    generation: u64,
    primary: Kind,
    kinds: Vec<(Kind, Projection)>,
    scope: Vec<String>,
    needed: Option<Vec<Workload>>,
    unavailable: Vec<Workload>,
    pub sources: Vec<Inventory>,
}

impl Links {
    pub fn for_view(inv: &Inventory, kinds: &[Kind]) -> Option<Self> {
        let primary = inv.kind.as_ref()?;
        let generation = inv.generation;
        let (required, scope, needed) = if autoscaling::field(primary).is_some() {
            let needed = inv.scale_kinds();
            let required = needed
                .iter()
                .filter_map(|&k| Some((k.discover(kinds)?, Projection::Workload(k))))
                .collect();
            (required, inv.scope.clone(), Some(needed))
        } else {
            (parents::required(primary, kinds)?, Vec::new(), None)
        };
        let sources = required
            .iter()
            .map(|(k, mode)| Inventory::projected(generation, k.clone(), scope.clone(), *mode))
            .collect();
        Some(Self {
            generation,
            primary: primary.clone(),
            kinds: required,
            scope,
            needed,
            unavailable: vec![],
            sources,
        })
    }

    pub fn subscriptions(&self) -> impl Iterator<Item = (Kind, Projection)> + '_ {
        self.kinds.iter().cloned()
    }
    /// Workload failures are local to the rules using that kind. A missing
    /// route source can affect every parent, so keep route handling atomic.
    pub fn fail_workload(&mut self, index: usize) -> bool {
        let Some((kind, Projection::Workload(k))) = self.kinds.get(index) else {
            return false;
        };
        self.unavailable.push(*k);
        self.sources[index] = Inventory::projected(
            self.generation,
            kind.clone(),
            self.scope.clone(),
            Projection::Workload(*k),
        );
        true
    }
    pub fn partial(&self) -> bool {
        !self.unavailable.is_empty()
    }

    /// None rejects incomplete or superseded inputs. A successful install
    /// reports whether Pod membership needs to be recomputed.
    pub fn install(&self, inv: &mut Inventory) -> Option<bool> {
        if !inv.loaded
            || inv.generation != self.generation
            || inv.kind.as_ref() != Some(&self.primary)
            || self.sources.len() != self.kinds.len()
            || self
                .sources
                .iter()
                .zip(&self.kinds)
                .any(|(source, (kind, mode))| {
                    (!source.loaded
                        && !matches!(mode, Projection::Workload(k) if self.unavailable.contains(k)))
                        || source.generation != self.generation
                        || source.scope != self.scope
                        || source.kind.as_ref() != Some(kind)
                        || source.projection() != *mode
                })
        {
            return None;
        }
        if let Some(needed) = &self.needed {
            if inv.scope != self.scope || inv.scale_kinds() != *needed {
                return None;
            }
            Some(inv.resolve_scalers(&self.sources))
        } else {
            Some(parents::install(&self.sources, inv))
        }
    }
}

impl Inventory {
    pub fn needs_dependencies(&self) -> bool {
        self.kind
            .as_ref()
            .is_some_and(|k| parents::parent_kind(k).is_some() || autoscaling::field(k).is_some())
    }
    pub fn clear_dependencies(&mut self) {
        if self.needs_dependencies() {
            self.bindings.routes.clear();
            self.bindings.resolved.clear();
            self.clear_totals();
        }
    }
}

//! Node table data. Keep allocation and capacity only on Node rows.
//! CPU is in cores and memory in GiB, unlike Pod inventory samples.
use super::{Column, Entry, Inventory, usage};
use kubecmdr_model::NodeFields;
use std::collections::BTreeMap;

#[cfg(all(feature = "live", not(target_family = "wasm")))]
pub use kubecmdr_core::{Allocation, NodeAllocation, NodeSummary};
#[cfg(not(all(feature = "live", not(target_family = "wasm"))))]
pub use wire::*;
#[cfg(not(all(feature = "live", not(target_family = "wasm"))))]
mod wire {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct NodeSummary {
        pub name: String,
        pub ready: Option<bool>,
        pub cpu: Option<f64>,
        pub memory: Option<f64>,
        pub allocatable_cpu: Option<f64>,
        pub allocatable_memory: Option<f64>,
        pub timestamp: Option<String>,
    }
    #[derive(Clone, Default, serde::Deserialize)]
    pub struct NodeAllocation {
        pub cpu: Allocation,
        pub memory: Allocation,
    }
    #[derive(Clone, serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Allocation {
        pub requested: Option<f64>,
        pub limit: Option<f64>,
        pub missing_limits: u32,
        pub invalid_limit: bool,
    }
    impl Default for Allocation {
        fn default() -> Self {
            Self {
                requested: Some(0.),
                limit: None,
                missing_limits: 0,
                invalid_limit: false,
            }
        }
    }
}

/// The host summaries identify nodes only by name. A poll cannot describe
/// a Node first observed by the watch after that poll started.
#[derive(Clone, Copy)]
pub struct Poll {
    generation: u64,
    sequence: u64,
}

pub struct Node {
    pub(super) since: u64,
    pub fields: NodeFields,
    pub conditions: String,
    pub(super) capacity: Option<[Option<f64>; 2]>,
    pub(super) allocation: Option<NodeAllocation>,
}
impl Node {
    pub(super) fn new(fields: NodeFields, terminating: bool) -> Self {
        let mut conditions = fields.readiness.clone();
        if terminating {
            conditions.push_str(" Terminating");
        }
        for warning in &fields.warnings {
            conditions.push(' ');
            conditions.push_str(warning);
        }
        Self {
            fields,
            conditions,
            since: 0,
            capacity: None,
            allocation: None,
        }
    }
}

fn valid(value: Option<f64>) -> Option<f64> {
    value.filter(|v| v.is_finite() && *v >= 0.)
}

impl Inventory {
    pub fn node_poll(&self, generation: u64) -> Poll {
        Poll {
            generation,
            sequence: self.last,
        }
    }
    fn accepts_nodes(&self, poll: Poll) -> bool {
        self.generation == poll.generation
            && self.loaded
            && self.kind.as_ref().is_some_and(|k| k.nodes())
    }
    pub fn node_metrics(
        &mut self,
        poll: Poll,
        rows: Vec<NodeSummary>,
        metrics_ok: bool,
        now: i64,
    ) -> bool {
        if !self.accepts_nodes(poll) {
            return false;
        }
        self.next_expiry = i64::MAX;
        for e in self.slots.iter_mut().flatten() {
            if let Some(node) = e.row.node.as_mut() {
                node.capacity = None;
            }
            (e.cpu, e.memory, e.sampled) = (None, None, None);
        }
        for r in rows {
            let Some(&id) = self.keys.get(&format!("/{}", r.name)) else {
                continue;
            };
            let Some(e) = &mut self.slots[id] else {
                continue;
            };
            let Some(node) = e.row.node.as_mut() else {
                continue;
            };
            if node.since > poll.sequence {
                continue;
            }
            node.capacity = Some([valid(r.allocatable_cpu), valid(r.allocatable_memory)]);
            if !metrics_ok {
                continue;
            }
            let Some(at) = r.timestamp.as_deref().and_then(usage::time) else {
                continue;
            };
            if !usage::fresh(at, now) || e.created.is_some_and(|created| at < created) {
                continue;
            }
            (e.cpu, e.memory, e.sampled) = (valid(r.cpu), valid(r.memory), Some(at));
            self.next_expiry = self.next_expiry.min(at + 120000);
        }
        self.rescale_usage();
        true
    }
    pub fn node_allocations(
        &mut self,
        poll: Poll,
        mut data: Option<BTreeMap<String, NodeAllocation>>,
    ) -> bool {
        if !self.accepts_nodes(poll) {
            return false;
        }
        for e in self.slots.iter_mut().flatten() {
            if let Some(node) = e.row.node.as_mut() {
                if node.since > poll.sequence {
                    continue;
                }
                node.allocation = data
                    .as_mut()
                    .map(|map| map.remove(&e.row.name).unwrap_or_default());
            }
        }
        true
    }
}

pub struct Cell {
    pub label: String,
    pub description: String,
    /// Fractions of allocatable resources for fill, request and limit.
    pub track: Option<[Option<f32>; 3]>,
}

fn amount(value: Option<f64>) -> String {
    match value {
        None => "—".into(),
        Some(n) if n >= 0.01 && n < 1e12 => usage::amount((n * 100.).round() / 100.),
        Some(n) => usage::amount(n),
    }
}
impl Entry {
    pub fn node_cell(&self, key: Column) -> Option<Cell> {
        let node = self.row.node.as_ref()?;
        let caps = node.capacity?;
        let (used, capacity, allocation) = match key {
            Column::Cpu => (self.cpu, caps[0], node.allocation.as_ref().map(|a| &a.cpu)),
            Column::Memory => (
                self.memory,
                caps[1],
                node.allocation.as_ref().map(|a| &a.memory),
            ),
            _ => return None,
        };
        Some(node_cell(used, capacity, allocation))
    }
}
pub fn node_cell(
    used: Option<f64>,
    capacity: Option<f64>,
    allocation: Option<&Allocation>,
) -> Cell {
    let request = allocation.and_then(|a| valid(a.requested));
    let limit = allocation
        .filter(|a| !a.invalid_limit)
        .and_then(|a| valid(a.limit));
    let scale = capacity.filter(|n| *n > 0.);
    let label = |n: Option<f64>| match (n, scale) {
        (Some(value), Some(scale)) if value > scale => format!(
            "{} ({}%)",
            amount(n),
            amount(valid(Some(value / scale * 100.)))
        ),
        _ => amount(n),
    };
    let limits = match allocation {
        Some(a) if !a.invalid_limit && a.limit.is_none() => "No limit".into(),
        Some(a) if limit.is_some() && a.missing_limits > 0 => format!(
            "{} partial ({} missing limit{})",
            label(limit),
            a.missing_limits,
            if a.missing_limits == 1 { "" } else { "s" }
        ),
        _ => label(limit),
    };
    Cell {
        label: format!("{} / {}", amount(used), amount(capacity)),
        description: format!(
            "Usage {} of {} allocatable, requests {}, limits {limits}",
            label(used),
            amount(capacity),
            label(request)
        ),
        track: scale.map(|scale| {
            [used, request, limit].map(|n| n.map(|v| (v / scale).clamp(0., 1.) as f32))
        }),
    }
}

// Compare digit runs without parsing into a bounded integer or allocating.
pub(super) fn natural(mut a: &str, mut b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    while !a.is_empty() && !b.is_empty() {
        let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
        let (i, j) = (digits(a), digits(b));
        let ord = if i > 0 && j > 0 {
            let (x, y) = (
                a[..i].trim_start_matches('0'),
                b[..j].trim_start_matches('0'),
            );
            a = &a[i..];
            b = &b[j..];
            x.len().cmp(&y.len()).then_with(|| x.cmp(y))
        } else {
            let (x, y) = (a.chars().next().unwrap(), b.chars().next().unwrap());
            a = &a[x.len_utf8()..];
            b = &b[y.len_utf8()..];
            x.cmp(&y)
        };
        if ord != Ordering::Equal {
            return ord;
        }
    }
    a.len().cmp(&b.len())
}

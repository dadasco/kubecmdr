//! Project each metrics batch directly into the active Pod inventory. Times are Unix milliseconds.
use super::{Column, Inventory, Row, Value};
use crate::resources::Kind;
use serde_json::json;

#[cfg(all(feature = "live", not(target_family = "wasm")))]
pub use kubecmdr_core::{ContainerUsage, PodUsageSample};

// The WASM and synthetic builds do not link the native engine.
#[cfg(not(all(feature = "live", not(target_family = "wasm"))))]
#[derive(Clone, serde::Deserialize)]
pub struct PodUsageSample {
    pub namespace: String,
    pub name: String,
    pub uid: Option<String>,
    pub timestamp: String,
    pub containers: Vec<ContainerUsage>,
}
#[cfg(not(all(feature = "live", not(target_family = "wasm"))))]
#[derive(Clone, serde::Deserialize)]
pub struct ContainerUsage {
    pub name: String,
    pub cpu: Option<f64>,
    pub memory: Option<f64>,
}

pub fn requests(connection: &str, kind: &Kind, scope: &[String], generation: u64) -> Vec<Value> {
    if !kind.pods() {
        return vec![];
    }
    let request = |namespace: Option<&str>| json!({"type":"podUsage","view":{"connection":connection,"resource":kind.id,"namespace":namespace,"generation":generation}});
    if scope.is_empty() {
        vec![request(None)]
    } else {
        scope.iter().map(|ns| request(Some(ns))).collect()
    }
}
pub fn amount(value: f64) -> String {
    if value > 0. && value < 0.01 {
        return "<0.01".into();
    }
    if value.fract() == 0. {
        return value.to_string();
    }
    format!("{value:.2}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .into()
}
pub fn time(timestamp: &str) -> Option<i64> {
    Some(
        chrono::DateTime::parse_from_rfc3339(timestamp)
            .ok()?
            .timestamp_millis(),
    )
}
pub fn fresh(sample: i64, now: i64) -> bool {
    (now.saturating_sub(120_000)..=now.saturating_add(60_000)).contains(&sample)
}
pub(super) fn running(row: &Row) -> impl Iterator<Item = &str> {
    row.pod
        .iter()
        .flat_map(|p| p.containers.iter())
        .filter(|c| c.running)
        .map(|c| c.name.as_str())
}
pub fn add(previous: Option<f64>, reading: Option<f64>) -> Option<f64> {
    let value = previous? + reading.filter(|n| *n >= 0.)?;
    value.is_finite().then_some(value)
}
pub(super) fn project<'a>(
    identity: (&str, &str, &str),
    names: impl Iterator<Item = &'a str>,
    created: Option<i64>,
    s: &PodUsageSample,
    now: i64,
) -> Option<(i64, Option<f64>, Option<f64>)> {
    let at = time(&s.timestamp)?;
    if !fresh(at, now)
        || s.namespace != identity.0
        || s.name != identity.1
        || s.uid.as_deref().is_some_and(|id| id != identity.2)
        || created.is_some_and(|t| at < t)
        || (s.uid.is_none() && created.is_none_or(|t| at <= t))
    {
        return None;
    }
    let mut cpu = Some(0.);
    let mut memory = Some(0.);
    let mut any = false;
    for name in names {
        let c = s.containers.iter().find(|c| c.name == name)?;
        cpu = add(cpu, c.cpu.map(|v| v * 1000.));
        memory = add(memory, c.memory.map(|v| v * 1024.));
        any = true;
    }
    any.then_some((at, cpu, memory))
}

pub struct Batch {
    pub namespace: Option<String>,
    pub samples: Vec<PodUsageSample>,
}

impl Inventory {
    pub(super) fn rescale_usage(&mut self) {
        if matches!(self.column, Column::Cpu | Column::Memory) {
            self.sort_visible()
        } else {
            self.scale()
        }
    }
    pub fn update_usage(
        &mut self,
        generation: u64,
        namespace: Option<&str>,
        samples: Vec<PodUsageSample>,
        now: i64,
    ) -> bool {
        self.update_batches(
            generation,
            vec![Batch {
                namespace: namespace.map(str::to_owned),
                samples,
            }],
            now,
        )
    }
    pub fn update_batches(&mut self, generation: u64, batches: Vec<Batch>, now: i64) -> bool {
        if self.generation != generation
            || !self.loaded
            || !self.kind.as_ref().is_some_and(Kind::pods)
        {
            return false;
        }
        let mut scopes = std::collections::HashSet::new();
        for batch in &batches {
            if let Some(ns) = batch.namespace.as_deref() {
                if !self.scope.iter().any(|s| s == ns) || !scopes.insert(ns) {
                    return false;
                }
            } else if !self.scope.is_empty() || batches.len() != 1 {
                return false;
            }
        }
        if batches.is_empty() {
            return false;
        }
        if let Some(related) = &mut self.related {
            related.update(&batches, &scopes, now);
            return true;
        }
        let mut changed = false;
        // A byte per slot while ingesting avoids retaining samples or rebuilding
        // a usage-sorted index when only timestamps changed.
        let mut seen = vec![false; self.slots.len()];
        let mut key = String::new();
        for batch in &batches {
            let namespace = batch.namespace.as_deref();
            for sample in &batch.samples {
                if namespace.is_some_and(|ns| ns != sample.namespace) {
                    continue;
                }
                key.clear();
                key.push_str(&sample.namespace);
                key.push('/');
                key.push_str(&sample.name);
                let Some(&id) = self.keys.get(&key) else {
                    continue;
                };
                let Some(e) = self.slots[id].as_mut() else {
                    continue;
                };
                if let Some((at, cpu, memory)) = project(
                    (
                        e.row.namespace.as_deref().unwrap_or_default(),
                        &e.row.name,
                        &e.row.uid,
                    ),
                    running(&e.row),
                    e.created,
                    sample,
                    now,
                ) {
                    seen[id] = true;
                    changed |= (e.cpu, e.memory) != (cpu, memory);
                    (e.cpu, e.memory, e.sampled) = (cpu, memory, Some(at));
                    self.next_expiry = self.next_expiry.min(at + 120000);
                }
            }
        }
        for (id, slot) in self.slots.iter_mut().enumerate() {
            let Some(e) = slot else { continue };
            if !seen[id]
                && e.sampled.is_some()
                && (scopes.is_empty()
                    || e.row
                        .namespace
                        .as_deref()
                        .is_some_and(|ns| scopes.contains(ns)))
            {
                (e.cpu, e.memory, e.sampled) = (None, None, None);
                changed = true;
            }
        }
        if changed {
            self.rescale_usage()
        }
        true
    }
    pub fn expire_usage(&mut self, now: i64) -> bool {
        if now <= self.next_expiry {
            return false;
        }
        self.next_expiry = i64::MAX;
        let mut changed = false;
        for e in self.slots.iter_mut().flatten() {
            if let Some(t) = e.sampled {
                if fresh(t, now) {
                    self.next_expiry = self.next_expiry.min(t + 120000)
                } else {
                    (e.cpu, e.memory, e.sampled) = (None, None, None);
                    changed = true
                }
            }
        }
        if changed {
            self.rescale_usage()
        }
        changed
    }
}

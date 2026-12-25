//! The dashboard keeps one node list. History receives only complete aggregates.
use crate::inventory::{nodes::NodeSummary, usage::time};
use kubecmdr_model::WorkloadStatus::{self, *};
use std::collections::BTreeMap;

#[derive(serde::Deserialize)]
pub struct Chart {
    pub kind: String,
    pub resource: Option<String>,
    pub counts: BTreeMap<WorkloadStatus, u32>,
    pub error: Option<String>,
}

const STATUSES: [WorkloadStatus; 11] = [
    Running,
    Ready,
    Scheduled,
    Succeeded,
    Pending,
    Suspended,
    Terminating,
    Failed,
    Error,
    NotReady,
    Unknown,
];

pub fn status(w: WorkloadStatus) -> (&'static str, u32) {
    match w {
        Running => ("Running", 0x169879),
        Ready => ("Ready", 0x169879),
        Scheduled => ("Scheduled", 0x169879),
        Succeeded => ("Succeeded", 0x12604c),
        Pending => ("Pending", 0xee9b19),
        Suspended => ("Suspended", 0xb55b09),
        Terminating => ("Terminating", 0xffcd65),
        Failed => ("Failed", 0x9b2039),
        Error => ("Error", 0xd94b51),
        NotReady => ("Not ready", 0xfc8b7e),
        Unknown => ("Unknown", 0xa18f87),
    }
}
impl Chart {
    pub fn total(&self) -> u64 {
        self.counts.values().map(|&n| u64::from(n)).sum()
    }
    pub fn segments(&self) -> impl Iterator<Item = (WorkloadStatus, u32)> + '_ {
        STATUSES.into_iter().filter_map(|s| {
            self.counts
                .get(&s)
                .copied()
                .filter(|n| *n > 0)
                .map(|n| (s, n))
        })
    }
    /// Clockwise fraction measured from 12 o'clock.
    pub fn status_at(&self, fraction: f64) -> Option<WorkloadStatus> {
        let n = self.total() as f64 * fraction;
        let mut end = 0;
        self.segments().find_map(|(s, count)| {
            end += u64::from(count);
            (n < (end as f64)).then_some(s)
        })
    }
}

#[derive(Default)]
pub struct Usage {
    pub total: f64,
    pub used: f64,
    pub reporting: usize,
    pub known: usize,
}
impl Usage {
    fn add(&mut self, capacity: Option<f64>, value: Option<f64>) {
        if let Some(cap) = capacity {
            self.total += cap;
            self.known += 1;
        }
        if let Some(value) = value {
            self.used += value;
            self.reporting += 1;
        }
    }
    fn complete(&self, n: usize) -> Option<f64> {
        (n > 0 && self.reporting == n && self.used.is_finite()).then_some(self.used)
    }
    fn percent(&self, n: usize) -> Option<f64> {
        let used = self.complete(n)?;
        if self.known != n || self.total <= 0. || !self.total.is_finite() {
            return None;
        }
        Some(used / self.total * 100.).filter(|p| p.is_finite())
    }
}

pub struct Node {
    pub name: String,
    pub ready: Option<bool>,
    pub cpu: Option<f64>,
    pub memory: Option<f64>,
    pub allocatable_cpu: Option<f64>,
    pub allocatable_memory: Option<f64>,
    pub sampled: Option<i64>,
}

pub struct Summary {
    pub rows: Vec<Node>,
    pub has_usage: bool,
    pub nodes_error: Option<String>,
    pub metrics_error: Option<String>,
    pub ready: usize,
    pub unknown: usize,
    pub cpu: Usage,
    pub memory: Usage,
    pub stale: bool,
    pub invalid: bool,
    pub checked: i64,
    expires: i64,
}

impl Summary {
    pub fn new(
        mut rows: Vec<NodeSummary>,
        nodes_error: Option<String>,
        metrics_error: Option<String>,
        checked: i64,
    ) -> Self {
        if nodes_error.is_some() && metrics_error.is_some() {
            rows.clear();
        }
        let mut ready = 0;
        let mut unknown = 0;
        let valid = |n: f64| n.is_finite() && n >= 0.;
        let mut invalid = false;
        let mut has_usage = false;
        let rows = rows
            .into_iter()
            .map(|mut node| {
                // Node and Metrics APIs have separate access checks. Without
                // the inventory the host returns metrics-only membership.
                if nodes_error.is_some() {
                    node.ready = None;
                    node.allocatable_cpu = None;
                    node.allocatable_memory = None;
                }
                ready += usize::from(node.ready == Some(true));
                unknown += usize::from(node.ready.is_none());
                let (cpu, memory, sampled) = if metrics_error.is_none() {
                    let sampled = node
                        .timestamp
                        .as_deref()
                        .and_then(time)
                        .filter(|t| *t <= checked.saturating_add(60000));
                    let cpu = node.cpu.filter(|n| valid(*n));
                    let memory = node.memory.filter(|n| valid(*n));
                    let present = cpu.is_some() || memory.is_some();
                    has_usage |= present;
                    invalid |= present && sampled.is_none();
                    (cpu, memory, sampled)
                } else {
                    (None, None, None)
                };
                Node {
                    name: node.name,
                    ready: node.ready,
                    cpu,
                    memory,
                    sampled,
                    allocatable_cpu: node.allocatable_cpu.filter(|n| valid(*n)),
                    allocatable_memory: node.allocatable_memory.filter(|n| valid(*n)),
                }
            })
            .collect();
        let mut summary = Self {
            rows,
            has_usage,
            nodes_error,
            metrics_error,
            ready,
            unknown,
            cpu: Usage::default(),
            memory: Usage::default(),
            stale: false,
            invalid,
            checked,
            expires: i64::MIN,
        };
        summary.expire(checked);
        summary
    }
    pub fn expire(&mut self, now: i64) -> bool {
        if now <= self.expires {
            return false;
        }
        self.checked = now;
        self.expires = i64::MAX;
        self.cpu = Usage::default();
        self.memory = Usage::default();
        for r in &self.rows {
            let fresh = r.sampled.is_some_and(|t| {
                let expiry = t.saturating_add(120000);
                if expiry < now {
                    self.stale = true;
                    return false;
                }
                self.expires = self.expires.min(expiry);
                true
            });
            self.cpu.add(r.allocatable_cpu, r.cpu.filter(|_| fresh));
            self.memory
                .add(r.allocatable_memory, r.memory.filter(|_| fresh));
        }
        true
    }
    pub fn values(&self) -> [Option<f64>; 3] {
        if self.nodes_error.is_some() {
            return [None; 3];
        }
        let n = self.rows.len();
        [
            (n > 0 && self.unknown == 0).then_some(self.ready as f64),
            self.cpu.complete(n),
            self.memory.complete(n),
        ]
    }
    pub fn percentages(&self) -> [Option<f64>; 3] {
        let n = self.rows.len();
        [
            self.values()[0].map(|r| r / n as f64 * 100.),
            self.cpu.percent(n),
            self.memory.percent(n),
        ]
    }
}

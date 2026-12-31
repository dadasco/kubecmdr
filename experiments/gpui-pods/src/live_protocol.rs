use crate::resources::Kind;
mod pages;
use kubecmdr_model::Change;
pub use pages::Pages;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Clone)]
pub struct Choice {
    pub label: String,
    pub command: Value,
}
pub mod browser;
pub mod connections;
pub mod gke;
pub mod recovery;
pub mod secrets;
pub fn subscription(connection: &str, k: &Kind, scope: &[String], generation: u64) -> Value {
    let mut view =
        json!({"connection":connection,"resource":k.id,"namespace":null,"generation":generation});
    if k.namespaced && scope.len() > 1 {
        return json!({"type":"namespaces","view":view,"namespaces":scope});
    }
    if k.namespaced
        && let Some(n) = scope.first()
    {
        view["namespace"] = n.clone().into()
    }
    json!({"type":"view","view":view})
}

#[derive(Deserialize)]
pub struct Packet {
    pub generation: u64,
    pub sequence: u64,
    pub payload: Payload,
}
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Payload {
    #[cfg(feature = "volume-browser")]
    VolumeStatus {
        status: crate::volumes::Status,
    },
    #[cfg(feature = "volume-browser")]
    VolumeRead {
        result: Value,
    },
    #[cfg(feature = "pod-files")]
    PodFiles {
        result: Value,
    },
    // Produced only inside the local adapters, never accepted from the wire.
    #[serde(skip)]
    Projected(Box<crate::inventory::Incoming>),
    SnapshotPage {
        offset: usize,
        total: usize,
        objects: Vec<Value>,
    },
    Change {
        change: Change,
    },
    Status {
        message: String,
    },
    Log {
        chunk: String,
    },
    PodMetrics(crate::pod_metrics::Reading),
    MetricHistory(crate::trends::CloudHistory),
    ClusterInfo {
        nodes: Vec<crate::inventory::nodes::NodeSummary>,
        #[serde(rename = "nodesError")]
        nodes_error: Option<String>,
        #[serde(rename = "metricsError")]
        metrics_error: Option<String>,
    },
    Workloads {
        #[serde(default)]
        charts: Vec<crate::cluster_info::Chart>,
        allocations:
            Option<std::collections::BTreeMap<String, crate::inventory::nodes::NodeAllocation>>,
    },
    FluxGraph {
        snapshot: crate::inventory::flux::graph::Snapshot,
    },
    Flux {
        snapshot: crate::inventory::flux::Snapshot,
    },
    Routes {
        snapshot: crate::inventory::related::route_table::Snapshot,
    },
    PodUsage {
        samples: Vec<crate::inventory::usage::PodUsageSample>,
    },
    End,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Health {
    Loading,
    Loaded,
    Live,
    Stale,
    Manual,
    Failed,
}
impl Health {
    pub fn label(self) -> &'static str {
        match self {
            Self::Loading => "Loading…",
            Self::Loaded => "Loaded",
            Self::Live => "Live",
            Self::Stale => "Disconnected · stale",
            Self::Manual => "Manual refresh",
            Self::Failed => "Load failed",
        }
    }
}

pub struct Watch {
    pub health: Health,
    generation: u64,
    last: u64,
    loaded: bool,
}
impl Watch {
    pub fn new(generation: u64) -> Self {
        Self {
            generation,
            last: 0,
            loaded: false,
            health: Health::Loading,
        }
    }
    pub fn refreshing(generation: u64) -> Self {
        Self {
            loaded: true,
            ..Self::new(generation)
        }
    }
    pub fn fail(&mut self) {
        if self.health != Health::Manual {
            self.health = if self.loaded {
                Health::Stale
            } else {
                Health::Failed
            }
        }
    }
    pub fn accept(&mut self, p: Packet, inv: &mut crate::inventory::Inventory) -> bool {
        if p.generation != self.generation || p.sequence <= self.last {
            return false;
        }
        match p.payload {
            Payload::Projected(rows) => {
                if !rows.install(p.sequence, inv) {
                    return false;
                }
                self.loaded = true;
                self.health = Health::Loaded;
            }
            Payload::Change { change } => {
                let snapshot = matches!(change, Change::Snapshot { .. });
                if !inv.apply(p.sequence, change) {
                    return false;
                }
                if snapshot {
                    self.health = Health::Loaded
                }
                self.loaded = true
            }
            Payload::Status { message } => {
                self.health = match message.as_str() {
                    "Watching" if self.loaded => Health::Live,
                    m if m.starts_with("Watch unavailable") => Health::Manual,
                    _ => Health::Stale,
                }
            }
            #[cfg(feature = "pod-files")]
            Payload::PodFiles { .. } => self.fail(),
            #[cfg(feature = "volume-browser")]
            Payload::VolumeStatus { .. } | Payload::VolumeRead { .. } => self.fail(),
            Payload::End => self.fail(),
            Payload::SnapshotPage { .. }
            | Payload::Log { .. }
            | Payload::ClusterInfo { .. }
            | Payload::FluxGraph { .. }
            | Payload::Flux { .. }
            | Payload::Routes { .. }
            | Payload::Workloads { .. }
            | Payload::PodUsage { .. }
            | Payload::PodMetrics(_)
            | Payload::MetricHistory(_) => {
                return false;
            }
        }
        self.last = p.sequence;
        true
    }
}

/// Keep the stable code and retry flag only. Never display arbitrary transport error text.
#[derive(Deserialize, Debug)]
pub struct FeedFailure {
    pub code: String,
    pub retryable: bool,
}
impl FeedFailure {
    pub fn interrupted() -> Self {
        Self {
            code: "network".into(),
            retryable: true,
        }
    }
    pub fn history_message(&self, pod: bool) -> &'static str {
        match self.code.as_str() {
            "forbidden" if pod => {
                "Check monitoring.timeSeries.list access and Pod read permissions."
            }
            "forbidden" => "Check monitoring.timeSeries.list access.",
            "insufficient_scope" | "reauthenticate" | "unauthorized" => {
                "Sign in again with monitoring.read access."
            }
            "api_disabled" => "Enable the Cloud Monitoring API in the consuming project.",
            _ => "Refresh to try again.",
        }
    }
}

//! Discovery and list schema shared by the desktop and web adapters.
use crate::inventory::{COLUMNS, Column, Entry};
use serde::Deserialize;
use serde_json::Value;

#[derive(Clone, Deserialize, Debug, PartialEq, Eq)]
pub struct Kind {
    pub id: String,
    pub group: String,
    pub version: String,
    pub kind: String,
    pub plural: String,
    pub namespaced: bool,
    pub section: String,
}

pub const SECTIONS: [(&str, &str); 6] = [
    ("Cluster", "Server"),
    ("Workloads", "Box"),
    ("Network", "Cable"),
    ("Configuration", "FileSliders"),
    ("Storage", "Database"),
    ("Discovered", "Layers"),
];

impl Kind {
    pub fn core(&self, name: &str) -> bool {
        self.group.is_empty() && self.version == "v1" && self.kind == name
    }
    pub fn nodes(&self) -> bool {
        self.core("Node") && !self.namespaced && self.plural == "nodes"
    }
    pub fn pods(&self) -> bool {
        self.core("Pod") && self.namespaced && self.plural == "pods"
    }
    pub fn secret(&self) -> bool {
        self.core("Secret") && self.namespaced && self.plural == "secrets"
    }
    pub fn title(&self) -> String {
        if self.section == "Discovered" {
            return format!(
                "{} · {}/{}",
                self.kind,
                if self.group.is_empty() {
                    "core"
                } else {
                    &self.group
                },
                self.version
            );
        }
        if let Some(prefix) = self.kind.strip_suffix("Policy") {
            return format!("{prefix}Policies");
        }
        format!(
            "{}{}",
            self.kind,
            if self.kind.ends_with("Class") || self.kind == "Ingress" {
                "es"
            } else {
                "s"
            }
        )
    }
    pub fn accepts(&self, o: &Value, scope: &[String]) -> bool {
        let meta = &o["metadata"];
        let api = o["apiVersion"].as_str().unwrap_or_default();
        let ns = meta["namespace"].as_str().filter(|n| !n.is_empty());
        if o["kind"] != self.kind
            || (if self.group.is_empty() {
                api != self.version
            } else {
                api.split_once('/') != Some((&self.group, &self.version))
            })
            || self.namespaced != ns.is_some()
            || !scope.is_empty() && !scope.iter().any(|n| Some(n.as_str()) == ns)
        {
            return false;
        }
        if self.secret() {
            // Only accept the summary contract. Never project a full Secret.
            return o.as_object().is_some_and(|o| {
                o.keys().all(|k| {
                    matches!(
                        k.as_str(),
                        "metadata" | "apiVersion" | "kind" | "keys" | "type"
                    )
                })
            }) && meta.as_object().is_some_and(|m| {
                m.keys().all(|k| {
                    matches!(
                        k.as_str(),
                        "name" | "namespace" | "uid" | "creationTimestamp" | "resourceVersion"
                    )
                })
            }) && o["keys"]
                .as_array()
                .is_some_and(|a| a.iter().all(Value::is_string));
        }
        true
    }
    pub fn columns(&self, first: Option<&Entry>) -> Vec<(Column, String)> {
        use Column::*;
        if self.pods() {
            return COLUMNS.iter().map(|(k, s)| (*k, s.to_string())).collect();
        }
        let mut cols = vec![(Name, "Name".into())];
        if self.namespaced {
            cols.push((Namespace, "Namespace".into()))
        }
        if self.core("Service") {
            cols.extend([
                (ClusterIp, "Cluster IP".into()),
                (ExternalIp, "External IP".into()),
                (Ports, "Ports".into()),
            ])
        } else if self.nodes() {
            cols.extend([
                (Address, "IP Address".into()),
                (Version, "Kube Version".into()),
                (Schedule, "Schedulable".into()),
                (Conditions, "Conditions".into()),
                (Cpu, "CPU (cores)".into()),
                (Memory, "Memory (GiB)".into()),
            ])
        } else if let Some(c) = first.and_then(|e| e.row.configuration.as_ref()) {
            cols.extend(
                c.cells
                    .iter()
                    .enumerate()
                    .map(|(i, c)| (Config(i), c.label.clone())),
            )
        } else {
            if matches!(
                self.kind.as_str(),
                "Deployment"
                    | "ReplicaSet"
                    | "DaemonSet"
                    | "StatefulSet"
                    | "ReplicationController"
                    | "Job"
            ) {
                cols.push((Ready, "Ready".into()))
            }
            cols.push((Status, "Status".into()));
            if self.core("PersistentVolume") {
                cols.extend([
                    (ClaimNamespace, "Claim namespace".into()),
                    (Claim, "Claim".into()),
                ])
            }
        }
        cols.push((Age, "Age".into()));
        cols
    }
}

pub fn discover(mut kinds: Vec<Kind>) -> Vec<Kind> {
    let modern = kinds
        .iter()
        .any(|k| k.group == "events.k8s.io" && k.plural == "events");
    kinds.retain(|k| {
        !k.id.is_empty()
            && !k.plural.contains('/')
            && !(modern && k.group.is_empty() && k.plural == "events")
            && (!k.group.is_empty() || (k.kind != "Secret" && k.plural != "secrets") || k.secret())
    });
    for k in &mut kinds {
        if k.secret() {
            k.section = "Configuration".into()
        }
        if !SECTIONS.iter().any(|(title, _)| *title == k.section) {
            k.section = "Discovered".into()
        }
    }
    kinds.sort_by_cached_key(|k| {
        (
            !k.pods(),
            SECTIONS.iter().position(|(s, _)| *s == k.section),
            k.group.clone(),
            k.title(),
        )
    });
    kinds
}

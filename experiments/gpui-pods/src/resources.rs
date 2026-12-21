//! Discovery and list schema shared by the desktop and web adapters.
use crate::inventory::{COLUMNS, Column};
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
    pub fn namespaces(&self) -> bool {
        self.core("Namespace") && self.plural == "namespaces" && !self.namespaced
    }
    pub fn nodes(&self) -> bool {
        self.core("Node") && !self.namespaced && self.plural == "nodes"
    }
    pub fn pods(&self) -> bool {
        self.core("Pod") && self.namespaced && self.plural == "pods"
    }
    pub fn flux(&self) -> bool {
        self.namespaced
            && match self.group.as_str() {
                "source.toolkit.fluxcd.io" => matches!(
                    self.kind.as_str(),
                    "GitRepository" | "HelmRepository" | "OCIRepository" | "Bucket" | "HelmChart"
                ),
                "helm.toolkit.fluxcd.io" => self.kind == "HelmRelease",
                "kustomize.toolkit.fluxcd.io" => self.kind == "Kustomization",
                _ => false,
            }
    }
    pub fn cronjobs(&self) -> bool {
        self.group == "batch"
            && self.kind == "CronJob"
            && self.plural == "cronjobs"
            && self.namespaced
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
    // Build the schema once per inventory. Project an empty object for
    // configuration kinds so even an empty list has the model's column order.
    pub(super) fn columns(&self) -> Vec<(Column, String)> {
        use Column::*;
        if self.pods() {
            return COLUMNS.iter().map(|(k, s)| (*k, s.to_string())).collect();
        }
        let mut cols = vec![(Name, "Name".into())];
        if self.core("PersistentVolume") {
            cols.extend([
                (ClaimNamespace, "Claim namespace".into()),
                (Claim, "Claim name".into()),
            ]);
        }
        if self.namespaced {
            cols.push((Namespace, "Namespace".into()))
        }
        if self.nodes() {
            cols.extend([
                (Address, "IP Address".into()),
                (Version, "Kube Version".into()),
                (Schedule, "Schedulable".into()),
                (Conditions, "Conditions".into()),
                (Cpu, "CPU (cores)".into()),
                (Memory, "Memory (GiB)".into()),
            ]);
        } else if self.secret() {
            cols.extend([(Config(0), "Type".into()), (Config(1), "Keys".into())]);
        } else if let Some(config) = self.configuration() {
            cols.extend(
                config
                    .cells
                    .into_iter()
                    .enumerate()
                    .map(|(i, c)| (Config(i), c.label)),
            );
        } else {
            if self.namespaced
                && matches!(
                    (
                        self.group.as_str(),
                        self.plural.as_str(),
                        self.kind.as_str()
                    ),
                    ("apps", "deployments", "Deployment")
                        | ("apps", "replicasets", "ReplicaSet")
                        | ("apps", "daemonsets", "DaemonSet")
                        | ("apps", "statefulsets", "StatefulSet")
                        | ("batch", "jobs", "Job")
                )
            {
                cols.push((Ready, "Ready".into()))
            }
            cols.push((Status, "Status".into()));
            if self.core("Service") {
                cols.extend([
                    (ClusterIp, "Cluster IP".into()),
                    (ExternalIp, "External IP".into()),
                    (Ports, "Ports".into()),
                ]);
            }
        }
        if crate::inventory::related::target(self).is_some() {
            cols.extend([(Cpu, "CPU".into()), (Memory, "Memory".into())]);
        }
        cols.push((Age, "Age".into()));
        cols
    }
    fn configuration(&self) -> Option<kubecmdr_model::Configuration> {
        if self.section != "Configuration" {
            return None;
        }
        let api = if self.group.is_empty() {
            self.version.clone()
        } else {
            format!("{}/{}", self.group, self.version)
        };
        kubecmdr_model::configuration(&serde_json::json!({"apiVersion":api,"kind":self.kind}))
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

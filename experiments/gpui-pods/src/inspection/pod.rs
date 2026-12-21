//! Build fields for one selected Pod when the details snapshot or tab changes.
use crate::pod_containers::{items, state_label};
use serde_json::Value;
mod configuration;
mod storage;

#[derive(Debug, PartialEq)]
pub enum Warning {
    Scheduling(String),
    Container { name: String, detail: String },
}

#[derive(Debug)]
pub struct Condition {
    pub label: String,
    pub status: String,
    pub explanation: String,
    pub time: Option<String>,
}

#[derive(Default, Debug)]
pub struct Section {
    pub title: String,
    pub fields: Vec<(String, String)>,
    pub conditions: Vec<Condition>,
    pub mounts: Option<Vec<(String, String)>>,
}
impl Section {
    fn new(title: &str) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }
    fn push(&mut self, label: &str, value: impl Into<String>) {
        let value = value.into();
        if !value.is_empty() {
            self.fields.push((label.into(), value));
        }
    }
    fn add(&mut self, label: &str, v: &Value) {
        match v {
            Value::Null => (),
            Value::String(s) => self.push(label, s),
            Value::Array(a) if a.is_empty() => (),
            Value::Array(_) | Value::Object(_) => {
                self.push(label, serde_json::to_string_pretty(v).unwrap_or_default())
            }
            _ => self.push(label, v.to_string()),
        }
    }
    fn select(&mut self, v: &Value, fields: &[(&str, &str)]) {
        for (key, label) in fields {
            self.add(label, &v[*key]);
        }
    }
}
fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

#[derive(Default)]
pub struct Page {
    pub warnings: Vec<Warning>,
    pub sections: Vec<Section>,
}
impl Page {
    pub fn overview(pod: &Value, format: impl Fn(&str) -> String) -> Self {
        let meta = &pod["metadata"];
        let spec = &pod["spec"];
        let status = &pod["status"];
        let containers = items(pod);
        let mut warnings = Vec::new();
        let mut conditions = Section::new("Conditions");
        for c in list(&status["conditions"]) {
            if c["type"] == "PodScheduled" && c["status"] == "False" && warnings.is_empty() {
                warnings.push(Warning::Scheduling(text(&c["reason"]).into()));
            }
            conditions.conditions.push(Condition {
                label: text(&c["type"]).into(),
                status: text(&c["status"]).into(),
                explanation: [text(&c["reason"]), text(&c["message"])]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · "),
                time: c["lastTransitionTime"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(&format),
            });
        }
        for c in containers.iter().filter(|c| c.failing()) {
            let mut detail = c.state();
            if c.status["ready"] == false {
                detail.push_str(" · Not ready");
            }
            if c.status["lastState"]["terminated"].is_object() {
                detail.push_str(" · Previous · ");
                detail.push_str(&state_label(&c.status["lastState"]));
            }
            warnings.push(Warning::Container {
                name: c.name.to_owned(),
                detail,
            });
        }
        let mut summary = Section::new("Pod");
        summary.add("Phase", &status["phase"]);
        summary.push(
            "Container names",
            containers
                .iter()
                .map(|c| c.name)
                .collect::<Vec<_>>()
                .join(", "),
        );
        summary.select(status, &[("reason", "Reason"), ("message", "Message")]);
        for owner in list(&meta["ownerReferences"]) {
            summary.push(
                if owner["controller"] == true {
                    "Controlled by"
                } else {
                    "Owner"
                },
                format!("{} / {}", text(&owner["kind"]), text(&owner["name"])),
            );
        }
        summary.add("Node", &spec["nodeName"]);
        summary.select(status, &[("podIP", "Pod IP"), ("hostIP", "Host IP")]);
        for (label, v) in [
            ("Created", &meta["creationTimestamp"]),
            ("Started", &status["startTime"]),
        ] {
            if let Some(s) = v.as_str().filter(|s| !s.is_empty()) {
                summary.push(label, format(s));
            }
        }
        summary.add("UID", &meta["uid"]);
        let mut config = Section::new("Configuration");
        config.add("Service account", &spec["serviceAccountName"]);
        config.add("QoS class", &status["qosClass"]);
        config.select(
            spec,
            &[
                ("restartPolicy", "Restart policy"),
                ("terminationGracePeriodSeconds", "Grace period (s)"),
                ("priority", "Priority"),
                ("priorityClassName", "Priority class"),
                ("runtimeClassName", "Runtime class"),
                ("securityContext", "Security context"),
            ],
        );
        Self {
            warnings,
            sections: vec![summary, config, conditions],
        }
    }
}

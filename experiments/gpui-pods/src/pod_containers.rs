//! Borrow the one selected Pod snapshot. No container or environment values persist in UI state.
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// Render only for visible indicators. Keep the compact inventory free of label strings.
pub fn indicator_label(item: &kubecmdr_model::ContainerIndicator) -> String {
    use std::fmt::Write;
    let state = match item.state.as_str() {
        "ready" => "Ready",
        "unready" => "Running, not ready",
        "waiting" => "Waiting",
        "failed" => "Failed",
        "completed" => "Completed",
        _ => "Unknown",
    };
    let mut label = format!("{} ({}) · {state}", item.name, item.role);
    if let Some(reason) = item.reason.as_deref().filter(|s| !s.is_empty()) {
        label.push_str(" · ");
        label.push_str(reason);
    }
    match item.restarts {
        None => label.push_str(" · Restarts unknown"),
        Some(1) => label.push_str(" · 1 restart"),
        Some(n) => write!(label, " · {n} restarts").unwrap(),
    }
    label
}

pub struct Container<'a> {
    pub name: &'a str,
    pub role: &'static str,
    pub spec: &'a Value,
    pub status: &'a Value,
}
impl Container<'_> {
    pub fn failing(&self) -> bool {
        let state = &self.status["state"];
        state["waiting"]["reason"]
            .as_str()
            .is_some_and(|s| !matches!(s, "" | "ContainerCreating" | "PodInitializing"))
            || state["terminated"]["exitCode"]
                .as_i64()
                .is_some_and(|n| n != 0)
            || (state["running"].is_object()
                && self.status["ready"] == false
                && matches!(self.role, "Application" | "Init sidecar"))
    }
    pub fn state(&self) -> String {
        state_label(&self.status["state"])
    }
}
pub fn state_label(state: &Value) -> String {
    let exit = &state["terminated"];
    if exit.is_object() {
        let reason = exit["reason"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("Terminated");
        return exit["exitCode"].as_i64().map_or_else(
            || reason.to_owned(),
            |code| format!("{reason} · exit {code}"),
        );
    }
    if state["waiting"].is_object() {
        return state["waiting"]["reason"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("Waiting")
            .into();
    }
    if state["running"].is_object() {
        "Running".into()
    } else {
        "Unknown".into()
    }
}
pub fn items(pod: &Value) -> Vec<Container<'_>> {
    let mut out = vec![];
    for (field, states, role) in [
        ("containers", "containerStatuses", "Application"),
        ("initContainers", "initContainerStatuses", "Init"),
        (
            "ephemeralContainers",
            "ephemeralContainerStatuses",
            "Ephemeral",
        ),
    ] {
        let status: HashMap<_, _> = pod["status"][states]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| Some((s["name"].as_str()?, s)))
            .collect();
        for spec in pod["spec"][field].as_array().into_iter().flatten() {
            if let Some(name) = spec["name"].as_str().filter(|s| !s.is_empty()) {
                let role = if role == "Init" && spec["restartPolicy"] == "Always" {
                    "Init sidecar"
                } else {
                    role
                };
                out.push(Container {
                    name,
                    role,
                    spec,
                    status: status.get(name).copied().unwrap_or(&Value::Null),
                })
            }
        }
    }
    out
}
#[derive(Default)]
pub struct Opened {
    names: Option<HashSet<String>>,
    revealed: Option<(String, usize)>,
}
impl Opened {
    pub fn refresh(&mut self, pod: &Value) {
        self.hide();
        let data = items(pod);
        let initialize = self.names.as_ref().is_none_or(|names| !names.is_empty());
        let names = self.names.get_or_insert_with(HashSet::new);
        names.retain(|name| data.iter().any(|c| name == c.name));
        if initialize
            && names.is_empty()
            && let Some(first) = data.iter().find(|c| c.failing()).or_else(|| data.first())
        {
            names.insert(first.name.to_owned());
        }
    }
    pub fn has(&self, name: &str) -> bool {
        self.names.as_ref().is_some_and(|ns| ns.contains(name))
    }
    pub fn inspect(&mut self, name: &str) {
        self.hide();
        self.names = Some(HashSet::from([name.into()]));
    }
    pub fn toggle(&mut self, name: &str) {
        self.hide();
        let names = self.names.get_or_insert_with(HashSet::new);
        if !names.remove(name) {
            names.insert(name.to_owned());
        }
    }
    pub fn hide(&mut self) {
        self.revealed = None;
    }
    pub fn visible(&self, name: &str, i: usize) -> bool {
        self.revealed
            .as_ref()
            .is_some_and(|(n, j)| n == name && *j == i)
    }
    pub fn toggle_variable(&mut self, name: &str, i: usize) {
        self.revealed = (self.has(name) && !self.visible(name, i)).then(|| (name.to_owned(), i));
    }
}
#[derive(Debug, PartialEq)]
pub enum Variable<'a> {
    Reference(String),
    Hidden,
    Shown(&'a str),
}
pub fn variable(v: &Value, visible: bool) -> Variable<'_> {
    let source = &v["valueFrom"];
    if !source.is_null() {
        for (key, label) in [("secretKeyRef", "Secret"), ("configMapKeyRef", "ConfigMap")] {
            let target = &source[key];
            if target.is_object() {
                return Variable::Reference(format!(
                    "{label} · {} / {}",
                    target["name"].as_str().unwrap_or("—"),
                    target["key"].as_str().unwrap_or("—")
                ));
            }
        }
        return Variable::Reference(source.to_string());
    }
    if visible {
        Variable::Shown(
            v["value"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("(empty)"),
        )
    } else {
        Variable::Hidden
    }
}

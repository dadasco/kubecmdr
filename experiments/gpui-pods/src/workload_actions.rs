//! Confirmation state for an immutable, UID-bound workload target.
use crate::resources::Kind;
use serde_json::{Value, json};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Restart,
    Scale,
    Delete,
}
use Action::*;
impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Restart => "Restart",
            Scale => "Scale",
            Delete => "Delete",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Checking,
    Allowed,
    Denied,
    Unknown,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Menu,
    Reading,
    Confirm(Action),
    Sending(Action),
    Done(Action),
    Denied,
    Rejected(Action),
    Unknown(Action),
    Stale,
    ReadFailed,
}

pub fn replicas(value: &str) -> Option<i32> {
    if value.bytes().all(|b| b.is_ascii_digit()) {
        value.parse().ok()
    } else {
        None
    }
}

pub struct Notice {
    pub text: String,
    pub error: bool,
}

pub struct Session {
    object: Value,
    kind: &'static str,
    reply: &'static str,
    access: [Access; 3],
    scale: Option<(i32, String)>,
    pub stage: Stage,
}
impl Session {
    pub fn supported(k: &Kind) -> bool {
        k.group == "apps"
            && k.version == "v1"
            && k.namespaced
            && matches!(
                (k.kind.as_str(), k.plural.as_str()),
                ("Deployment", "deployments") | ("StatefulSet", "statefulsets")
            )
    }
    pub fn new(k: &Kind, object: Value) -> Option<Self> {
        if !Self::supported(k)
            || ["uid", "name", "namespace"]
                .iter()
                .any(|key| object[key].as_str().is_none_or(str::is_empty))
        {
            return None;
        }
        let (kind, reply) = if k.kind == "Deployment" {
            ("Deployment", "deployment")
        } else {
            ("StatefulSet", "statefulSet")
        };
        Some(Self {
            object,
            kind,
            reply,
            access: [Access::Checking; 3],
            scale: None,
            stage: Stage::Menu,
        })
    }
    pub fn kind(&self) -> &'static str {
        self.kind
    }
    pub fn name(&self) -> &str {
        self.object["name"].as_str().unwrap()
    }
    pub fn namespace(&self) -> &str {
        self.object["namespace"].as_str().unwrap()
    }
    pub fn current(&self) -> Option<i32> {
        self.scale.as_ref().map(|(n, _)| *n)
    }
    pub fn access(&self, a: Action) -> Access {
        self.access[a as usize]
    }
    fn command(&self, verb: &str, suffix: &str) -> Value {
        json!({"type":format!("{verb}{}{suffix}",self.kind),"object":self.object})
    }
    pub fn check(&self, a: Action) -> Value {
        self.command("check", a.label())
    }
    pub fn checked(&mut self, a: Action, v: Value) {
        if self.stage != Stage::Menu || self.access(a) != Access::Checking {
            return;
        }
        self.access[a as usize] = match (
            v["type"] == format!("{}{}Access", self.reply, a.label()),
            v["allowed"].as_bool(),
        ) {
            (true, Some(true)) => Access::Allowed,
            (true, Some(false)) => Access::Denied,
            _ => Access::Unknown,
        };
    }
    pub fn choose(&mut self, a: Action) -> Option<Value> {
        if self.stage != Stage::Menu || self.access(a) != Access::Allowed {
            return None;
        }
        if a == Scale {
            self.stage = Stage::Reading;
            return Some(self.command("read", "Scale"));
        }
        self.stage = Stage::Confirm(a);
        None
    }
    pub fn read_scale(&mut self, v: Value) {
        if self.stage != Stage::Reading {
            return;
        }
        if v["type"] == format!("{}Scale", self.reply)
            && let Some(n) = v["replicas"].as_u64().and_then(|n| i32::try_from(n).ok())
            && let Some(rv) = v["resourceVersion"]
                .as_str()
                .filter(|v| !v.trim().is_empty())
        {
            self.scale = Some((n, rv.to_owned()));
            self.stage = Stage::Confirm(Scale)
        } else {
            self.stage = Stage::ReadFailed
        }
    }
    pub fn allowed(&self, input: &str) -> bool {
        match self.stage {
            Stage::Confirm(Restart) => true,
            Stage::Confirm(Delete) => input == self.name(),
            Stage::Confirm(Scale) => self
                .current()
                .is_some_and(|old| replicas(input).is_some_and(|n| n != old)),
            _ => false,
        }
    }
    pub fn submit(&mut self, input: &str) -> Option<Value> {
        let Stage::Confirm(a) = self.stage else {
            return None;
        };
        if !self.allowed(input) {
            return None;
        }
        let mut cmd = self.command(&a.label().to_ascii_lowercase(), "");
        if a == Scale {
            cmd["replicas"] = json!(replicas(input)?);
            cmd["resourceVersion"] = json!(self.scale.as_ref()?.1);
        }
        self.stage = Stage::Sending(a);
        Some(cmd)
    }
    pub fn finish(&mut self, v: Value) {
        let Stage::Sending(a) = self.stage else {
            return;
        };
        let suffix = match a {
            Restart => "Restarted",
            Scale => "Scaled",
            Delete => "Deleted",
        };
        self.stage = if v["type"] == format!("{}{suffix}", self.reply) {
            Stage::Done(a)
        } else {
            Stage::Unknown(a)
        }
    }
    pub fn failed(&mut self, code: &str) {
        if let Stage::Sending(a) = self.stage {
            self.stage = match code {
                "forbidden" => Stage::Denied,
                "rejected" | "notFound" | "invalidResource" => Stage::Rejected(a),
                _ => Stage::Unknown(a),
            }
        }
    }
    pub fn notification(&self) -> Option<Notice> {
        let target = || format!("{}/{}", self.namespace(), self.name());
        let text = match self.stage {
            Stage::Done(action) => {
                let operation = if action == Delete {
                    "Deletion"
                } else {
                    action.label()
                };
                format!("{operation} requested for {}.", target())
            }
            Stage::ReadFailed => format!(
                "Could not read replicas for {}. Refresh and try again.",
                target()
            ),
            Stage::Denied => format!("Access denied for {}.", target()),
            Stage::Rejected(action) => {
                let label = if self.kind == "Deployment" {
                    "deployment"
                } else {
                    self.kind
                };
                format!(
                    "{} rejected for {}. Refresh and check the {label}.",
                    action.label(),
                    target()
                )
            }
            Stage::Unknown(action) => format!(
                "Could not confirm {} for {}. Check live status before retrying.",
                action.label().to_ascii_lowercase(),
                target()
            ),
            _ => return None,
        };
        Some(Notice {
            text,
            error: !matches!(self.stage, Stage::Done(_)),
        })
    }
    pub fn invalidate(&mut self) {
        if matches!(self.stage, Stage::Menu | Stage::Reading | Stage::Confirm(_)) {
            self.stage = Stage::Stale
        }
    }
}

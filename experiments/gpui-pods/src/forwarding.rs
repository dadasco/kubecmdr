//! Targets are bound to a specific watch generation. Issued listeners outlive the view.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Scheme {
    Tcp,
    Http,
    Https,
}
impl Scheme {
    pub fn default_for(port: u16) -> Self {
        match port {
            443 => Self::Https,
            80 | 8080 | 9090 => Self::Http,
            _ => Self::Tcp,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Tcp => "TCP",
            Self::Http => "HTTP",
            Self::Https => "HTTPS",
        }
    }
}
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Active,
    Reconnecting,
}
#[derive(Clone, Deserialize, PartialEq, Eq)]
pub struct Forward {
    pub id: String,
    pub name: String,
    pub namespace: String,
    pub uid: String,
    pub kind: String,
    pub remote: u16,
    pub local: u16,
    pub scheme: Scheme,
    pub status: Status,
}
impl Forward {
    pub fn url(&self) -> Option<String> {
        if self.status != Status::Active || self.local == 0 {
            return None;
        }
        let scheme = match self.scheme {
            Scheme::Http => "http",
            Scheme::Https => "https",
            _ => return None,
        };
        Some(format!("{scheme}://127.0.0.1:{}", self.local))
    }
    pub fn address(&self) -> String {
        format!("127.0.0.1:{}", self.local)
    }
}
#[derive(Clone, PartialEq, Eq)]
pub struct Target {
    pub object: Value,
    pub kind: String,
    pub remote: u16,
    pub target: Option<String>,
}
impl Target {
    pub fn matches(&self, f: &Forward) -> bool {
        self.kind == f.kind
            && self.remote == f.remote
            && self.object["uid"] == f.uid
            && self.object["name"] == f.name
            && self.object["namespace"] == f.namespace
    }
    pub fn start(&self, local: &str, scheme: Scheme) -> Option<Value> {
        let port = if local.is_empty() {
            None
        } else {
            if !local.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            Some(local.parse::<u16>().ok().filter(|n| *n > 0)?)
        };
        (self.remote>0).then(||json!({"type":"startForward","object":self.object,"local":port,"remote":self.remote,"scheme":scheme}))
    }
}
#[derive(Default, Deserialize)]
pub struct Snapshot {
    pub items: Vec<Forward>,
    pub failures: Vec<Failure>,
}
#[derive(Deserialize)]
pub struct Failure {
    pub id: String,
    pub message: String,
}
impl Snapshot {
    pub fn parse(v: Value) -> Option<Self> {
        if v["type"] != "forwards" {
            return None;
        }
        let s: Self = serde_json::from_value(v).ok()?;
        let mut ids = std::collections::HashSet::new();
        if s.items
            .iter()
            .any(|f| f.id.is_empty() || f.local == 0 || f.remote == 0 || !ids.insert(&f.id))
        {
            return None;
        }
        if s.failures
            .iter()
            .any(|f| f.id.is_empty() || !ids.insert(&f.id))
        {
            return None;
        }
        Some(s)
    }
}

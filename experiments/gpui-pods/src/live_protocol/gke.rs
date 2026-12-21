//! The account comes from Connections. Discovery is optional and never grants access.
use super::Choice;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
}

pub fn projects(mut reply: Value) -> Option<Vec<Project>> {
    if reply["type"] != "projects" {
        return None;
    }
    serde_json::from_value(reply["projects"].take()).ok()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Endpoint {
    Dns,
    Ip,
}

#[derive(Deserialize)]
pub struct Cluster {
    project: String,
    pub name: String,
    pub location: String,
    pub status: String,
    endpoints: Vec<Endpoint>,
}

#[derive(Deserialize)]
pub struct Page {
    pub clusters: Vec<Cluster>,
    pub unreachable: Vec<String>,
}

pub struct Form {
    account: String,
    project: String,
    pub page: Option<Page>,
    pub failed: bool,
    pub selected: Option<usize>,
    location: String,
    cluster: String,
    endpoint: Endpoint,
}

impl Form {
    pub fn new(account: &str) -> Self {
        Self {
            account: account.into(),
            project: String::new(),
            page: None,
            failed: false,
            selected: None,
            location: String::new(),
            cluster: String::new(),
            endpoint: Endpoint::Dns,
        }
    }

    pub fn project_changed(&mut self, value: &str) -> bool {
        if self.project == value {
            return false;
        }
        self.project = value.into();
        self.reset();
        true
    }

    fn reset(&mut self) {
        self.failed = false;
        self.page = None;
        self.selected = None;
        self.location.clear();
        self.cluster.clear();
        self.endpoint = Endpoint::Dns;
    }

    pub fn find(&mut self) -> Option<Value> {
        if self.project.trim().is_empty() {
            return None;
        }
        self.reset();
        Some(json!({"type":"clusters","account":self.account,"project":self.project.trim()}))
    }

    pub fn finish(&mut self, request: &Value, mut reply: Value) {
        if request["account"] != self.account || request["project"] != self.project.trim() {
            return;
        }
        self.page = (reply["type"] == "clusters")
            .then(|| serde_json::from_value::<Page>(reply["page"].take()).ok())
            .flatten()
            .filter(|page| {
                page.clusters
                    .iter()
                    .all(|c| c.project == self.project.trim())
            });
        self.failed = self.page.is_none();
    }

    pub fn select(&mut self, index: usize) {
        let Some(row) = self.page.as_ref().and_then(|p| p.clusters.get(index)) else {
            return;
        };
        self.selected = Some(index);
        self.location.clone_from(&row.location);
        self.cluster.clone_from(&row.name);
        self.endpoint = if row.endpoints.contains(&Endpoint::Dns) {
            Endpoint::Dns
        } else {
            Endpoint::Ip
        };
    }

    pub fn details(&self) -> (&str, &str) {
        (&self.location, &self.cluster)
    }

    pub fn details_changed(&mut self, location: &str, cluster: &str) {
        if self.details() != (location, cluster) {
            self.selected = None;
            self.location = location.into();
            self.cluster = cluster.into();
        }
    }

    pub fn endpoints(&self) -> &[Endpoint] {
        self.selected
            .and_then(|index| self.page.as_ref()?.clusters.get(index))
            .map_or(&[Endpoint::Dns, Endpoint::Ip], |c| c.endpoints.as_slice())
    }

    pub fn set_endpoint(&mut self, endpoint: Endpoint) {
        if self.endpoints().contains(&endpoint) {
            self.endpoint = endpoint;
        }
    }

    pub fn endpoint(&self) -> Endpoint {
        self.endpoint
    }

    pub fn ready(&self) -> bool {
        !self.project.trim().is_empty()
            && !self.cluster.trim().is_empty()
            && !self.location.trim().is_empty()
            && self.endpoints().contains(&self.endpoint)
    }

    pub fn connect(&self) -> Option<Choice> {
        self.ready().then(|| Choice {
            label: self.cluster.trim().into(),
            command: json!({"type":"connect","selection":{
                "type":"google","account":self.account,"project":self.project.trim(),
                "location":self.location.trim(),"cluster":self.cluster.trim(),"endpoint":self.endpoint
            }}),
        })
    }
}

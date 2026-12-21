//! Connected inspector state. Only the current selection owns an object and its YAML.
use crate::{inventory::Inventory, live_protocol::subscription, resources::Kind};
use serde_json::{Value, json};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Read {
    Details,
    Events,
}

pub struct ResultState<T> {
    pub value: Option<T>,
    pub failed: bool,
}
impl<T> ResultState<T> {
    fn new() -> Self {
        Self {
            value: None,
            failed: false,
        }
    }
    fn finish(&mut self, next: Option<T>) {
        self.failed = next.is_none();
        if next.is_some() {
            self.value = next
        }
    }
}
pub struct Inspection {
    target: Value,
    kind: Kind,
    scope: Vec<String>,
    pub details: ResultState<Snapshot>,
    pub events: ResultState<Vec<Event>>,
}
impl Inspection {
    pub fn selected(inv: &Inventory, connection: &str, generation: u64) -> Option<Self> {
        let slot = inv.selected()?;
        Self::visible(inv, slot, &inv.entry(slot).row.uid, connection, generation)
    }
    /// A table action can refer to a different workload from the open inspector.
    pub fn visible(
        inv: &Inventory,
        slot: usize,
        uid: &str,
        connection: &str,
        generation: u64,
    ) -> Option<Self> {
        if !inv.visible_uid(slot, uid) {
            return None;
        }
        let kind = inv.kind.as_ref()?;
        if kind.group.is_empty() && (kind.kind == "Secret" || kind.plural == "secrets") {
            return None;
        }
        let row = &inv.entry(slot).row;
        let mut request = subscription(connection, kind, inv.scope(), generation);
        let target = json!({"view":request["view"].take(),"uid":row.uid,"name":row.name,"namespace":row.namespace});
        Some(Self {
            target,
            kind: kind.clone(),
            scope: inv.scope().to_vec(),
            details: ResultState::new(),
            events: ResultState::new(),
        })
    }
    pub fn matches(&self, inv: &Inventory, connection: &str, generation: u64) -> bool {
        inv.selected()
            .is_some_and(|slot| self.matches_row(inv, slot, connection, generation))
    }
    pub fn matches_row(
        &self,
        inv: &Inventory,
        slot: usize,
        connection: &str,
        generation: u64,
    ) -> bool {
        if !self.target["uid"]
            .as_str()
            .is_some_and(|uid| inv.visible_uid(slot, uid))
        {
            return false;
        }
        let row = &inv.entry(slot).row;
        let view = &self.target["view"];
        view["connection"] == connection
            && view["generation"] == generation
            && self.scope == inv.scope()
            && inv.kind.as_ref().is_some_and(|k| k.id == self.kind.id)
            && self.target["name"] == row.name
            && self.target["namespace"].as_str() == row.namespace.as_deref()
    }
    // Only a retry of the same view can carry a snapshot into a new generation.
    pub fn rebind(&mut self, inv: &Inventory, connection: &str, generation: u64) -> bool {
        let Some(old) = self.target["view"]["generation"].as_u64() else {
            return false;
        };
        if generation <= old || !self.matches(inv, connection, old) {
            return false;
        }
        self.target["view"]["generation"] = generation.into();
        true
    }
    pub fn containers(&self) -> impl Iterator<Item = &str> {
        self.details
            .value
            .iter()
            .filter(|_| self.kind.pods())
            .filter_map(|s| s.entry.row.pod.as_ref())
            .flat_map(|pod| pod.containers.iter().map(|c| c.name.as_str()))
    }
    pub fn history(&self) -> Option<Value> {
        self.kind
            .pods()
            .then(|| json!({"type":"podHistory","object":self.target}))
    }
    pub fn metrics(&self) -> Option<Value> {
        self.kind
            .pods()
            .then(|| json!({"type":"podMetrics","object":self.target}))
    }
    pub fn logs(&self, container: &str, follow: bool, previous: bool) -> Option<Value> {
        if follow && previous || !self.containers().any(|name| name == container) {
            return None;
        }
        Some(
            json!({"type":"podLogs","object":self.target,"container":container,"follow":follow,"previous":previous}),
        )
    }
    pub fn command(&self, read: Read) -> Value {
        let operation = match read {
            Read::Details => "details",
            Read::Events => "events",
        };
        json!({"type":operation,"object":self.target})
    }
    pub fn finish(&mut self, read: Read, result: Option<Value>) {
        match read {
            Read::Details => {
                let next = result.and_then(|mut data| {
                    if data["type"] != "details" {
                        return None;
                    }
                    let object = data["object"].take();
                    let meta = &object["metadata"];
                    if !self.kind.accepts(&object, &[])
                        || ["uid", "name", "namespace"]
                            .iter()
                            .any(|&k| meta[k] != self.target[k])
                    {
                        return None;
                    }
                    let Value::String(yaml) = data["yaml"].take() else {
                        return None;
                    };
                    Some(Snapshot::new(object, yaml))
                });
                self.details.finish(next);
            }
            Read::Events => {
                let next = result.and_then(|mut data| {
                    if data["type"] != "events" {
                        return None;
                    }
                    let mut events: Vec<_> = data["events"]
                        .as_array_mut()?
                        .drain(..)
                        .filter(|e| {
                            let reference = if e["involvedObject"].is_null() {
                                &e["regarding"]
                            } else {
                                &e["involvedObject"]
                            };
                            reference["uid"] == self.target["uid"]
                        })
                        .map(Event::from)
                        .collect();
                    // React keeps the API order outside the Pod inspector.
                    if self.kind.pods() {
                        events.sort_by_key(|e| std::cmp::Reverse(e.time_ms.unwrap_or_default()));
                    }
                    Some(events)
                });
                self.events.finish(next);
            }
        }
    }
}

pub struct Event {
    pub reason: String,
    pub message: String,
    pub time_ms: Option<i64>,
    pub count: u64,
    pub category: String,
    pub source: String,
}
impl From<Value> for Event {
    fn from(mut e: Value) -> Self {
        let series = &e["series"];
        let time_ms = [
            &series["lastObservedTime"],
            &e["lastTimestamp"],
            &e["deprecatedLastTimestamp"],
            &e["eventTime"],
            &e["firstTimestamp"],
            &e["metadata"]["creationTimestamp"],
        ]
        .iter()
        .find_map(|v| {
            chrono::DateTime::parse_from_rfc3339(v.as_str()?)
                .ok()
                .map(|t| t.timestamp_millis())
        });
        let count = [&series["count"], &e["count"], &e["deprecatedCount"]]
            .iter()
            .find_map(|v| v.as_u64())
            .unwrap_or(1);
        let source = e["reportingController"]
            .as_str()
            .filter(|name| !name.is_empty())
            .or_else(|| {
                let key = if e["source"].is_null() {
                    "deprecatedSource"
                } else {
                    "source"
                };
                e[key]["component"].as_str()
            })
            .unwrap_or_default();
        Self {
            time_ms,
            count,
            source: source.into(),
            category: e["type"].as_str().unwrap_or_default().into(),
            reason: e["reason"].as_str().unwrap_or_default().into(),
            // Move potentially long messages out of the response as it drains.
            message: match e.get_mut(if e["message"].is_null() {
                "note"
            } else {
                "message"
            }) {
                Some(Value::String(text)) => std::mem::take(text),
                _ => String::new(),
            },
        }
    }
}

mod syntax;
pub use syntax::{Syntax, Token};
mod yaml;
pub use yaml::{Snapshot, YamlStyle, paint_yaml};

pub mod metadata;
pub mod pod;

/// Local source names disambiguate contexts. GKE names also need their project and location.
pub fn write_cluster(local: &str, google: Option<(&str, &str)>) -> String {
    match google {
        Some((name, scope)) => format!("{name} · {scope}"),
        None => local.to_owned(),
    }
}

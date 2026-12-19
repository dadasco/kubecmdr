//! A connection-local Flux tree. Summary and branch data are consumed as
//! complete snapshots. A path through stale data cannot trigger a new read.
use super::{Entry, Inventory, Kind};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
pub mod graph;
mod projection;
use projection::Projection;

pub const STATES: [&str; 5] = ["Ready", "Failed", "Suspended", "Unknown", "Reconciling"];

#[derive(Deserialize)]
pub struct Snapshot {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub issues: Vec<Issue>,
}
#[derive(Deserialize)]
pub struct Node {
    pub resource: String,
    pub row: kubecmdr_model::Row,
    pub revision: Option<String>,
    pub reason: Option<String>,
    pub expandable: bool,
}
#[derive(Deserialize)]
pub struct Edge {
    pub from: String,
    pub to: String,
}
#[derive(Deserialize)]
pub struct Issue {
    pub parent: Option<String>,
    pub label: String,
    pub reason: String,
}

#[cfg(all(feature = "live", not(target_family = "wasm")))]
impl From<kubecmdr_core::FluxNode> for Node {
    fn from(n: kubecmdr_core::FluxNode) -> Self {
        Self {
            resource: n.resource.to_string(),
            row: n.row,
            revision: n.revision,
            reason: n.reason,
            expandable: n.expandable,
        }
    }
}
#[cfg(all(feature = "live", not(target_family = "wasm")))]
impl From<kubecmdr_core::FluxIssue> for Issue {
    fn from(i: kubecmdr_core::FluxIssue) -> Self {
        Self {
            parent: i.parent,
            label: i.label,
            reason: i.reason,
        }
    }
}
#[cfg(all(feature = "live", not(target_family = "wasm")))]
impl From<kubecmdr_core::FluxSnapshot> for Snapshot {
    fn from(snapshot: kubecmdr_core::FluxSnapshot) -> Self {
        Self {
            nodes: snapshot.nodes.into_iter().map(Into::into).collect(),
            edges: snapshot
                .edges
                .into_iter()
                .map(|e| Edge {
                    from: e.from,
                    to: e.to,
                })
                .collect(),
            issues: snapshot.issues.into_iter().map(Into::into).collect(),
        }
    }
}
impl Node {
    pub fn resource<'a>(&self, kinds: &'a [Kind]) -> Option<&'a Kind> {
        let k = kinds.iter().find(|k| k.id == self.resource)?;
        self.valid_for(k).then_some(k)
    }
    fn valid_for(&self, k: &Kind) -> bool {
        let row = &self.row;
        if k.group.is_empty() && (k.kind == "Secret" || k.plural == "secrets")
            || row.uid.is_empty()
            || row.uid.contains('/')
            || row.name.is_empty()
            || row.name.contains('/')
        {
            return false;
        }
        match row.namespace.as_deref() {
            Some(ns) if k.namespaced && crate::namespaces::valid(ns) => true,
            None if !k.namespaced => true,
            _ => false,
        }
    }
    pub fn inspector(&self, generation: u64, kinds: &[Kind]) -> Option<Inventory> {
        let kind = self.resource(kinds)?;
        let scope = self.row.namespace.clone().into_iter().collect();
        let mut inv = Inventory::connected(generation, kind.clone(), scope);
        inv.slots.push(Some(Box::new(Entry::from_row(
            self.row.clone(),
            None,
            true,
        ))));
        inv.select(0);
        Some(inv)
    }
    pub fn object(&self, connection: &str, generation: u64) -> Value {
        let r = &self.row;
        json!({"view":{"connection":connection,"generation":generation,"resource":self.resource,"namespace":r.namespace},
            "namespace":r.namespace,"uid":r.uid,"name":r.name})
    }
}
impl Issue {
    pub fn text(&self) -> String {
        let reason = if self.reason == "remote" {
            "Remote cluster unsupported"
        } else {
            &self.reason
        };
        format!("{} · {reason}", self.label)
    }
}

#[derive(Default)]
struct Feed {
    generation: u64,
    failed: bool,
    nodes: Vec<Rc<Node>>,
    edges: Vec<Edge>,
    issues: Vec<Issue>,
}
impl Feed {
    fn complete(&mut self, epoch: u64, result: Option<Snapshot>) {
        if let Some(s) = result {
            self.generation = epoch;
            self.failed = false;
            self.nodes = s
                .nodes
                .into_iter()
                .filter(|n| !n.row.uid.is_empty() && !n.row.uid.contains('/'))
                .map(Rc::new)
                .collect();
            self.edges = s.edges;
            self.issues = s.issues;
        } else {
            self.failed = true;
        }
    }
}

pub struct Object {
    pub node: Rc<Node>,
    pub depth: usize,
    pub path: String,
    pub cycle: bool,
    pub toggle: bool,
    pub open: bool,
}
pub enum Line {
    Object(Object),
    Warning(String),
    Note(String),
    Unlinked,
}
#[derive(Default)]
pub struct Tree {
    pub generation: u64,
    pub lines: Vec<Line>,
    pub counts: [usize; 5],
    pub wanted: Vec<String>,
    summary: Feed,
    branches: HashMap<String, Feed>,
    expanded: HashSet<String>,
    roots: HashSet<String>,
    visible: HashMap<String, Rc<Node>>,
}
impl Tree {
    pub fn refresh(&mut self) {
        self.generation += 1;
        self.summary.failed = false;
        for branch in self.branches.values_mut() {
            branch.failed = false;
        }
        self.rebuild(false);
    }
    pub fn stale(&self) -> bool {
        self.summary.generation > 0 && self.summary.generation != self.generation
    }
    pub fn loading(&self) -> bool {
        !self.summary.failed && self.summary.generation != self.generation
    }
    pub fn failed(&self) -> bool {
        self.summary.failed
    }
    pub fn node(&self, uid: &str) -> Option<&Node> {
        self.visible.get(uid).map(Rc::as_ref)
    }
    pub fn request(&self, connection: &str, parent: Option<&str>, kinds: &[Kind]) -> Option<Value> {
        let generation = self.generation;
        let object = match parent {
            Some(uid) => {
                let node = self.node(uid)?;
                if !node.expandable || !self.wanted.iter().any(|id| id == uid) {
                    return None;
                }
                node.resource(kinds)?;
                node.object(connection, generation)
            }
            None if self.loading() => Value::Null,
            None => return None,
        };
        Some(
            json!({"type":"flux","view":{"connection":connection,"generation":generation},"parent":object}),
        )
    }
    pub fn finish(
        &mut self,
        generation: u64,
        parent: Option<&str>,
        snapshot: Option<Snapshot>,
    ) -> bool {
        if self.generation != generation {
            return false;
        }
        let new_summary = parent.is_none() && snapshot.is_some();
        if let Some(uid) = parent {
            if !self.wanted.iter().any(|item| item == uid) {
                return false;
            }
            self.branches
                .entry(uid.into())
                .or_default()
                .complete(generation, snapshot);
        } else if self.loading() {
            if let Some(data) = &snapshot
                && !self.branches.is_empty()
            {
                // An older branch can still refer to a removed source.
                // Discard its inventory even if another path still reaches it.
                let current: HashSet<_> = data.nodes.iter().map(|n| n.row.uid.as_str()).collect();
                let removed: HashSet<_> = self
                    .summary
                    .nodes
                    .iter()
                    .map(|n| n.row.uid.as_str())
                    .filter(|id| !current.contains(id))
                    .collect();
                self.branches.retain(|id, _| !removed.contains(id.as_str()));
                for feed in self.branches.values_mut() {
                    feed.nodes.retain(|n| !removed.contains(n.row.uid.as_str()));
                    feed.edges.retain(|e| !removed.contains(e.to.as_str()));
                }
            }
            self.summary.complete(generation, snapshot);
        } else {
            return false;
        }
        self.rebuild(new_summary);
        true
    }
    pub fn toggle(&mut self, path: &str) -> bool {
        if !self
            .lines
            .iter()
            .any(|row| matches!(row,Line::Object(e) if e.path==path&&e.toggle))
        {
            return false;
        }
        if !self.expanded.remove(path) {
            self.expanded.insert(path.into());
        }
        self.rebuild(false);
        true
    }
    fn rebuild(&mut self, new_summary: bool) {
        loop {
            let data = Projection::new(&self.summary, &self.branches, self.generation);
            if new_summary {
                let roots: HashSet<_> = data.roots.iter().map(|&uid| uid.to_owned()).collect();
                self.expanded.extend(roots.difference(&self.roots).cloned());
                self.roots = roots;
            }
            self.expanded.retain(|p| data.connected(p));
            let result = data.rows(&self.expanded);
            let counts = data.counts;
            let before = self.branches.len();
            self.branches.retain(|uid, _| result.active.contains(uid));
            // A removed branch may have contributed the first occurrence of a
            // shared child. Resolve that child's status from surviving feeds.
            if self.branches.len() != before {
                continue;
            }
            self.lines = result.lines;
            self.wanted = result.wanted;
            self.visible = result.visible;
            self.counts = counts;
            break;
        }
    }
}

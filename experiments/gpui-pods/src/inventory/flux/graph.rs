//! A dependency graph shares its projected nodes with the last accepted
//! snapshots. Layout and filter changes never clone a Kubernetes row.
use super::{Issue, Kind, Node};
use crate::status::{Status, Tone};
use serde::Deserialize;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;
mod camera;
mod diagram;
mod groups;
pub use camera::*;
pub use diagram::*;
pub use groups::Group;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Scope {
    Applied,
    Descendant,
    External,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Relation {
    Owner,
    RoutesTo,
    Selects,
    Reads,
}
impl Relation {
    pub fn label(self) -> &'static str {
        match self {
            Self::Owner => "owns",
            Self::RoutesTo => "routes to",
            Self::Selects => "selects",
            Self::Reads => "reads",
        }
    }
}
#[derive(Deserialize)]
struct Member {
    node: Arc<Node>,
    scope: Scope,
    #[serde(rename = "scaledDown", default)]
    scaled_down: bool,
}
#[derive(Deserialize)]
struct Edge {
    from: String,
    to: String,
    relation: Relation,
}
#[derive(Deserialize)]
pub struct Snapshot {
    pub root: Arc<Node>,
    nodes: Vec<Member>,
    edges: Vec<Edge>,
    pub issues: Vec<Issue>,
    pub truncated: bool,
}

#[cfg(all(feature = "live", not(target_family = "wasm")))]
impl From<kubecmdr_core::FluxGraphSnapshot> for Snapshot {
    fn from(s: kubecmdr_core::FluxGraphSnapshot) -> Self {
        use kubecmdr_core::{GraphRelation as R, GraphScope as S};
        Self {
            root: Arc::new(s.root.into()),
            truncated: s.truncated,
            issues: s.issues.into_iter().map(Into::into).collect(),
            nodes: s
                .nodes
                .into_iter()
                .map(|m| Member {
                    node: Arc::new(m.node.into()),
                    scaled_down: m.scaled_down,
                    scope: match m.scope {
                        S::Applied => Scope::Applied,
                        S::Descendant => Scope::Descendant,
                        S::External => Scope::External,
                    },
                })
                .collect(),
            edges: s
                .edges
                .into_iter()
                .map(|e| Edge {
                    from: e.from,
                    to: e.to,
                    relation: match e.relation {
                        R::Owner => Relation::Owner,
                        R::Reads => Relation::Reads,
                        R::RoutesTo => Relation::RoutesTo,
                        R::Selects => Relation::Selects,
                    },
                })
                .collect(),
        }
    }
}
const NODE_LIMIT: usize = 64_000;
const EDGE_LIMIT: usize = 128_000;
const ISSUE_LIMIT: usize = 64_000;
impl Snapshot {
    pub fn bound(&mut self) {
        fn cap<T>(values: &mut Vec<T>, limit: usize) -> bool {
            if values.len() <= limit {
                return false;
            }
            values.truncate(limit);
            values.shrink_to_fit();
            true
        }
        self.truncated |= cap(&mut self.nodes, NODE_LIMIT);
        self.truncated |= cap(&mut self.edges, EDGE_LIMIT);
        self.truncated |= cap(&mut self.issues, ISSUE_LIMIT);
    }
    pub fn matches(&self, n: &Node) -> bool {
        let r = &self.root;
        r.resource == n.resource
            && r.row.name == n.row.name
            && r.row.namespace == n.row.namespace
            && r.row.uid == n.row.uid
    }
    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }
    pub fn len(&self) -> usize {
        self.nodes.len()
    }
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
    pub fn releases(&self, kinds: &[Kind]) -> HashMap<String, Arc<Node>> {
        let by_id: HashMap<_, _> = kinds
            .iter()
            .filter(|k| k.flux() && k.kind == "HelmRelease")
            .map(|k| (k.id.as_str(), k))
            .collect();
        self.nodes
            .iter()
            .filter_map(|m| {
                let k = by_id.get(m.node.resource.as_str())?;
                m.node
                    .valid_for(k)
                    .then(|| (m.node.row.uid.clone(), m.node.clone()))
            })
            .collect()
    }
}
/// Apply the same combined limits when retaining older release snapshots
/// and when accepting their replacements.
#[derive(Default)]
pub struct Budget {
    nodes: usize,
    edges: usize,
    issues: usize,
}
impl Budget {
    pub fn reserve(&mut self, nodes: usize, edges: usize, issues: usize) -> bool {
        if nodes > NODE_LIMIT - self.nodes
            || edges > EDGE_LIMIT - self.edges
            || issues > ISSUE_LIMIT - self.issues
        {
            return false;
        }
        self.nodes += nodes;
        self.edges += edges;
        self.issues += issues;
        true
    }
    pub fn include(&mut self, data: &Snapshot) -> bool {
        self.reserve(data.len(), data.edge_count(), data.issues.len())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    Present,
    Gone,
    Uncertain,
}
impl Node {
    pub fn graph_root(&self, kinds: &[Kind]) -> bool {
        self.resource(kinds)
            .is_some_and(|k| k.flux() && matches!(k.kind.as_str(), "Kustomization" | "HelmRelease"))
    }
}
pub struct Item {
    pub node: Arc<Node>,
    pub scope: Scope,
    pub kind: String,
    pub inspectable: bool,
    pub expandable: bool,
    pub group: Option<usize>,
    pub release: Option<Arc<str>>,
    scaled_down: bool,
}
impl Item {
    pub fn status(&self) -> &str {
        let s = &self.node.row.status;
        if s.is_empty() { "Unknown" } else { s }
    }
}
#[derive(Default)]
pub struct Filter {
    pub query: String,
    pub kind: String,
    pub status: String,
}
impl Filter {
    pub fn active(&self) -> bool {
        !self.query.trim().is_empty() || !self.kind.is_empty() || !self.status.is_empty()
    }
}
#[derive(Default)]
pub struct Graph {
    pub items: Vec<Item>,
    pub groups: Vec<Group>,
    pub warnings: Vec<String>,
    pub kinds: BTreeSet<String>,
    pub statuses: BTreeSet<String>,
    pub truncated: bool,
    ids: HashMap<String, usize>,
    edges: Vec<(usize, usize, Relation)>,
}
impl Graph {
    pub fn selection(&self, previous: &Node) -> Selection {
        let same_identity = |item: &Item| {
            item.node.resource == previous.resource
                && item.node.row.namespace == previous.row.namespace
                && item.node.row.name == previous.row.name
        };
        if let Some(item) = self.get(&previous.row.uid) {
            return if item.inspectable && same_identity(item) {
                Selection::Present
            } else {
                Selection::Gone
            };
        }
        if (!self.truncated && self.warnings.is_empty()) || self.items.iter().any(same_identity) {
            Selection::Gone
        } else {
            Selection::Uncertain
        }
    }
    pub fn get(&self, uid: &str) -> Option<&Item> {
        self.index(uid).map(|i| &self.items[i])
    }
    pub fn index(&self, uid: &str) -> Option<usize> {
        self.ids.get(uid).copied()
    }
    pub fn find(&self, filter: &Filter) -> Vec<usize> {
        let q = filter.query.trim().to_ascii_lowercase();
        self.items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                let row = &item.node.row;
                (filter.kind.is_empty() || filter.kind == item.kind)
                    && (filter.status.is_empty() || filter.status == item.status())
                    && (q.is_empty()
                        || row.name.to_ascii_lowercase().contains(&q)
                        || row
                            .namespace
                            .as_deref()
                            .is_some_and(|s| s.to_ascii_lowercase().contains(&q)))
            })
            .map(|(i, _)| i)
            .collect()
    }
    pub fn new(source: &Snapshot, releases: &HashMap<String, Snapshot>, kinds: &[Kind]) -> Self {
        let mut graph = Self::default();
        let labels: HashMap<_, _> = kinds.iter().map(|k| (k.id.as_str(), k)).collect();
        let mut data = vec![source];
        if !releases.is_empty() {
            for m in &source.nodes {
                if let Some(sub) = releases.get(&m.node.row.uid)
                    && sub.matches(&m.node)
                    && labels
                        .get(m.node.resource.as_str())
                        .is_some_and(|k| m.node.valid_for(k) && k.flux() && k.kind == "HelmRelease")
                {
                    data.push(sub);
                }
            }
        }
        for (i, s) in data.iter().enumerate() {
            let release = (i > 0).then(|| Arc::<str>::from(s.root.row.uid.as_str()));
            graph.truncated |= s.truncated;
            for m in &s.nodes {
                let uid = &m.node.row.uid;
                if uid.is_empty() || uid.contains('/') || *uid == source.root.row.uid {
                    continue;
                }
                let kind = labels.get(m.node.resource.as_str()).copied();
                let inspectable = kind.is_some_and(|k| m.node.valid_for(k));
                let expandable = i == 0
                    && inspectable
                    && kind.is_some_and(|k| k.flux() && k.kind == "HelmRelease");
                let item = Item {
                    inspectable,
                    expandable,
                    node: m.node.clone(),
                    scope: m.scope,
                    kind: kind.map_or(&m.node.resource, |k| &k.kind).clone(),
                    group: None,
                    release: release.clone().filter(|_| m.scope != Scope::External),
                    scaled_down: m.scaled_down,
                };
                if let Some(index) = graph.index(uid) {
                    // A release can upgrade an external reference to an
                    // applied object but cannot replace another owner's row.
                    let old = &graph.items[index];
                    if old.scope == Scope::External
                        && item.scope != Scope::External
                        && old.node.resource == item.node.resource
                        && old.node.row.name == item.node.row.name
                        && old.node.row.namespace == item.node.row.namespace
                    {
                        graph.items[index] = item;
                    }
                } else {
                    graph.ids.insert(uid.clone(), graph.items.len());
                    graph.items.push(item);
                }
            }
        }
        for s in data {
            for edge in &s.edges {
                if let (Some(a), Some(b)) = (graph.index(&edge.from), graph.index(&edge.to))
                    && a != b
                {
                    graph.edges.push((a, b, edge.relation));
                }
            }
            for issue in &s.issues {
                let n = issue
                    .parent
                    .as_deref()
                    .and_then(|id| graph.get(id))
                    .map(|item| item.node.as_ref())
                    .unwrap_or(&s.root);
                let kind = labels
                    .get(n.resource.as_str())
                    .map_or(n.resource.as_str(), |k| k.kind.as_str());
                let warning = if kind == "HelmRelease"
                    && issue.label == "Inventory"
                    && issue.reason == "unavailable"
                {
                    "This HelmRelease has no reported inventory.".into()
                } else {
                    issue.text()
                };
                graph.warnings.push(format!(
                    "{} {}/{} · {}",
                    kind,
                    n.row.namespace.as_deref().unwrap_or("Cluster"),
                    n.row.name,
                    warning
                ));
            }
        }
        for item in &graph.items {
            if !graph.kinds.contains(&item.kind) {
                graph.kinds.insert(item.kind.clone());
            }
            if !graph.statuses.contains(item.status()) {
                graph.statuses.insert(item.status().into());
            }
        }
        graph.group();
        graph
    }
}

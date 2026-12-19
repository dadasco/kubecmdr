//! Compact secondary watches. Keep only the identity, running containers
//! and membership needed by the active view. Never retain entire Pod specs.
mod autoscaling;
pub mod dependencies;
mod parents;
pub use autoscaling::Workload;
mod references;
pub mod route_table;
mod routes;
pub use routes::Route;
mod selectors;
use super::{
    Column, Entry, HashMap, Inventory, Kind, Value,
    nodes::Cell,
    usage::{self, Batch, amount},
};
use kubecmdr_model::{allocation::pod_allocation, running_container_names};
pub use references::Reference;
pub use selectors::Selection;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Namespace,
    Select(Selection),
    Reference(Reference),
    Route(Route),
    Scale(&'static str),
    Controller(&'static str),
}
impl Target {
    fn intermediate(self) -> Option<&'static str> {
        match self {
            Self::Controller("Deployment") => Some("ReplicaSet"),
            Self::Controller("CronJob") => Some("Job"),
            _ => None,
        }
    }
}

fn group(name: &str) -> &'static str {
    if matches!(name, "Job" | "CronJob") {
        "batch"
    } else {
        "apps"
    }
}

pub fn target(k: &Kind) -> Option<Target> {
    if let Some(route) = parents::parent_kind(k) {
        return Some(Target::Route(route));
    }
    if let Some(field) = autoscaling::field(k) {
        return Some(Target::Scale(field));
    }
    if k.namespaces() {
        return Some(Target::Namespace);
    }
    if !k.namespaced {
        return None;
    }
    if (k.core("ResourceQuota") && k.plural == "resourcequotas")
        || (k.core("LimitRange") && k.plural == "limitranges")
    {
        return Some(Target::Namespace);
    }
    if k.version == "v1" {
        match (k.group.as_str(), k.kind.as_str(), k.plural.as_str()) {
            ("", "Service", "services") => return Some(Target::Select(Selection::Service)),
            ("", "Secret", "secrets") => return Some(Target::Reference(Reference::Secret)),
            ("", "ConfigMap", "configmaps") => {
                return Some(Target::Reference(Reference::ConfigMap));
            }
            ("networking.k8s.io", "NetworkPolicy", "networkpolicies") => {
                return Some(Target::Select(Selection::NetworkPolicy));
            }
            ("policy", "PodDisruptionBudget", "poddisruptionbudgets") => {
                return Some(Target::Select(Selection::Budget));
            }
            _ => {}
        }
    }
    match (k.group.as_str(), k.kind.as_str(), k.plural.as_str()) {
        ("networking.k8s.io" | "extensions", "Ingress", "ingresses") => {
            return Some(Target::Route(Route::Ingress));
        }
        ("gateway.networking.k8s.io", "HTTPRoute", "httproutes") => {
            return Some(Target::Route(Route::Http));
        }
        ("gateway.networking.k8s.io", "GRPCRoute", "grpcroutes") => {
            return Some(Target::Route(Route::Grpc));
        }
        _ => {}
    }
    let kind = match (k.kind.as_str(), k.plural.as_str()) {
        ("Deployment", "deployments") => "Deployment",
        ("DaemonSet", "daemonsets") => "DaemonSet",
        ("StatefulSet", "statefulsets") => "StatefulSet",
        ("ReplicaSet", "replicasets") => "ReplicaSet",
        ("Job", "jobs") => "Job",
        ("CronJob", "cronjobs") => "CronJob",
        _ => return None,
    };
    (k.group == group(kind)).then_some(Target::Controller(kind))
}

pub struct Plan {
    pub pods: Kind,
    pub parent: Option<Kind>,
    target: Target,
}
impl Plan {
    pub fn new(kind: &Kind, kinds: &[Kind]) -> Option<Self> {
        Self::for_target(target(kind)?, kinds)
    }
    pub fn routes(kinds: &[Kind]) -> Option<Self> {
        Self::for_target(Target::Route(Route::Summary), kinds)
    }
    fn for_target(t: Target, kinds: &[Kind]) -> Option<Self> {
        let pods = kinds.iter().find(|k| k.pods())?.clone();
        let parent = match t.intermediate() {
            _ if matches!(t, Target::Route(_)) => Some(
                kinds
                    .iter()
                    .find(|k| target(k) == Some(Target::Select(Selection::Service)))?
                    .clone(),
            ),
            Some(owner) => Some(
                kinds
                    .iter()
                    .find(|k| target(k) == Some(Target::Controller(owner)))?
                    .clone(),
            ),
            None => None,
        };
        Some(Self {
            pods,
            parent,
            target: t,
        })
    }
    pub fn members(&self) -> Projection {
        Projection::Members(self.target)
    }
    pub fn owners(&self) -> Projection {
        Projection::Owners(self.target)
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Projection {
    #[default]
    Table,
    Members(Target),
    Owners(Target),
    Links(Route),
    Workload(Workload),
}

fn controller(object: &Value, expected: &str) -> Option<Box<str>> {
    let owner = object["metadata"]["ownerReferences"]
        .as_array()?
        .iter()
        .find(|r| r["controller"] == true)?;
    let (api, version) = owner["apiVersion"].as_str()?.split_once('/')?;
    if owner["kind"] != expected || api != group(expected) || version.is_empty() {
        return None;
    }
    owner["uid"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(Into::into)
}

#[derive(PartialEq)]
struct Pod {
    created: Option<i64>,
    names: Box<[Box<str>]>,
    requests: [Option<f64>; 2],
    limits: [Option<f64>; 2],
    sample: Option<(i64, Option<f64>, Option<f64>)>,
}
#[derive(PartialEq)]
enum Membership {
    Owner(Box<str>),
    Namespace,
    Labels(selectors::Labels),
    Service(selectors::Selector),
    Link(Box<parents::Link>),
    Scale(Box<autoscaling::Member>),
    Workload(Box<autoscaling::Descriptor>),
    References(Box<[Box<str>]>),
}
#[derive(PartialEq)]
struct Record {
    uid: Box<str>,
    membership: Membership,
    pod: Option<Box<Pod>>,
}
impl Record {
    fn project(mode: Projection, o: &Value) -> Option<Self> {
        let uid = o["metadata"]["uid"].as_str()?.into();
        let t = match mode {
            Projection::Workload(k) => {
                return Some(Self {
                    uid,
                    membership: Membership::Workload(Box::new(autoscaling::Descriptor::project(
                        k, o,
                    ))),
                    pod: None,
                });
            }
            Projection::Links(route) => {
                return Some(Self {
                    uid,
                    membership: Membership::Link(Box::new(parents::Link::project(route, o)?)),
                    pod: None,
                });
            }
            Projection::Owners(Target::Route(_)) => {
                return Some(Self {
                    uid,
                    membership: Membership::Service(Selection::Service.compile(&o["spec"])?),
                    pod: None,
                });
            }
            Projection::Owners(Target::Controller(parent)) => {
                return Some(Self {
                    uid,
                    membership: Membership::Owner(controller(o, parent)?),
                    pod: None,
                });
            }
            Projection::Members(t) => t,
            _ => return None,
        };
        let phase = o["status"]["phase"].as_str();
        if matches!(phase, Some("Succeeded" | "Failed")) {
            return None;
        }
        let membership = match t {
            Target::Controller(kind) => {
                Membership::Owner(controller(o, t.intermediate().unwrap_or(kind))?)
            }
            _ if phase != Some("Running") => return None,
            Target::Namespace => Membership::Namespace,
            Target::Scale(_) => Membership::Scale(Box::new(autoscaling::Member::project(o))),
            Target::Select(_) | Target::Route(_) => {
                Membership::Labels(selectors::Labels::project(o))
            }
            Target::Reference(kind) => Membership::References(kind.names(&o["spec"])?),
        };
        let names = running_container_names(o);
        if names.is_empty() {
            return None;
        }
        let a = pod_allocation(&o["spec"]);
        let cpu = |v: Option<f64>| v.map(|n| n * 1000.);
        let mem = |v: Option<f64>| v.map(|n| n / 1048576.);
        Some(Self {
            uid,
            membership,
            pod: Some(Box::new(Pod {
                created: o["metadata"]["creationTimestamp"]
                    .as_str()
                    .and_then(usage::time),
                names,
                requests: [cpu(a.cpu.requested), mem(a.memory.requested)],
                limits: [cpu(a.cpu.complete_limit()), mem(a.memory.complete_limit())],
                sample: None,
            })),
        })
    }
}

// Keep selectors outside table rows so the large Pod table pays no cost.
#[derive(Default)]
pub(super) struct Bindings {
    selectors: HashMap<String, selectors::Selector>,
    routes: HashMap<String, routes::Backends>,
    scalers: HashMap<String, autoscaling::Reference>,
    resolved: HashMap<String, std::sync::Arc<autoscaling::Rule>>,
    revision: u64,
}

pub(super) struct Related {
    mode: Projection,
    revision: u64,
    rows: HashMap<Box<str>, Record>,
}

impl Related {
    pub(super) fn clear(&mut self) {
        self.revision += 1;
        self.rows = HashMap::new();
    }
    pub(super) fn put(&mut self, o: Value) {
        let meta = &o["metadata"];
        let (Some(ns), Some(name)) = (meta["namespace"].as_str(), meta["name"].as_str()) else {
            return;
        };
        let key = format!("{ns}/{name}").into_boxed_str();
        let Some(mut next) = Record::project(self.mode, &o) else {
            if self.rows.remove(&key).is_some() {
                self.revision += 1;
            }
            return;
        };
        if let Some(old) = self.rows.get(&key)
            && old.uid == next.uid
            && let (Some(a), Some(b)) = (&old.pod, &mut next.pod)
            && a.created == b.created
            && a.names == b.names
        {
            b.sample = a.sample;
        }
        if self.rows.get(&key) == Some(&next) {
            return;
        }
        self.revision += 1;
        self.rows.insert(key, next);
    }
    pub(super) fn remove(&mut self, key: &str, uid: &str) {
        if self
            .rows
            .get(key)
            .is_some_and(|row| row.uid.as_ref() == uid)
        {
            self.revision += 1;
            self.rows.remove(key);
        }
    }
    pub(super) fn update(&mut self, batches: &[Batch], scopes: &HashSet<&str>, now: i64) {
        for (key, row) in &mut self.rows {
            if (scopes.is_empty()
                || key
                    .split_once('/')
                    .is_some_and(|(ns, _)| scopes.contains(ns)))
                && let Some(pod) = &mut row.pod
            {
                pod.sample = None;
            }
        }
        let mut key = String::new();
        for batch in batches {
            for sample in &batch.samples {
                if batch
                    .namespace
                    .as_ref()
                    .is_some_and(|ns| ns != &sample.namespace)
                {
                    continue;
                }
                key.clear();
                key.push_str(&sample.namespace);
                key.push('/');
                key.push_str(&sample.name);
                let Some(row) = self.rows.get_mut(key.as_str()) else {
                    continue;
                };
                if let Some(pod) = &mut row.pod {
                    pod.sample = usage::project(
                        (&sample.namespace, &sample.name, &row.uid),
                        pod.names.iter().map(AsRef::as_ref),
                        pod.created,
                        sample,
                        now,
                    );
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Reading {
    used: Option<f64>,
    requested: Option<f64>,
    limit: Option<f64>,
}
impl Default for Reading {
    fn default() -> Self {
        Self {
            used: Some(0.),
            requested: Some(0.),
            limit: Some(0.),
        }
    }
}
impl Reading {
    fn cell(self, index: usize, peak: f64) -> Option<Cell> {
        let used = self.used?;
        let limit = self.limit.filter(|n| *n > 0.);
        let scale = limit.unwrap_or_else(|| peak.max(self.requested.unwrap_or_default()));
        let format = |n: Option<f64>| {
            n.map(|v| format!("{}{}", amount(v), if index == 0 { "m" } else { " Mi" }))
                .unwrap_or_else(|| "—".into())
        };
        let label = format(Some(used));
        let description = format!(
            "Usage {label}, requests {}, limits {}. Full bar = {} ({})",
            format(self.requested),
            format(self.limit),
            format(Some(scale)),
            if limit.is_some() {
                "combined limit"
            } else {
                "higher of requests and peak visible usage"
            }
        );
        let track = (scale > 0.).then(|| {
            [self.used, self.requested, self.limit]
                .map(|n| n.map(|v| (v / scale).clamp(0., 1.) as f32))
        });
        Some(Cell {
            label,
            description,
            track,
        })
    }
}

type Groups = HashMap<String, HashMap<String, [Reading; 2]>>;
#[derive(Default)]
pub(super) struct Totals {
    groups: Groups,
    expires: Option<i64>,
}
impl Totals {
    fn for_entry(&self, e: &Entry) -> Option<&[Reading; 2]> {
        let ns = e.row.namespace.as_deref().unwrap_or(&e.row.name);
        let group = self.groups.get(ns)?;
        group.get(&e.row.uid).or_else(|| group.get(""))
    }
    pub(super) fn fill(&self, e: &mut Entry) {
        if let Some([cpu, memory]) = self.for_entry(e) {
            e.cpu = cpu.used;
            e.memory = memory.used;
        }
    }
    fn add(&mut self, ns: &str, id: &str, pod: &Pod, now: i64) {
        if !self.groups.contains_key(ns) {
            self.groups.insert(ns.into(), HashMap::new());
        }
        let groups = self.groups.get_mut(ns).unwrap();
        if !groups.contains_key(id) {
            groups.insert(id.into(), Default::default());
        }
        Self::accumulate(groups.get_mut(id).unwrap(), pod, now, &mut self.expires);
    }
    fn accumulate(readings: &mut [Reading; 2], pod: &Pod, now: i64, expires: &mut Option<i64>) {
        let values =
            if let Some((at, cpu, mem)) = pod.sample.filter(|(at, _, _)| usage::fresh(*at, now)) {
                let expiry = at.saturating_add(120000);
                *expires = Some(expires.map_or(expiry, |t| t.min(expiry)));
                [cpu, mem]
            } else {
                [None; 2]
            };
        for (i, total) in readings.iter_mut().enumerate() {
            total.used = usage::add(total.used, values[i]);
            total.requested = usage::add(total.requested, pod.requests[i]);
            total.limit = usage::add(total.limit, pod.limits[i]);
        }
    }
}

fn replace<T: PartialEq>(map: &mut HashMap<String, T>, key: &str, next: Option<T>) -> bool {
    if map.get(key) == next.as_ref() {
        return false;
    }
    if let Some(value) = next {
        map.insert(key.into(), value);
    } else {
        map.remove(key);
    }
    true
}

impl Inventory {
    pub fn binding_revision(&self) -> u64 {
        self.bindings.revision
    }

    pub(super) fn bind(&mut self, key: &str, e: &Entry, object: &Value) {
        let Some(
            t @ (Target::Select(_) | Target::Reference(_) | Target::Route(_) | Target::Scale(_)),
        ) = self.kind.as_ref().and_then(target)
        else {
            return;
        };
        let same = self
            .keys
            .get(key)
            .is_some_and(|&id| self.entry(id).row.uid == e.row.uid);
        let changed = match t {
            Target::Select(s) => replace(
                &mut self.bindings.selectors,
                key,
                s.compile(&object["spec"]),
            ),
            Target::Route(Route::IngressClass | Route::GatewayClass | Route::Gateway) => false,
            Target::Scale(field) => replace(
                &mut self.bindings.scalers,
                key,
                autoscaling::Reference::read(&object["spec"][field]),
            ),
            Target::Route(r) => replace(&mut self.bindings.routes, key, r.backends(object)),
            _ => false,
        };
        if !changed && same {
            return;
        }
        self.bindings.resolved.remove(key);
        // A primary watch update can change the matches without changing
        // the UID. Clear that row before the next batched recalculation.
        if let Some(ns) = e.row.namespace.as_deref()
            && let Some(group) = self.sums.groups.get_mut(ns)
        {
            group.remove(&e.row.uid);
        }
        self.bindings.revision += 1;
    }
    pub(super) fn unbind(&mut self, key: &str) {
        self.bindings.selectors.remove(key);
        self.bindings.scalers.remove(key);
        self.bindings.resolved.remove(key);
        if self.bindings.routes.remove(key).is_some() || self.needs_dependencies() {
            self.bindings.revision += 1;
        }
    }

    pub fn projected(generation: u64, kind: Kind, scope: Vec<String>, mode: Projection) -> Self {
        let mut inv = Self::connected(generation, kind, scope);
        if mode != Projection::Table {
            inv.related = Some(Box::new(Related {
                mode,
                revision: 0,
                rows: HashMap::new(),
            }));
        }
        inv
    }
    pub fn related_revision(&self) -> u64 {
        self.related.as_ref().map_or(0, |r| r.revision)
    }
    pub fn related_count(&self) -> usize {
        self.related.as_ref().map_or(0, |r| r.rows.len())
    }
    pub(super) fn projection(&self) -> Projection {
        self.related.as_ref().map_or(Projection::Table, |r| r.mode)
    }
    pub fn workload_cell(&self, e: &Entry, column: Column) -> Option<Cell> {
        let i = match column {
            Column::Cpu => 0,
            Column::Memory => 1,
            _ => return None,
        };
        self.sums.for_entry(e)?[i].cell(i, self.maxima[i])
    }
    pub fn clear_totals(&mut self) {
        if !self.sums.groups.is_empty() {
            self.set_totals(Default::default());
        }
    }
    fn set_totals(&mut self, next: Totals) {
        self.sums = next;
        let mut changed = false;
        for e in self.slots.iter_mut().flatten() {
            let old = (e.cpu, e.memory);
            (e.cpu, e.memory) = (None, None);
            self.sums.fill(e);
            changed |= old != (e.cpu, e.memory);
        }
        if changed {
            self.rescale_usage();
        }
    }
    pub fn totals_expired(&self, now: i64) -> bool {
        self.sums.expires.is_some_and(|at| now > at)
    }
    pub fn aggregate(&mut self, pods: &Self, parents: Option<&Self>, now: i64) -> bool {
        let Some(t) = self.kind.as_ref().and_then(target) else {
            return false;
        };
        let Some(scope) = self.support_scope() else {
            return false;
        };
        let accepts =
            |v: &Inventory| v.loaded && v.generation == self.generation && v.scope == scope;
        if !self.loaded
            || !accepts(pods)
            || !pods.kind.as_ref().is_some_and(Kind::pods)
            || pods.projection() != Projection::Members(t)
        {
            return false;
        }
        if matches!(t, Target::Scale(_)) {
            let totals = self.scale_totals(pods.related.as_ref().unwrap(), now);
            self.set_totals(totals);
            return true;
        }
        if matches!(t, Target::Route(_)) {
            let Some(services) = parents.filter(|v| {
                accepts(v)
                    && v.projection() == Projection::Owners(t)
                    && v.kind.as_ref().and_then(target) == Some(Target::Select(Selection::Service))
            }) else {
                return false;
            };
            let totals = routes::route_totals(
                self.active_routes(),
                pods.related.as_ref().unwrap(),
                services.related.as_ref().unwrap(),
                now,
            );
            self.set_totals(totals);
            return true;
        }
        let mut owners = HashMap::new();
        if let Some(child) = t.intermediate() {
            let Some(v) = parents.filter(|v| {
                accepts(v)
                    && v.projection() == Projection::Owners(t)
                    && v.kind.as_ref().and_then(target) == Some(Target::Controller(child))
            }) else {
                return false;
            };
            for (key, row) in &v.related.as_ref().unwrap().rows {
                if let Some((ns, _)) = key.split_once('/')
                    && let Membership::Owner(owner) = &row.membership
                {
                    owners.insert((ns, row.uid.as_ref()), owner.as_ref());
                }
            }
        }
        let selectors = selectors::Index::build(self.bindings.selectors.iter().filter_map(
            |(key, selector)| {
                let row = &self.entry(*self.keys.get(key)?).row;
                Some((row.namespace.as_deref()?, row.uid.as_str(), selector))
            },
        ));
        let mut references = HashMap::new();
        if matches!(t, Target::Reference(_)) {
            for e in self.slots.iter().flatten() {
                let row = &e.row;
                if let Some(ns) = row.namespace.as_deref() {
                    references.insert((ns, row.name.as_str()), row.uid.as_str());
                }
            }
        }
        let mut next = Totals::default();
        for (key, row) in &pods.related.as_ref().unwrap().rows {
            let Some(pod) = &row.pod else { continue };
            let Some((ns, _)) = key.split_once('/') else {
                continue;
            };
            let mut add = |id: &str| next.add(ns, id, pod, now);
            match &row.membership {
                Membership::Owner(owner) if t.intermediate().is_some() => {
                    if let Some(id) = owners.get(&(ns, owner.as_ref())) {
                        add(id);
                    }
                }
                Membership::Owner(owner) => add(owner),
                Membership::Service(_)
                | Membership::Link(_)
                | Membership::Scale(_)
                | Membership::Workload(_) => continue,
                Membership::Namespace => add(""),
                Membership::Labels(labels) => selectors.visit(ns, labels, add),
                Membership::References(names) => {
                    for name in names {
                        if let Some(id) = references.get(&(ns, name.as_ref())) {
                            add(id);
                        }
                    }
                }
            }
        }
        self.set_totals(next);
        true
    }
}

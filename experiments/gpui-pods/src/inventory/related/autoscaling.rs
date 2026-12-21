//! An autoscaler names a target in its own namespace. Only the fixed set
//! of known workloads can open watches. Other kinds match direct Pod owners.
use super::{
    HashMap, Inventory, Kind, Membership, Projection, Related, Totals, Value,
    selectors::{Index, Labels, Selection, Selector},
};
use std::{collections::BTreeSet, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Workload(&'static str);
impl Workload {
    fn known(name: &str) -> Option<Self> {
        [
            "Deployment",
            "ReplicaSet",
            "StatefulSet",
            "DaemonSet",
            "Job",
            "CronJob",
            "ReplicationController",
        ]
        .into_iter()
        .find(|k| *k == name)
        .map(Self)
    }
    fn group(self) -> &'static str {
        match self.0 {
            "ReplicationController" => "",
            "Job" | "CronJob" => "batch",
            _ => "apps",
        }
    }
    pub(super) fn discover(self, kinds: &[Kind]) -> Option<Kind> {
        let plural = self.0.to_ascii_lowercase() + "s";
        kinds
            .iter()
            .find(|k| {
                k.namespaced && k.group == self.group() && k.kind == self.0 && k.plural == plural
            })
            .cloned()
    }
    fn child(self) -> Option<Self> {
        match self.0 {
            "Deployment" => Some(Self("ReplicaSet")),
            "CronJob" => Some(Self("Job")),
            _ => None,
        }
    }
}

pub(super) fn field(k: &Kind) -> Option<&'static str> {
    if !k.namespaced {
        return None;
    }
    match (k.group.as_str(), k.kind.as_str(), k.plural.as_str()) {
        ("autoscaling", "HorizontalPodAutoscaler", "horizontalpodautoscalers") => {
            Some("scaleTargetRef")
        }
        ("autoscaling.k8s.io", "VerticalPodAutoscaler", "verticalpodautoscalers") => {
            Some("targetRef")
        }
        _ => None,
    }
}

fn text(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| !s.is_empty())
}
fn identity(v: &Value) -> Option<(&str, &str)> {
    let kind = text(&v["kind"])?;
    let group = match text(&v["apiVersion"]) {
        Some(api) => api.split_once('/').map_or("", |(g, _)| g),
        None => Workload::known(kind)?.group(),
    };
    Some((group, kind))
}
fn owner(o: &Value) -> Option<&Value> {
    o["metadata"]["ownerReferences"]
        .as_array()?
        .iter()
        .find(|r| r["controller"] == true)
}
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct Reference {
    group: Box<str>,
    kind: Box<str>,
    name: Box<str>,
}
impl Reference {
    pub(super) fn read(v: &Value) -> Option<Self> {
        let (group, kind) = identity(v)?;
        Some(Self {
            group: group.into(),
            kind: kind.into(),
            name: text(&v["name"])?.into(),
        })
    }
    fn known(&self) -> Option<Workload> {
        Workload::known(&self.kind).filter(|k| k.group() == self.group.as_ref())
    }
}
#[derive(PartialEq)]
enum Owner {
    Known(Box<str>),
    Custom(Reference),
}
impl Owner {
    fn read(o: &Value) -> Option<Self> {
        let v = owner(o)?;
        let (group, kind) = identity(v)?;
        if Workload::known(kind).is_some_and(|k| k.group() == group) {
            Some(Self::Known(text(&v["uid"])?.into()))
        } else {
            Reference::read(v).map(Self::Custom)
        }
    }
}
#[derive(PartialEq)]
pub(super) struct Member {
    owner: Option<Owner>,
    labels: Labels,
}
impl Member {
    pub(super) fn project(o: &Value) -> Self {
        Self {
            owner: Owner::read(o),
            labels: Labels::project(o),
        }
    }
}
#[derive(PartialEq)]
enum Match {
    Absent,
    Invalid,
    Selector(Arc<Selector>),
}
#[derive(PartialEq)]
pub(super) struct Descriptor {
    parent: Option<Box<str>>,
    matcher: Match,
}
impl Descriptor {
    pub(super) fn project(k: Workload, o: &Value) -> Self {
        let parent = owner(o).and_then(|v| {
            let (group, name) = identity(v)?;
            let p = Workload::known(name)?;
            if p.child() != Some(k) || p.group() != group {
                return None;
            }
            text(&v["uid"]).map(Into::into)
        });
        let spec = &o["spec"];
        let matcher = if spec["selector"].is_null() {
            Match::Absent
        } else {
            let selector = if k.0 == "ReplicationController" {
                Selection::ReplicationController.compile(spec)
            } else {
                Selection::Budget.compile(spec)
            };
            selector
                .map(|s| Match::Selector(Arc::new(s)))
                .unwrap_or(Match::Invalid)
        };
        Self { parent, matcher }
    }
}
#[derive(PartialEq)]
pub(super) enum Rule {
    Selector(Arc<Selector>),
    Uids(Box<[Box<str>]>),
    Custom(Reference),
}

impl Inventory {
    pub fn scale_kinds(&self) -> Vec<Workload> {
        let mut result = BTreeSet::new();
        for (key, reference) in &self.bindings.scalers {
            if let Some(k) = reference.known()
                && self
                    .keys
                    .get(key)
                    .is_some_and(|&id| self.matches(self.entry(id)))
            {
                result.insert(k);
                result.extend(k.child());
            }
        }
        result.into_iter().collect()
    }
    pub(super) fn resolve_scalers(&mut self, sources: &[Inventory]) -> bool {
        let mut workloads = HashMap::new();
        let mut children: HashMap<(&str, &str), Vec<&str>> = HashMap::new();
        for source in sources.iter().filter(|v| v.loaded) {
            let Projection::Workload(k) = source.projection() else {
                continue;
            };
            let rows = &source.related.as_ref().unwrap().rows;
            for (key, record) in rows {
                if let Membership::Workload(d) = &record.membership
                    && let Some(parent) = &d.parent
                    && let Some((ns, _)) = key.split_once('/')
                {
                    children
                        .entry((ns, parent.as_ref()))
                        .or_default()
                        .push(record.uid.as_ref());
                }
            }
            workloads.insert(k, rows);
        }
        let resolve = |ns: &str, reference: &Reference| -> Option<Rule> {
            let Some(k) = reference.known() else {
                return Some(Rule::Custom(reference.clone()));
            };
            let name = format!("{ns}/{}", reference.name);
            let record = workloads.get(&k)?.get(name.as_str())?;
            let Membership::Workload(d) = &record.membership else {
                return None;
            };
            let rule = match &d.matcher {
                Match::Invalid => return None,
                Match::Selector(s) => Rule::Selector(s.clone()),
                Match::Absent => {
                    // Without selectors a missing child source would give
                    // a misleading partial count of rollout revisions.
                    if k.child().is_some_and(|c| !workloads.contains_key(&c)) {
                        return None;
                    }
                    let mut uids = vec![record.uid.clone()];
                    if let Some(related) = children.get(&(ns, record.uid.as_ref())) {
                        uids.extend(related.iter().copied().map(Box::from));
                        uids.sort_unstable();
                        uids.dedup();
                    }
                    Rule::Uids(uids.into_boxed_slice())
                }
            };
            Some(rule)
        };
        // Build and compare even very large child UID lists once per target.
        let mut cache = HashMap::new();
        let mut rules = HashMap::new();
        for (key, reference) in &self.bindings.scalers {
            let Some(&slot) = self.keys.get(key) else {
                continue;
            };
            let entry = self.entry(slot);
            if !self.matches(entry) {
                continue;
            }
            let Some(ns) = entry.row.namespace.as_deref() else {
                continue;
            };
            let rule = cache.entry((ns, reference)).or_insert_with(|| {
                let next = resolve(ns, reference)?;
                if let Some(old) = self.bindings.resolved.get(key)
                    && old.as_ref() == &next
                {
                    return Some(old.clone());
                }
                Some(Arc::new(next))
            });
            if let Some(rule) = rule {
                rules.insert(key.clone(), rule.clone());
            }
        }
        drop(cache);
        if rules == self.bindings.resolved {
            return false;
        }
        self.clear_totals();
        self.bindings.resolved = rules;
        true
    }

    pub(super) fn scale_totals(&self, pods: &Related, now: i64) -> Totals {
        let mut first = HashMap::new();
        let mut aliases = vec![];
        let mut labels = vec![];
        let mut owners: HashMap<(&str, &str), Vec<&str>> = HashMap::new();
        let mut custom: HashMap<(&str, &Reference), Vec<&str>> = HashMap::new();
        for (key, rule) in &self.bindings.resolved {
            let Some(&slot) = self.keys.get(key) else {
                continue;
            };
            let row = &self.entry(slot).row;
            let Some(ns) = row.namespace.as_deref() else {
                continue;
            };
            let uid = row.uid.as_str();
            let target = (ns, &self.bindings.scalers[key]);
            if let Some(&representative) = first.get(&target) {
                aliases.push((ns, uid, representative));
                continue;
            }
            first.insert(target, uid);
            match rule.as_ref() {
                Rule::Selector(s) => labels.push((ns, uid, s.as_ref())),
                Rule::Custom(r) => custom.entry((ns, r)).or_default().push(uid),
                Rule::Uids(ids) => {
                    for id in ids {
                        owners.entry((ns, id.as_ref())).or_default().push(uid);
                    }
                }
            }
        }
        let selectors = Index::build(labels.into_iter());
        let mut totals = Totals::default();
        for (key, record) in &pods.rows {
            let (Some((ns, _)), Some(pod), Membership::Scale(member)) =
                (key.split_once('/'), &record.pod, &record.membership)
            else {
                continue;
            };
            let mut add = |id: &str| totals.add(ns, id, pod, now);
            selectors.visit(ns, &member.labels, &mut add);
            let ids = match &member.owner {
                Some(Owner::Known(uid)) => owners.get(&(ns, uid.as_ref())),
                Some(Owner::Custom(r)) => custom.get(&(ns, r)),
                None => None,
            };
            for &id in ids.into_iter().flatten() {
                add(id);
            }
        }
        for (ns, uid, representative) in aliases {
            if let Some(group) = totals.groups.get_mut(ns)
                && let Some(&values) = group.get(representative)
            {
                group.insert(uid.into(), values);
            }
        }
        totals
    }
}

//! The combined Routes view uses the host's redacted projection. Keep one
//! snapshot and small indices for each match, even for many hosts per rule.
use super::{
    Cell, Column, Entry, Inventory, Kind, Projection, Route, Selection, Target, Totals, routes,
    target,
};
use kubecmdr_model::routes::{RouteMatch, RouteParent, RouteSource, Rule};
use std::collections::{BTreeSet, HashMap};

#[cfg(all(feature = "live", not(target_family = "wasm")))]
pub use kubecmdr_core::RouteSnapshot as Snapshot;
#[cfg(not(all(feature = "live", not(target_family = "wasm"))))]
pub use wire::Snapshot;
#[cfg(not(all(feature = "live", not(target_family = "wasm"))))]
mod wire {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Snapshot {
        pub sources: Vec<super::RouteSource>,
        pub issues: Vec<Issue>,
        pub truncated: bool,
        pub match_limit: usize,
    }
    #[derive(serde::Deserialize)]
    pub struct Issue {
        pub kind: String,
        pub namespace: Option<String>,
        pub reason: String,
    }
}
pub fn supported(k: &Kind) -> bool {
    k.group != "extensions"
        && matches!(
            target(k),
            Some(Target::Route(Route::Http | Route::Grpc | Route::Ingress))
        )
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Id {
    source: u32,
    rule: u32,
    matcher: u32,
    host: u32,
}

impl Id {
    fn row(self, snapshot: &Snapshot) -> Row<'_> {
        let source = &snapshot.sources[self.source as usize];
        let rule = &source.rules[self.rule as usize];
        Row {
            id: self,
            source,
            rule,
            host: &rule.hosts[self.host as usize],
            matcher: &rule.matches[self.matcher as usize],
        }
    }
}

pub struct Row<'a> {
    pub id: Id,
    pub source: &'a RouteSource,
    pub rule: &'a Rule,
    pub matcher: &'a RouteMatch,
    pub host: &'a str,
}
fn parent_label(p: &RouteParent) -> String {
    let mut name = if p.namespace.is_empty() {
        p.name.clone()
    } else {
        format!("{}/{}", p.namespace, p.name)
    };
    if p.kind != "Gateway" {
        name = if name.is_empty() {
            p.kind.clone()
        } else {
            format!("{} · {name}", p.kind)
        };
    }
    name
}
fn redirect(rule: &Rule) -> Option<&str> {
    rule.filters
        .iter()
        .find(|f| f.starts_with("RequestRedirect"))
        .map(String::as_str)
}
impl<'a> Row<'a> {
    fn key(&self) -> (&'a str, &'a str, &'a str, &'a str, &'a str) {
        (
            self.host,
            &self.matcher.path,
            self.source.row.namespace.as_deref().unwrap_or_default(),
            &self.source.kind,
            &self.source.row.name,
        )
    }
    fn matches(
        &self,
        q: &str,
        sources: &mut HashMap<u32, bool>,
        rules: &mut HashMap<(u32, u32), bool>,
    ) -> bool {
        if q.is_empty() {
            return true;
        }
        let includes = |s: &str| s.to_lowercase().contains(q);
        let (host, path, ns, kind, name) = self.key();
        includes(host)
            || includes(path)
            || includes(&self.matcher.method)
            || *sources.entry(self.id.source).or_insert_with(|| {
                [ns, kind, name].into_iter().any(includes)
                    || self
                        .source
                        .parents
                        .iter()
                        .any(|p| includes(&parent_label(p)))
            })
            || *rules
                .entry((self.id.source, self.id.rule))
                .or_insert_with(|| {
                    self.rule
                        .backends
                        .iter()
                        .any(|b| includes(&format!("{}/{}", b.namespace, b.label)))
                        || self.rule.filters.iter().any(|f| includes(f))
                })
    }
    pub fn action(&self) -> String {
        if let Some(r) = redirect(self.rule) {
            return r.replacen("RequestRedirect", "Redirect", 1);
        }
        match self.rule.backends.split_first() {
            Some((b, [])) => b.label.clone(),
            Some((b, extra)) => format!("{} + {}", b.label, extra.len()),
            None if self.rule.filters.is_empty() => "Missing destination".into(),
            None => "Filters only".into(),
        }
    }
    pub fn summary(&self) -> String {
        let mut s = self.matcher.mode.clone();
        let n = self.matcher.conditions.len();
        if n > 0 {
            if !s.is_empty() {
                s.push_str(" · ");
            }
            s.push_str(&format!("+{n} condition{}", if n > 1 { "s" } else { "" }));
        }
        s
    }
    pub fn facts(&self) -> Vec<String> {
        let s = self.source;
        let mut lines = vec![format!(
            "{} · {}/{}",
            s.kind,
            s.row.namespace.as_deref().unwrap_or_default(),
            s.row.name
        )];
        if !s.addresses.is_empty() {
            lines.push(format!("Published addresses · {}", s.addresses.join(", ")));
        }
        for p in &s.parents {
            let mut line = parent_label(p);
            if !p.section.is_empty() {
                line.push_str(&format!(" · {}", p.section));
            }
            if let Some(port) = p.port {
                line.push_str(&format!(" · {port}"));
            }
            let label = if p.kind == "IngressClass" {
                "Acceptance"
            } else {
                "Parent status"
            };
            lines.push(format!("{line} · {label} · {}", p.status));
            let mut listeners = p
                .listeners
                .iter()
                .filter(|l| l.host == self.host)
                .peekable();
            if p.listeners_partial {
                lines.push("Listener information incomplete".into());
            } else if p.kind == "Gateway" && listeners.peek().is_none() {
                lines.push(
                    if p.gateway_known {
                        "No matching HTTP listeners"
                    } else {
                        "Listener information unavailable"
                    }
                    .into(),
                );
            }
            lines.extend(listeners.map(|l| l.description.clone()));
            lines.extend(p.evidence.iter().cloned());
        }
        lines.extend(
            self.matcher
                .conditions
                .iter()
                .chain(&self.rule.filters)
                .cloned(),
        );
        for b in &self.rule.backends {
            let mut line = format!("{}/{}", b.namespace, b.label);
            if s.kind != "Ingress" {
                line.push_str(&format!(
                    " · Weight {}",
                    b.weight.map_or_else(|| "default".into(), |w| w.to_string())
                ));
            }
            for filter in &b.filters {
                line.push_str(&format!(" · {filter}"));
            }
            lines.push(line);
        }
        lines
    }
}

const LIMIT: usize = 64000;
struct Group {
    range: std::ops::Range<usize>,
    target: usize,
}
struct TargetSet {
    first: Id,
    backends: routes::Backends,
}
pub struct Table {
    snapshot: Snapshot,
    generation: u64,
    scope: Vec<String>,
    all: Vec<Id>,
    filtered: Vec<Id>,
    groups: Vec<Group>,
    sets: Vec<TargetSet>,
    order: Vec<usize>,
    visible: Vec<Id>,
    pub notices: Vec<String>,
    totals: Totals,
    peaks: [f64; 2],
    pub sort: Option<(Column, bool)>,
}
impl Table {
    pub fn new(generation: u64, scope: Vec<String>, mut snapshot: Snapshot) -> Self {
        let mut all = vec![];
        let limit = snapshot.match_limit.min(LIMIT);
        'outer: for (si, s) in snapshot.sources.iter().enumerate() {
            if !scope.is_empty() && !s.row.namespace.as_ref().is_some_and(|n| scope.contains(n)) {
                continue;
            }
            for (ri, rule) in s.rules.iter().enumerate() {
                for mi in 0..rule.matches.len() {
                    for hi in 0..rule.hosts.len() {
                        if all.len() >= limit {
                            snapshot.truncated = true;
                            break 'outer;
                        }
                        all.push(Id {
                            source: si as u32,
                            rule: ri as u32,
                            matcher: mi as u32,
                            host: hi as u32,
                        });
                    }
                }
            }
        }
        all.sort_by(|a, b| a.row(&snapshot).key().cmp(&b.row(&snapshot).key()));
        let mut notices = vec![];
        if snapshot.truncated {
            notices
                .push("Partial inventory. Limit reached. Narrow the namespace selection.".into());
        }
        for issue in &snapshot.issues {
            notices.push(format!(
                "Partial inventory · {} {} · {}",
                issue.kind,
                issue.namespace.as_deref().unwrap_or_default(),
                issue.reason
            ));
        }
        let mut t = Self {
            snapshot,
            generation,
            scope,
            all,
            filtered: vec![],
            groups: vec![],
            sets: vec![],
            order: vec![],
            visible: vec![],
            notices,
            totals: Totals::default(),
            peaks: [0.; 2],
            sort: None,
        };
        t.filter("");
        t
    }
    pub fn truncated(&self) -> bool {
        self.snapshot.truncated
    }
    pub fn group_count(&self) -> usize {
        self.groups.len()
    }
    pub fn len(&self) -> usize {
        self.visible.len()
    }
    pub fn is_empty(&self) -> bool {
        self.visible.is_empty()
    }
    pub fn has_matches(&self) -> bool {
        !self.all.is_empty()
    }
    pub fn row(&self, i: usize) -> Row<'_> {
        self.visible[i].row(&self.snapshot)
    }
    pub fn position(&self, id: Id) -> Option<usize> {
        self.visible.iter().position(|v| *v == id)
    }
    pub fn filter(&mut self, query: &str) {
        let q = query.trim().to_lowercase();
        let mut sources = HashMap::new();
        let mut rules = HashMap::new();
        self.filtered.clear();
        self.filtered.extend(
            self.all
                .iter()
                .copied()
                .filter(|id| id.row(&self.snapshot).matches(&q, &mut sources, &mut rules)),
        );
        // Each hostname with the same matching rules shares both the
        // backend set and the resulting usage. No per-host Service copies.
        self.groups.clear();
        self.sets.clear();
        let mut targets = HashMap::new();
        let mut keys = Vec::new();
        let mut start = 0;
        for group in self
            .filtered
            .chunk_by(|a, b| a.row(&self.snapshot).host == b.row(&self.snapshot).host)
        {
            keys.clear();
            keys.extend(group.iter().map(|id| (id.source, id.rule)));
            keys.sort_unstable();
            keys.dedup();
            let target = if let Some(&known) = targets.get(&keys) {
                known
            } else {
                let mut services = BTreeSet::new();
                for &(si, ri) in &keys {
                    let rule = &self.snapshot.sources[si as usize].rules[ri as usize];
                    if redirect(rule).is_some() {
                        continue;
                    }
                    for b in &rule.backends {
                        if b.weight != Some(0)
                            && routes::label(&b.namespace)
                            && let Some(name) =
                                b.service_name.as_deref().filter(|n| routes::label(n))
                        {
                            services.insert(format!("{}/{name}", b.namespace).into_boxed_str());
                        }
                    }
                }
                let index = self.sets.len();
                targets.insert(keys.clone(), index);
                self.sets.push(TargetSet {
                    first: group[0],
                    backends: services.into_iter().collect(),
                });
                index
            };
            let end = start + group.len();
            self.groups.push(Group {
                range: start..end,
                target,
            });
            start = end;
        }
        self.clear_totals();
    }
    pub fn support_scope(&self) -> Option<Vec<String>> {
        let mut keys = self.sets.iter().flat_map(|g| g.backends.iter()).peekable();
        keys.peek()?;
        if self.scope.is_empty() {
            return Some(vec![]);
        }
        let names: BTreeSet<_> = keys
            .filter_map(|k| k.split_once('/').map(|v| v.0))
            .collect();
        Some(names.into_iter().map(str::to_string).collect())
    }

    pub fn inspector(&self, id: Id, kinds: &[Kind]) -> Option<Inventory> {
        self.position(id)?;
        let source = id.row(&self.snapshot).source;
        let kind = kinds
            .iter()
            .find(|k| supported(k) && k.id == source.resource && k.kind == source.kind)?;
        let row = &source.row;
        let ns = row.namespace.as_ref()?;
        if !routes::label(ns) || row.name.is_empty() || row.uid.is_empty() {
            return None;
        }
        let mut inv = Inventory::connected(self.generation, kind.clone(), vec![ns.clone()]);
        inv.slots
            .push(Some(Box::new(Entry::from_row(row.clone(), None, true))));
        inv.select(0);
        Some(inv)
    }
    pub fn clear_totals(&mut self) {
        self.totals = Totals::default();
        self.peaks = [0.; 2];
        self.reorder();
    }
    pub fn expired(&self, now: i64) -> bool {
        self.totals.expires.is_some_and(|at| now > at)
    }
    pub fn aggregate(&mut self, pods: &Inventory, services: Option<&Inventory>, now: i64) -> bool {
        let Some(scope) = self.support_scope() else {
            return false;
        };
        let t = Target::Route(Route::Summary);
        let ready = |v: &Inventory| v.loaded && v.generation == self.generation && v.scope == scope;
        let Some(services) = services.filter(|v| {
            ready(v)
                && v.kind.as_ref().and_then(target) == Some(Target::Select(Selection::Service))
                && v.projection() == Projection::Owners(t)
        }) else {
            return false;
        };
        if !ready(pods)
            || !pods.kind.as_ref().is_some_and(Kind::pods)
            || pods.projection() != Projection::Members(t)
        {
            return false;
        }
        let active = self
            .sets
            .iter()
            .filter(|t| !t.backends.is_empty())
            .map(|t| ("", t.first.row(&self.snapshot).host, &t.backends));
        self.totals = routes::route_totals(
            active,
            pods.related.as_ref().unwrap(),
            services.related.as_ref().unwrap(),
            now,
        );
        self.peaks = [0.; 2];
        for pair in self
            .totals
            .groups
            .get("")
            .into_iter()
            .flat_map(|g| g.values())
        {
            for (peak, value) in self.peaks.iter_mut().zip(pair) {
                *peak = peak.max(value.used.unwrap_or_default());
            }
        }
        self.reorder();
        true
    }
    fn representative(&self, host: &str) -> Option<&str> {
        let i = self
            .groups
            .binary_search_by(|g| {
                self.filtered[g.range.start]
                    .row(&self.snapshot)
                    .host
                    .cmp(host)
            })
            .ok()?;
        Some(
            self.sets[self.groups[i].target]
                .first
                .row(&self.snapshot)
                .host,
        )
    }
    pub fn usage(&self, host: &str, key: Column) -> Option<f64> {
        self.totals
            .groups
            .get("")?
            .get(self.representative(host)?)?[usize::from(key == Column::Memory)]
        .used
    }
    pub fn cell(&self, host: &str, key: Column) -> Option<Cell> {
        let i = usize::from(key == Column::Memory);
        self.totals
            .groups
            .get("")?
            .get(self.representative(host)?)?[i]
            .cell(i, self.peaks[i])
    }
    pub fn sort(&mut self, key: Column) {
        self.sort = Some((key, self.sort == Some((key, false))));
        self.reorder();
    }
    fn reorder(&mut self) {
        self.order.clear();
        self.order.extend(0..self.groups.len());
        if let Some((key, desc)) = self.sort {
            let values = self.totals.groups.get("");
            let value = |i: usize| {
                let host = self.sets[self.groups[i].target]
                    .first
                    .row(&self.snapshot)
                    .host;
                values?.get(host)?[usize::from(key == Column::Memory)].used
            };
            self.order.sort_by(|&a, &b| match (value(a), value(b)) {
                (Some(x), Some(y)) => {
                    if desc {
                        y.total_cmp(&x)
                    } else {
                        x.total_cmp(&y)
                    }
                }
                (x, y) => x.is_none().cmp(&y.is_none()),
            });
        }
        self.visible.clear();
        for &g in &self.order {
            self.visible
                .extend_from_slice(&self.filtered[self.groups[g].range.clone()]);
        }
    }
}

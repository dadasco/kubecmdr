mod age;
pub mod calendar;
pub mod flux;
pub use age::{AgeClock, age_label};
mod incoming;
pub use incoming::Incoming;
pub mod nodes;
pub mod related;
mod row;
pub mod usage;
mod viewport;
use crate::{fixture::NOW, resources::Kind};
use kubecmdr_model::{Change, WorkloadStatus, resource_row, workload_status};
pub use row::Row;
use serde_json::Value;
use std::{
    cmp::Ordering,
    collections::{BTreeMap, HashMap},
};
pub use viewport::Viewport;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Column {
    Name,
    Namespace,
    Containers,
    Status,
    Restarts,
    Cpu,
    Memory,
    Ports,
    Owner,
    Age,
    ClusterIp,
    ExternalIp,
    Config(usize),
    Address,
    Version,
    Schedule,
    Conditions,
    Claim,
    ClaimNamespace,
    Ready,
}
pub const COLUMNS: [(Column, &str); 10] = [
    (Column::Name, "Name"),
    (Column::Namespace, "Namespace"),
    (Column::Containers, "Containers"),
    (Column::Status, "Status"),
    (Column::Restarts, "Restarts"),
    (Column::Cpu, "CPU"),
    (Column::Memory, "Memory"),
    (Column::Ports, "Ports"),
    (Column::Owner, "Controlled by"),
    (Column::Age, "Age"),
];

pub struct Entry {
    pub raw: Value,
    created: Option<i64>,
    pub row: Row,
    workload: Option<WorkloadStatus>,
    pub cpu: Option<f64>,
    sampled: Option<i64>,
    pub memory: Option<f64>,
    pub ports: String,
    pub owner: String,
    ready: Option<(u32, u32)>,
}
impl Entry {
    pub fn row_label(&self) -> String {
        let mut name = self.row.name.clone();
        if let Some(namespace) = &self.row.namespace {
            name.push_str(", ");
            name.push_str(namespace);
        }
        let status = self.list_status();
        if !status.label.is_empty() {
            name.push_str(", ");
            name.push_str(status.description().as_deref().unwrap_or(status.label));
        }
        name
    }

    pub fn list_status(&self) -> crate::status::Status<'_> {
        use crate::status::Status;
        let r = &self.row;
        if let Some(list) = &r.list_status {
            return Status {
                label: &list.label,
                condition: list.condition.as_deref(),
            };
        }
        Status::phase(&r.status)
    }

    pub(crate) fn project(raw: &Value, live: bool) -> Self {
        let row = resource_row(raw, (!live).then_some(NOW));
        Self::from_row(row, workload_status(raw), live)
    }
    fn from_row(
        mut row: kubecmdr_model::Row,
        workload: Option<WorkloadStatus>,
        live: bool,
    ) -> Self {
        let ports = row
            .pod
            .as_ref()
            .map(|p| p.ports.join(", "))
            .or_else(|| row.service.as_mut().map(|s| std::mem::take(&mut s.ports)))
            .unwrap_or_default();
        let owner = row
            .pod
            .as_mut()
            .and_then(|p| p.controlled_by.take())
            .unwrap_or_default();
        let created = row
            .created_at
            .as_deref()
            .filter(|_| live)
            .and_then(|v| chrono::DateTime::parse_from_rfc3339(v).ok())
            .map(|d| d.timestamp_millis());
        let ready = row
            .ready
            .as_deref()
            .and_then(|s| s.split_once('/'))
            .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)));
        Self {
            raw: Value::Null,
            created,
            row: row.into(),
            workload,
            cpu: None,
            sampled: None,
            memory: None,
            ports,
            owner,
            ready,
        }
    }
    pub fn age_at(&self, now: i64) -> Option<u64> {
        self.created
            .map(|t| now.saturating_sub(t.div_euclid(1000)).max(0) as u64)
    }
    pub fn value(&self, key: Column) -> &str {
        use Column::*;
        let r = &self.row;
        match key {
            Name => &r.name,
            Namespace => r.namespace.as_deref().unwrap_or("—"),
            Status => self.list_status().label,
            Claim => r.claim_name.as_deref().unwrap_or("—"),
            ClaimNamespace => r.claim_namespace.as_deref().unwrap_or("—"),
            Ready | Containers => r.ready.as_deref().unwrap_or("—"),
            Address => r
                .node
                .as_ref()
                .and_then(|n| n.fields.ip_address.as_deref())
                .unwrap_or("—"),
            Version => r
                .node
                .as_ref()
                .and_then(|n| n.fields.kube_version.as_deref())
                .unwrap_or("—"),
            Conditions => r.node.as_ref().map_or("—", |n| n.conditions.as_str()),
            Schedule => match r.node.as_ref() {
                Some(n) if n.fields.schedulable => "Yes",
                Some(_) => "No",
                None => "—",
            },
            ClusterIp => r
                .service
                .as_ref()
                .map(|s| s.cluster_ip.as_str())
                .unwrap_or("—"),
            ExternalIp => r
                .service
                .as_ref()
                .map(|s| s.external_ip.as_str())
                .unwrap_or("—"),
            Config(i) => r
                .configuration
                .as_ref()
                .and_then(|c| c.values.get(i))
                .map(String::as_str)
                .unwrap_or("—"),
            Ports if self.ports.is_empty() => "—",
            Owner if self.owner.is_empty() => "—",
            Ports => &self.ports,
            Owner => &self.owner,
            _ => "—",
        }
    }
    fn sample(&mut self, generation: u64, epoch: u32) {
        (self.cpu, self.memory) = crate::metrics::Sample::fixture(&self.row, generation, epoch)
            .map(|s| s.usage(&self.row, generation, i64::from(epoch) * 15))
            .map(|(cpu, mem)| (cpu.map(f64::from), mem.map(f64::from)))
            .unwrap_or_default()
    }
}
fn compare(a: &Entry, b: &Entry, key: Column, desc: bool) -> Ordering {
    let x = &a.row;
    let y = &b.row;
    let ord = match key {
        Column::Name => x.name.cmp(&y.name),
        Column::Namespace => x.namespace.cmp(&y.namespace),
        Column::Containers | Column::Ready => a.ready.cmp(&b.ready),
        Column::Restarts => x.restarts.cmp(&y.restarts),
        Column::Age => a
            .created
            .map(std::cmp::Reverse)
            .cmp(&b.created.map(std::cmp::Reverse))
            .then_with(|| x.age_seconds.cmp(&y.age_seconds)),

        Column::Address | Column::Version | Column::Conditions => {
            let left = a.value(key);
            let right = b.value(key);
            nodes::natural(
                if left == "—" { "" } else { left },
                if right == "—" { "" } else { right },
            )
        }
        Column::Ports | Column::Owner => {
            let (left, right) = if key == Column::Ports {
                (&a.ports, &b.ports)
            } else {
                (&a.owner, &b.owner)
            };
            if left.is_empty() != right.is_empty() {
                return left.is_empty().cmp(&right.is_empty());
            }
            left.cmp(right)
        }
        Column::Cpu | Column::Memory => {
            let (p, q) = if key == Column::Cpu {
                (a.cpu, b.cpu)
            } else {
                (a.memory, b.memory)
            };
            if p.is_none() != q.is_none() {
                return p.is_none().cmp(&q.is_none());
            }
            p.partial_cmp(&q).unwrap_or(Ordering::Equal)
        }
        _ => a.value(key).cmp(b.value(key)),
    };
    (if desc { ord.reverse() } else { ord })
        .then_with(|| x.name.cmp(&y.name))
        .then_with(|| x.namespace.cmp(&y.namespace))
        .then_with(|| x.uid.cmp(&y.uid))
}

// Slots are ephemeral. A relist can move a row or reuse its name for a new object.
#[derive(Default)]
struct Identity {
    key: String,
    uid: String,
}
impl Identity {
    fn set(&mut self, row: &Row) {
        self.uid.clone_from(&row.uid);
        self.key.clear();
        self.key
            .push_str(row.namespace.as_deref().unwrap_or_default());
        self.key.push('/');
        self.key.push_str(&row.name);
    }
    fn resolve(&self, inv: &Inventory) -> Option<usize> {
        let &slot = inv.keys.get(&self.key)?;
        (inv.entry(slot).row.uid == self.uid).then_some(slot)
    }
}

pub struct Inventory {
    related: Option<Box<related::Related>>,
    sums: related::Totals,
    bindings: related::Bindings,
    schedules: HashMap<String, calendar::Spec>,
    schedule_revision: u64,
    pub kind: Option<Kind>,
    generation: u64,
    last: u64,
    loaded: bool,
    slots: Vec<Option<Box<Entry>>>,
    free: Vec<usize>,
    keys: HashMap<String, usize>,
    selection: Option<Identity>,
    pub visible: Vec<usize>,
    query: String,
    scope: Vec<String>,
    pub status_filter: Option<WorkloadStatus>,
    indexed_status: Option<WorkloadStatus>,
    pub column: Column,
    pub descending: bool,
    pub maxima: [f64; 2],
    // One bucket per distinct visible Pod width, even on large clusters.
    container_counts: BTreeMap<usize, usize>,
    pub max_containers: usize,
    schema: Vec<(Column, String)>,
    visible_statuses: usize,
    next_expiry: i64,
    epoch: u32,
}
impl Inventory {
    pub fn new(generation: u64) -> Self {
        Self::empty(generation, None, vec![])
    }
    pub fn connected(generation: u64, kind: Kind, scope: Vec<String>) -> Self {
        Self::empty(generation, Some(kind), scope)
    }
    // Flux and Routes already have a validated model row. Keep its identity
    // indexed just like a watched object, without creating a table or watch.
    fn inspector(generation: u64, kind: &Kind, row: &kubecmdr_model::Row) -> Self {
        let scope = row.namespace.clone().into_iter().collect();
        let mut inv = Self::connected(generation, kind.clone(), scope);
        let entry = Entry::from_row(row.clone(), None, true);
        inv.keys.insert(entry.row.key(), 0);
        inv.slots.push(Some(Box::new(entry)));
        inv.select(0);
        inv
    }
    fn empty(generation: u64, kind: Option<Kind>, scope: Vec<String>) -> Self {
        let schema = kind.as_ref().map_or_else(
            || {
                COLUMNS
                    .iter()
                    .map(|(key, title)| (*key, title.to_string()))
                    .collect()
            },
            Kind::columns,
        );
        Self {
            schema,
            related: None,
            sums: Default::default(),
            bindings: Default::default(),
            schedules: Default::default(),
            schedule_revision: 0,
            kind,
            generation,
            last: 0,
            loaded: false,
            slots: vec![],
            free: vec![],
            keys: HashMap::new(),
            selection: None,
            visible: vec![],
            query: String::new(),
            scope,
            status_filter: None,
            indexed_status: None,
            column: Column::Name,
            descending: false,
            maxima: [0.; 2],
            max_containers: 0,
            container_counts: BTreeMap::new(),
            visible_statuses: 0,
            next_expiry: i64::MAX,
            epoch: 0,
        }
    }
    /// Release the temporary discovery rows as soon as the picker has its names.
    pub fn into_namespace_names(self) -> Option<Vec<String>> {
        let kind = self.kind.as_ref()?;
        if !self.loaded || !kind.namespaces() {
            return None;
        }
        Some(
            self.slots
                .into_iter()
                .flatten()
                .map(|e| e.row.name)
                .filter(|s| crate::namespaces::valid(s))
                .collect(),
        )
    }
    pub fn secret_summary(&self) -> Option<&kubecmdr_model::SecretSummary> {
        if !self.kind.as_ref()?.secret() {
            return None;
        }
        self.entry(self.selected()?)
            .row
            .configuration
            .as_ref()?
            .secret
            .as_deref()
    }
    /// The inspector renders a fixed snapshot independently of visible list rows.
    pub fn overview_columns(&self) -> &[(Column, String)] {
        &self.schema
    }
    pub fn columns(&self) -> Vec<(Column, String)> {
        let status = self.visible_statuses > 0 || self.kind.as_ref().is_none_or(Kind::pods);
        self.schema
            .iter()
            .filter(|(key, _)| status || *key != Column::Status)
            .cloned()
            .collect()
    }
    pub fn entry(&self, id: usize) -> &Entry {
        self.slots[id].as_ref().unwrap()
    }
    pub fn visible_uid(&self, id: usize, uid: &str) -> bool {
        self.slots
            .get(id)
            .and_then(Option::as_deref)
            .is_some_and(|entry| entry.row.uid == uid && self.matches(entry))
    }
    pub fn select(&mut self, id: usize) {
        let mut identity = self.selection.take().unwrap_or_default();
        identity.set(&self.entry(id).row);
        self.selection = Some(identity);
    }
    pub fn deselect(&mut self) {
        self.selection = None
    }
    pub fn has_selection(&self) -> bool {
        self.selection.is_some()
    }
    pub fn selected(&self) -> Option<usize> {
        let id = self.selection.as_ref()?.resolve(self)?;
        self.matches(self.entry(id)).then_some(id)
    }
    pub fn position(&self, id: usize) -> Option<usize> {
        let entry = self.slots.get(id)?.as_deref()?;
        self.visible
            .binary_search_by(|&other| {
                compare(self.entry(other), entry, self.column, self.descending)
            })
            .ok()
    }
    pub fn has_snapshot(&self) -> bool {
        self.loaded || !self.keys.is_empty()
    }
    pub fn restart(&mut self, generation: u64) {
        self.clear_totals();
        self.generation = generation;
        self.last = 0;
        self.loaded = false;
        if self.kind.as_ref().is_some_and(Kind::nodes) {
            for e in self.slots.iter_mut().flatten() {
                if let Some(node) = e.row.node.as_mut() {
                    node.capacity = None;
                    node.allocation = None;
                }
            }
        }
        if self.next_expiry != i64::MAX {
            self.expire_usage(i64::MAX);
        }
    }
    pub fn relist(&mut self, generation: u64, snapshot: Change) -> bool {
        if generation <= self.generation
            || !matches!(&snapshot, Change::Snapshot{generation:g,..} if *g==generation)
        {
            return false;
        }
        self.generation = generation;
        self.last = 0;
        self.apply(1, snapshot)
    }
    pub fn query(&self) -> &str {
        &self.query
    }
    pub fn scope(&self) -> &[String] {
        &self.scope
    }
    pub fn into_scope(self) -> Vec<String> {
        self.scope
    }
    pub fn filter(&mut self, query: &str) {
        let query = query.trim().to_ascii_lowercase();
        let narrower =
            self.indexed_status == self.status_filter && query.contains(self.query.as_str());
        self.query = query;
        if !narrower {
            return self.rebuild();
        }
        // Every match is already in this sorted index. Scope changes use
        // set_scope, which rebuilds the index before the next keystroke.
        let previous = self.visible.len();
        self.visible.retain(|&id| {
            self.slots[id]
                .as_ref()
                .unwrap()
                .row
                .name
                .contains(&self.query)
        });
        if self.visible.len() != previous {
            self.summarize();
        }
    }
    pub fn sort(&mut self, key: Column) {
        self.descending = self.column == key && !self.descending;
        self.column = key;
        // Sorting changes neither filter membership nor visible metric maxima.
        // Restore source order before comparing rows. Large initial lists
        // are commonly already ordered by namespace and name.
        if self.visible.len() == self.slots.len() {
            self.visible.clear();
            self.visible.extend(0..self.slots.len());
        }
        self.order_visible()
    }
    pub fn set_scope(&mut self, scope: Vec<String>) {
        self.deselect();
        self.scope = scope;
        self.rebuild()
    }
    fn matches(&self, e: &Entry) -> bool {
        (self.status_filter.is_none() || self.status_filter == e.workload)
            && (self.scope.is_empty()
                || e.row
                    .namespace
                    .as_ref()
                    .is_some_and(|s| self.scope.contains(s)))
            && e.row.name.contains(&self.query)
    }
    pub fn resample(&mut self, epoch: u32) {
        if self.kind.is_some() {
            return;
        }
        self.epoch = epoch;
        for e in self.slots.iter_mut().flatten() {
            e.sample(self.generation, epoch)
        }
        if matches!(self.column, Column::Cpu | Column::Memory) {
            self.rebuild()
        } else {
            self.scale()
        }
    }
    fn scale(&mut self) {
        let mut max = [0.0_f64; 2];
        for &id in &self.visible {
            let e = self.entry(id);
            max[0] = max[0].max(e.cpu.unwrap_or(0.));
            max[1] = max[1].max(e.memory.unwrap_or(0.));
        }
        self.maxima = max;
    }
    fn summarize(&mut self) {
        self.container_counts.clear();
        self.visible_statuses = 0;
        self.maxima = [0.; 2];
        for &id in &self.visible {
            let e = self.slots[id].as_ref().unwrap();
            self.visible_statuses += usize::from(!e.list_status().label.is_empty());
            if let Some(p) = &e.row.pod {
                *self.container_counts.entry(p.containers.len()).or_default() += 1;
            }
            self.maxima[0] = self.maxima[0].max(e.cpu.unwrap_or(0.));
            self.maxima[1] = self.maxima[1].max(e.memory.unwrap_or(0.));
        }
        self.update_width();
    }
    pub fn rebuild(&mut self) {
        let mut visible = std::mem::take(&mut self.visible);
        visible.clear();
        for (i, slot) in self.slots.iter().enumerate() {
            if let Some(e) = slot
                && self.matches(e)
            {
                visible.push(i);
            }
        }
        self.visible = visible;
        self.indexed_status = self.status_filter;
        self.summarize();
        self.order_visible();
    }
    fn sort_visible(&mut self) {
        self.order_visible();
        self.scale();
    }
    fn order_visible(&mut self) {
        let mut ids = std::mem::take(&mut self.visible);
        ids.sort_unstable_by(|&a, &b| {
            compare(self.entry(a), self.entry(b), self.column, self.descending)
        });
        self.visible = ids;
    }
    fn update_width(&mut self) {
        self.max_containers = self
            .container_counts
            .last_key_value()
            .map_or(0, |(&width, _)| width);
    }
    fn resize(&mut self, old: Option<usize>, new: Option<usize>) {
        if old == new {
            return;
        }
        if let Some(width) = old {
            let count = self.container_counts.get_mut(&width).unwrap();
            *count -= 1;
            if *count == 0 {
                self.container_counts.remove(&width);
            }
        }
        if let Some(width) = new {
            *self.container_counts.entry(width).or_default() += 1;
        }
        self.update_width();
    }
    fn unlink(&mut self, id: usize, replacement: Option<&str>) -> bool {
        let old = self.entry(id);
        let width = old.row.pod.as_ref().map(|p| p.containers.len());
        let changed = replacement != Some(&old.row.uid);
        let selected =
            changed && self.selection.as_ref().and_then(|row| row.resolve(self)) == Some(id);
        let position = self.position(id);
        let rescale = position.is_some()
            && (old.cpu == Some(self.maxima[0]) || old.memory == Some(self.maxima[1]));
        if position.is_some() && !old.list_status().label.is_empty() {
            self.visible_statuses -= 1;
        }
        if selected {
            self.deselect()
        }
        if let Some(pos) = position {
            self.visible.remove(pos);
            self.resize(width, None);
        }
        rescale
    }
    fn put(&mut self, object: Value, incremental: bool) {
        let meta = &object["metadata"];
        if ["name", "uid"]
            .iter()
            .any(|&key| meta[key].as_str().is_none_or(str::is_empty))
        {
            return;
        }
        if let Some(kind) = &self.kind {
            if !kind.accepts(&object, &self.scope) {
                return;
            }
        } else if object["kind"] != "Pod"
            || object["apiVersion"] != "v1"
            || meta["namespace"].as_str().is_none_or(str::is_empty)
        {
            return;
        }
        if let Some(related) = &mut self.related {
            related.put(object);
            return;
        }
        let mut e = Entry::project(&object, self.kind.is_some());
        let key = e.row.key();
        if self.kind.is_none() {
            // Only synthetic entries keep their fixture in the list.
            e.raw = object;
            e.sample(self.generation, self.epoch)
        } else {
            if self.kind.as_ref().is_some_and(Kind::cronjobs) {
                let spec = calendar::Spec::read(&object["spec"]);
                if self.schedules.get(&key) != Some(&spec) {
                    self.schedules.insert(key.clone(), spec);
                    self.schedule_revision += 1;
                }
            }
            self.bind(&key, &e, &object);
        }
        if let Some(node) = e.row.node.as_mut() {
            node.since = self.last.saturating_add(1);
        }
        if incremental {
            self.sums.fill(&mut e);
        }
        let visible = incremental && self.matches(&e);
        let width = e.row.pod.as_ref().map(|p| p.containers.len());
        let mut rescale = false;
        let id = if let Some(&id) = self.keys.get(&key) {
            if incremental {
                if !self.schedules.is_empty() && self.matches(self.entry(id)) != visible {
                    // A deletion timestamp can change membership in an Info
                    // status filter without changing the schedule.
                    self.schedule_revision += 1;
                }
                let old = self.entry(id);
                if let (Some(a), Some(b)) = (&mut e.row.node, &old.row.node)
                    && e.row.uid == old.row.uid
                    && e.created == old.created
                {
                    a.since = b.since;
                    a.capacity = b.capacity;
                    a.allocation = b.allocation.clone();
                }
                if old.sampled.is_some()
                    && e.row.uid == old.row.uid
                    && e.created == old.created
                    && usage::running(&e.row).eq(usage::running(&old.row))
                {
                    (e.cpu, e.memory, e.sampled) = (old.cpu, old.memory, old.sampled);
                }
                // A watch update often changes neither visibility nor sort position.
                // Keep the index and its usage scales intact for those rows.
                if (old.cpu, old.memory) == (e.cpu, e.memory)
                    && self.matches(old) == visible
                    && compare(old, &e, self.column, self.descending).is_eq()
                {
                    if visible {
                        let previous = usize::from(!old.list_status().label.is_empty());
                        self.resize(old.row.pod.as_ref().map(|p| p.containers.len()), width);
                        self.visible_statuses = self.visible_statuses - previous
                            + usize::from(!e.list_status().label.is_empty());
                    }
                    *self.slots[id].as_deref_mut().unwrap() = e;
                    return;
                }
                rescale = self.unlink(id, Some(&e.row.uid))
            }
            id
        } else {
            let id = self.free.pop().unwrap_or_else(|| {
                self.slots.push(None);
                self.slots.len() - 1
            });
            self.keys.insert(key, id);
            id
        };
        if visible {
            let pos = self.visible.partition_point(|&j| {
                compare(self.entry(j), &e, self.column, self.descending).is_lt()
            });
            self.visible.insert(pos, id);
            self.resize(None, width);
            self.visible_statuses += usize::from(!e.list_status().label.is_empty());
            self.maxima[0] = self.maxima[0].max(e.cpu.unwrap_or(0.));
            self.maxima[1] = self.maxima[1].max(e.memory.unwrap_or(0.));
        }
        if let Some(old) = self.slots[id].as_deref_mut() {
            *old = e;
        } else {
            self.slots[id] = Some(Box::new(e));
        }
        if rescale {
            self.scale()
        }
    }
    fn finish_snapshot(&mut self) {
        self.loaded = true;
        self.rebuild();
        if self
            .selection
            .as_ref()
            .is_some_and(|row| row.resolve(self).is_none())
        {
            self.deselect();
        }
    }
    pub fn apply(&mut self, sequence: u64, change: Change) -> bool {
        if sequence <= self.last {
            return false;
        }
        match change {
            Change::Snapshot {
                generation,
                objects,
                ..
            } if generation == self.generation => {
                self.next_expiry = i64::MAX;
                self.sums = Default::default();
                self.bindings = Default::default();
                self.schedules = Default::default();
                self.schedule_revision += 1;
                if let Some(related) = &mut self.related {
                    related.clear();
                }
                self.keys.clear();
                self.free.clear();
                self.slots.clear();
                self.visible.clear();
                // Reuse comparable lists and release a previous cluster's high-water capacity.
                let limit = objects.len().saturating_mul(2).max(64);
                if self.keys.capacity() > limit {
                    self.keys = HashMap::new();
                }
                if self.slots.capacity() > limit {
                    self.slots = Vec::new();
                }
                for ids in [&mut self.free, &mut self.visible] {
                    if ids.capacity() > limit {
                        *ids = Vec::new();
                    }
                }
                for obj in objects {
                    self.put(obj, false)
                }
                self.finish_snapshot();
            }
            Change::Upsert {
                generation, object, ..
            } if self.loaded && generation == self.generation => self.put(object, true),
            Change::Delete {
                generation,
                name,
                namespace,
                uid,
                ..
            } if self.loaded && generation == self.generation => {
                let key = format!("{}/{name}", namespace.unwrap_or_default());
                if let Some(related) = &mut self.related {
                    related.remove(&key, &uid);
                }
                if let Some(&id) = self.keys.get(&key)
                    && self.entry(id).row.uid == uid
                {
                    let rescale = self.unlink(id, None);
                    self.unbind(&key);
                    if self.schedules.remove(&key).is_some() {
                        self.schedule_revision += 1;
                    }
                    self.keys.remove(&key);
                    self.slots[id] = None;
                    self.free.push(id);
                    if rescale {
                        self.scale()
                    }
                }
            }
            _ => return false,
        }
        self.last = sequence;
        true
    }
}

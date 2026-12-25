use crate::fixture::NOW;
use kubecmdr_model::{Change, Row, WorkloadStatus, resource_row, workload_status};
use serde_json::Value;
use std::{cmp::Ordering, collections::HashMap};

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
    pub row: Row,
    pub pending: bool,
    pub cpu: Option<u32>,
    pub memory: Option<u32>,
    pub ports: String,
    pub owner: String,
    ready: Option<(u32, u32)>,
}
impl Entry {
    fn new(raw: Value) -> Self {
        let row = resource_row(&raw, Some(NOW));
        let pending = workload_status(&raw) == Some(WorkloadStatus::Pending);
        let pod = row.pod.as_ref().unwrap();
        let ports = pod.ports.join(", ");
        let owner = pod.controlled_by.clone().unwrap_or_default();
        let ready = row
            .ready
            .as_deref()
            .and_then(|s| s.split_once('/'))
            .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)));
        Self {
            raw,
            row,
            pending,
            cpu: None,
            memory: None,
            ports,
            owner,
            ready,
        }
    }
    fn sample(&mut self, generation: u64, epoch: u32) {
        (self.cpu, self.memory) = crate::metrics::Sample::fixture(&self.row, generation, epoch)
            .map(|s| s.usage(&self.row, generation, i64::from(epoch) * 15))
            .unwrap_or_default()
    }
}
fn compare(a: &Entry, b: &Entry, key: Column, desc: bool) -> Ordering {
    let x = &a.row;
    let y = &b.row;
    let ord = match key {
        Column::Name => x.name.cmp(&y.name),
        Column::Namespace => x.namespace.cmp(&y.namespace),
        Column::Containers => a.ready.cmp(&b.ready),
        Column::Restarts => x.restarts.cmp(&y.restarts),
        Column::Age => x.age_seconds.cmp(&y.age_seconds),
        Column::Status => x.status.cmp(&y.status),
        Column::Ports => a.ports.cmp(&b.ports),
        Column::Owner => a.owner.cmp(&b.owner),
        Column::Cpu | Column::Memory => {
            let (p, q) = if key == Column::Cpu {
                (a.cpu, b.cpu)
            } else {
                (a.memory, b.memory)
            };
            if p.is_none() != q.is_none() {
                return p.is_none().cmp(&q.is_none());
            }
            p.cmp(&q)
        }
    };
    (if desc { ord.reverse() } else { ord })
        .then_with(|| x.name.cmp(&y.name))
        .then_with(|| x.namespace.cmp(&y.namespace))
        .then_with(|| x.uid.cmp(&y.uid))
}

pub struct Inventory {
    generation: u64,
    last: u64,
    loaded: bool,
    slots: Vec<Option<Entry>>,
    free: Vec<usize>,
    keys: HashMap<String, usize>,
    selection: Option<(String, usize)>,
    pub visible: Vec<usize>,
    pub query: String,
    pub scope: Vec<String>,
    pub pending: bool,
    pub column: Column,
    pub descending: bool,
    pub maxima: [u32; 2],
    epoch: u32,
}
impl Inventory {
    pub fn new(generation: u64) -> Self {
        Self {
            generation,
            last: 0,
            loaded: false,
            slots: vec![],
            free: vec![],
            keys: HashMap::new(),
            selection: None,
            visible: vec![],
            query: String::new(),
            scope: vec![],
            pending: false,
            column: Column::Name,
            descending: false,
            maxima: [1; 2],
            epoch: 0,
        }
    }
    pub fn entry(&self, id: usize) -> &Entry {
        self.slots[id].as_ref().unwrap()
    }
    pub fn select(&mut self, id: usize) {
        self.selection = Some((self.entry(id).row.uid.clone(), id))
    }
    pub fn deselect(&mut self) {
        self.selection = None
    }
    pub fn has_selection(&self) -> bool {
        self.selection.is_some()
    }
    pub fn selected(&self) -> Option<usize> {
        let (uid, id) = self.selection.as_ref()?;
        let entry = self.slots.get(*id)?.as_ref()?;
        (&entry.row.uid == uid && self.matches(entry)).then_some(*id)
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
    pub fn filter(&mut self, query: &str) {
        self.query = query.trim().to_ascii_lowercase();
        self.rebuild()
    }
    pub fn sort(&mut self, key: Column) {
        self.descending = self.column == key && !self.descending;
        self.column = key;
        self.rebuild()
    }
    pub fn set_scope(&mut self, scope: Vec<String>) {
        self.deselect();
        self.scope = scope;
        self.rebuild()
    }
    fn matches(&self, e: &Entry) -> bool {
        (!self.pending || e.pending)
            && (self.scope.is_empty()
                || e.row
                    .namespace
                    .as_ref()
                    .is_some_and(|s| self.scope.contains(s)))
            && e.row.name.contains(&self.query)
    }
    pub fn resample(&mut self, epoch: u32) {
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
        let mut max = [1; 2];
        for &id in &self.visible {
            let e = self.entry(id);
            max[0] = max[0].max(e.cpu.unwrap_or(0));
            max[1] = max[1].max(e.memory.unwrap_or(0));
        }
        self.maxima = max;
    }
    pub fn rebuild(&mut self) {
        let mut ids: Vec<_> = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(i, e)| e.as_ref().filter(|e| self.matches(e)).map(|_| i))
            .collect();
        ids.sort_unstable_by(|&a, &b| {
            compare(self.entry(a), self.entry(b), self.column, self.descending)
        });
        self.visible = ids;
        self.scale();
    }
    fn unlink(&mut self, id: usize, replacement: Option<&str>) -> bool {
        let old = self.entry(id);
        let changed = replacement != Some(&old.row.uid);
        let selected = changed
            && self
                .selection
                .as_ref()
                .is_some_and(|(uid, _)| uid == &old.row.uid);
        let position = self
            .visible
            .binary_search_by(|&j| compare(self.entry(j), old, self.column, self.descending))
            .ok();
        let rescale = position.is_some()
            && (old.cpu == Some(self.maxima[0]) || old.memory == Some(self.maxima[1]));
        if selected {
            self.deselect()
        }
        if let Some(pos) = position {
            self.visible.remove(pos);
        }
        rescale
    }
    fn put(&mut self, object: Value, incremental: bool) {
        let meta = &object["metadata"];
        if object["kind"] != "Pod"
            || object["apiVersion"] != "v1"
            || ["name", "uid", "namespace"]
                .iter()
                .any(|&k| meta[k].as_str().is_none_or(str::is_empty))
        {
            return;
        }
        let mut e = Entry::new(object);
        e.sample(self.generation, self.epoch);
        let key = format!("{}/{}", e.row.namespace.as_ref().unwrap(), e.row.name);
        let mut rescale = false;
        let id = if let Some(&id) = self.keys.get(&key) {
            if incremental {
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
        if incremental && self.matches(&e) {
            let pos = self.visible.partition_point(|&j| {
                compare(self.entry(j), &e, self.column, self.descending).is_lt()
            });
            self.visible.insert(pos, id);
            self.maxima[0] = self.maxima[0].max(e.cpu.unwrap_or(0));
            self.maxima[1] = self.maxima[1].max(e.memory.unwrap_or(0));
        }
        self.slots[id] = Some(e);
        if rescale {
            self.scale()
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
                self.keys.clear();
                self.free.clear();
                self.slots.clear();
                self.visible.clear();
                for obj in objects {
                    self.put(obj, false)
                }
                self.loaded = true;
                self.rebuild();
                if let Some((uid, _)) = self.selection.take() {
                    self.selection = self
                        .slots
                        .iter()
                        .position(|v| v.as_ref().is_some_and(|e| e.row.uid == uid))
                        .map(|id| (uid, id));
                }
            }
            Change::Upsert {
                generation, object, ..
            } if self.loaded && generation == self.generation => self.put(object, true),
            Change::Delete {
                generation,
                name,
                namespace: Some(ns),
                uid,
                ..
            } if self.loaded && generation == self.generation => {
                let key = format!("{ns}/{name}");
                if let Some(&id) = self.keys.get(&key)
                    && self.entry(id).row.uid == uid
                {
                    let rescale = self.unlink(id, None);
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

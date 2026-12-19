//! Build a replacement independently while the current inventory stays interactive.
use super::{Inventory, Kind, Value};

pub struct Incoming {
    rows: Inventory,
    remaining: Option<usize>,
}
impl Incoming {
    pub fn new(generation: u64, kind: Kind, scope: Vec<String>, count: usize) -> Self {
        Self::projected(
            generation,
            kind,
            scope,
            count,
            super::related::Projection::Table,
        )
    }
    pub fn projected(
        generation: u64,
        kind: Kind,
        scope: Vec<String>,
        count: usize,
        projection: super::related::Projection,
    ) -> Self {
        Self {
            rows: Inventory::projected(generation, kind, scope, projection),
            remaining: Some(count),
        }
    }
    pub fn extend(&mut self, objects: impl IntoIterator<Item = Value>) -> bool {
        for object in objects {
            self.remaining = self.remaining.and_then(|n| n.checked_sub(1));
            if self.remaining.is_none() {
                return false;
            }
            self.rows.put(object, false);
        }
        true
    }
    pub(crate) fn install(self, sequence: u64, current: &mut Inventory) -> bool {
        let mut next = self.rows;
        if self.remaining != Some(0)
            || sequence <= current.last
            || next.generation != current.generation
            || next.kind != current.kind
            || next.scope != current.scope
            || next.projection() != current.projection()
        {
            return false;
        }
        next.last = sequence;
        next.schedule_revision = current.schedule_revision + 1;
        next.column = current.column;
        next.descending = current.descending;
        next.status_filter = current.status_filter;
        next.query = std::mem::take(&mut current.query);
        next.selection = current.selection.take();
        next.finish_snapshot();
        *current = next;
        true
    }
}

//! Keep a scrolled table stationary across watch batches and snapshot swaps.
use super::{Column, Identity, Inventory};

#[derive(Default)]
pub struct Viewport {
    top: usize,
    order: Option<(Column, bool)>,
    rows: [Identity; 3],
}

impl Viewport {
    pub fn capture(&mut self, inv: &Inventory, top: usize) {
        self.top = top;
        self.order = Some((inv.column, inv.descending));
        if top == 0 {
            return;
        }
        for (i, identity) in self.rows.iter_mut().enumerate() {
            if let Some(&slot) = inv.visible.get(top + i) {
                identity.set(&inv.entry(slot).row);
            } else {
                identity.key.clear();
            }
        }
    }

    pub fn restore(&self, inv: &Inventory, top: usize) -> usize {
        if inv.visible.is_empty() {
            return 0;
        }
        if top == 0 || top != self.top || self.order != Some((inv.column, inv.descending)) {
            return top;
        }
        // A sort value can change on just one of these rows. Prefer the
        // common shift of its neighbors over jumping to a distant rank.
        let mut positions = [0; 3];
        let mut count = 0;
        for (i, identity) in self.rows.iter().enumerate() {
            let Some(slot) = identity.resolve(inv) else {
                continue;
            };
            if inv.visible.get(top + i) == Some(&slot) {
                positions[count] = top;
            } else if let Some(index) = inv.position(slot) {
                positions[count] = index.saturating_sub(i);
            } else {
                continue;
            }
            count += 1;
        }
        match count {
            0 => top,
            3 => {
                positions.sort_unstable();
                positions[1]
            }
            _ => positions[0],
        }
    }
}

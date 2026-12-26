//! A read-only view of the current virtual rows for browser table navigation.
//! Only projected cell text crosses this boundary, never the source objects.
use gpui_pods::inventory::{AgeClock, Column, Entry, Inventory, usage};
use std::ops::Range;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = gpuiResourceTable)]
    fn publish(data: &str);
}

pub(crate) fn clear() {
    publish("");
}

#[derive(Default)]
pub(crate) struct Table {
    pub range: Range<usize>,
    pub ages: AgeClock,
}

impl Table {
    pub fn publish(&mut self, inv: &Inventory) {
        let now = web_time::SystemTime::now()
            .duration_since(web_time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        self.ages = AgeClock::new(now);
        let columns = inv.columns();
        let title = inv.kind.as_ref().map(|k| k.title()).unwrap_or_default();
        let headers: Vec<_> = columns
            .iter()
            .map(|(key, name)| {
                let sort = if *key != inv.column {
                    "none"
                } else if inv.descending {
                    "descending"
                } else {
                    "ascending"
                };
                (name, sort)
            })
            .collect();
        let selected = inv.selected();
        let rows: Vec<_> = self
            .range
            .clone()
            .take_while(|&pos| pos < inv.visible.len())
            .map(|pos| {
                let id = inv.visible[pos];
                let entry = inv.entry(id);
                let cells: Vec<_> = columns
                    .iter()
                    .map(|(key, _)| cell(inv, entry, *key, &mut self.ages))
                    .collect();
                // The header occupies the first row in the accessible table.
                (
                    (&entry.row.uid, &entry.row.namespace, &entry.row.name),
                    pos + 2,
                    Some(id) == selected,
                    cells,
                )
            })
            .collect();
        publish(&serde_json::to_string(&(title, inv.visible.len() + 1, headers, rows)).unwrap());
    }
}

fn cell(inv: &Inventory, entry: &Entry, key: Column, ages: &mut AgeClock) -> String {
    use Column::*;
    let text = match key {
        Containers => entry.row.pod.as_ref().map(|pod| {
            pod.containers
                .iter()
                .map(gpui_pods::pod_containers::indicator_label)
                .collect::<Vec<_>>()
                .join(", ")
        }),
        Status => entry.list_status().description(),
        Restarts => Some(entry.row.restarts.unwrap_or(0).to_string()),
        Cpu | Memory if entry.row.node.is_some() => entry.node_cell(key).map(|c| c.description),
        Cpu | Memory if entry.row.pod.is_none() => {
            inv.workload_cell(entry, key).map(|c| c.description)
        }
        Cpu => entry.cpu.map(|v| format!("{}m", usage::amount(v))),
        Memory => entry.memory.map(|v| format!("{} Mi", usage::amount(v))),
        Age => ages.label(entry),
        _ => None,
    };
    text.filter(|v| !v.is_empty())
        .unwrap_or_else(|| entry.value(key).to_owned())
}

// Fixed synthetic names and UIDs let us index a Pod by its sequence number.
// This deliberately models only status upserts on a single snapshot.
use kubecmdr_model::{Change, Query, Row, State, reduce, resource_row, rows};
use serde_json::{Value, json};
use web_time::Instant;

pub fn pod(i: usize, revision: usize) -> Value {
    let ready = !(i + revision).is_multiple_of(9);
    json!({
        "kind":"Pod","apiVersion":"v1",
        "metadata":{"name":format!("api-{i:06}"), "namespace":format!("team-{:02}",i%50),
            "uid":format!("uid-{i}"), "resourceVersion":revision.to_string()},
        "spec":{"containers":[{"name":"api","image":"example.invalid/api:v1"}]},
        "status":{"phase":if ready {"Running"} else {"Pending"},
            "containerStatuses":[{"name":"api","ready":ready,"restartCount":(i+revision)%5}]}
    })
}

pub struct Inventory {
    state: State,
    pub data: Vec<Row>,
    pub visible: Vec<usize>,
    pub query: String,
    pub descending: bool,
    pub updates: usize,
    pub start: Instant,
    pub load_ms: f64,
    pub search_ms: f64,
}

impl Inventory {
    pub fn new(count: usize) -> Self {
        let objects = (0..count).map(|i| pod(i, 0)).collect();
        let start = Instant::now();
        let mut state = State::default();
        reduce(
            &mut state,
            Change::Snapshot {
                generation: 1,
                resource_version: "0".into(),
                objects,
            },
        );
        let data = rows(&state, &Query::default());
        let visible = (0..count).collect();
        Self {
            state,
            data,
            visible,
            query: String::new(),
            descending: false,
            updates: 0,
            start,
            load_ms: start.elapsed().as_secs_f64() * 1000.,
            search_ms: 0.,
        }
    }

    pub fn update(&mut self) {
        let i = ((self.updates % self.data.len()) * 7919) % self.data.len();
        self.updates += 1;
        let object = pod(i, self.updates);
        let row = resource_row(&object, None);
        debug_assert_eq!(row.uid, self.data[i].uid);
        reduce(
            &mut self.state,
            Change::Upsert {
                generation: 1,
                resource_version: self.updates.to_string(),
                object,
            },
        );
        self.data[i] = row;
    }

    pub fn filter(&mut self) {
        let start = Instant::now();
        self.visible.clear();
        self.visible.extend(
            self.data
                .iter()
                .enumerate()
                .filter(|(_, r)| r.name.contains(&self.query))
                .map(|(i, _)| i),
        );
        if self.descending {
            self.visible.reverse();
        }
        self.search_ms = start.elapsed().as_secs_f64() * 1000.;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retained_rows_match_full_projection_after_repeated_updates() {
        let mut inv = Inventory::new(1000);
        for _ in 0..1500 {
            inv.update();
        }
        assert_eq!(inv.data, rows(&inv.state, &Query::default()));
        for search in ["", "007", "absent"] {
            inv.query = search.into();
            inv.descending = true;
            inv.filter();
            let expected = rows(
                &inv.state,
                &Query {
                    search: search.into(),
                    descending: true,
                    ..Default::default()
                },
            );
            assert!(
                inv.visible
                    .iter()
                    .map(|&i| &inv.data[i])
                    .eq(expected.iter())
            );
        }
    }

    // Isolate projection cost from rendering, frame pacing and serialization.
    #[test]
    #[ignore = "timing experiment, run in release mode"]
    fn compare_projection() {
        for _ in 0..3 {
            let mut inv = Inventory::new(10000);
            let mut state = inv.state.clone();
            let start = Instant::now();
            let mut baseline = Vec::new();
            for j in 0..120 {
                reduce(
                    &mut state,
                    Change::Upsert {
                        generation: 1,
                        resource_version: (j + 1).to_string(),
                        object: pod(j * 7919 % 10000, j + 1),
                    },
                );
                baseline = std::hint::black_box(rows(&state, &Query::default()));
            }
            let full = start.elapsed();
            let start = Instant::now();
            for _ in 0..120 {
                inv.update();
            }
            let retained = start.elapsed();
            assert_eq!(inv.state, state);
            assert_eq!(inv.data, baseline);
            println!("Full {full:?}, incremental {retained:?}");
        }
    }
}

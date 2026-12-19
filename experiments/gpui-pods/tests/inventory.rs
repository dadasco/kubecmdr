use gpui_pods::{fixture::pod, inventory::*};
use kubecmdr_model::{Change, Query, Sort, State, reduce, rows};
fn snapshot(n: usize) -> Change {
    Change::Snapshot {
        generation: 4,
        resource_version: "rv".into(),
        objects: (0..n).rev().map(|i| pod(i, 0)).collect(),
    }
}
fn update(i: usize, j: usize) -> Change {
    Change::Upsert {
        generation: 4,
        resource_version: "a".into(),
        object: pod(i, j),
    }
}
fn delete(i: usize) -> Change {
    let p = pod(i, 0);
    Change::Delete {
        generation: 4,
        resource_version: "b".into(),
        namespace: Some(p["metadata"]["namespace"].as_str().unwrap().into()),
        name: p["metadata"]["name"].as_str().unwrap().into(),
        uid: p["metadata"]["uid"].as_str().unwrap().into(),
    }
}
#[test]
fn replacement_survives_delete() {
    let mut inv = Inventory::new(4);
    inv.apply(1, snapshot(1));
    inv.select(0);
    let mut change = update(0, 1);
    if let Change::Upsert { object, .. } = &mut change {
        object["metadata"]["uid"] = "new".into()
    }
    inv.apply(2, change);
    assert_eq!(inv.selected(), None);
    inv.apply(3, delete(0));
    assert_eq!(inv.visible.len(), 1);
    assert_eq!(inv.entry(inv.visible[0]).row.uid, "new");
}
#[test]
fn stale_frames() {
    let mut inv = Inventory::new(4);
    assert!(!inv.apply(1, update(0, 1)));
    assert!(inv.apply(1, snapshot(1)));
    assert!(!inv.apply(1, delete(0)));
    assert!(!Inventory::new(5).apply(2, snapshot(1)));
}
#[test]
fn matches_projection() {
    let mut inv = Inventory::new(4);
    let mut state = State::default();
    let mut seed = 42u32;
    for j in 1..160 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let i = seed as usize % 50;
        let change = if j == 1 || j == 90 {
            snapshot(40)
        } else if j % 3 == 0 {
            delete(i)
        } else {
            update(i, j)
        };
        reduce(&mut state, change.clone());
        assert!(inv.apply(j as u64, change));
        let (column, sort) = [
            (Column::Name, Sort::Name),
            (Column::Namespace, Sort::Namespace),
            (Column::Containers, Sort::Ready),
            (Column::Restarts, Sort::Restarts),
            (Column::Status, Sort::Status),
        ][j % 5];
        inv.sort(column);
        if j % 2 == 0 {
            inv.sort(column);
        }
        inv.filter(if j % 4 == 0 { "02" } else { "" });
        let q = Query {
            sort,
            descending: inv.descending,
            search: inv.query.clone(),
            ..Default::default()
        };
        assert_eq!(
            inv.visible
                .iter()
                .map(|&i| inv.entry(i).row.uid.clone())
                .collect::<Vec<_>>(),
            rows(&state, &q)
                .into_iter()
                .map(|r| r.uid)
                .collect::<Vec<_>>()
        );
    }
}
#[test]
fn identity_through_filter() {
    let mut inv = Inventory::new(4);
    inv.apply(1, snapshot(12));
    let i = inv.visible[7];
    inv.select(i);
    inv.sort(Column::Name);
    assert_eq!(inv.selected(), Some(i));
    inv.filter("missing");
    assert_eq!(inv.selected(), None);
    inv.filter("");
    assert_eq!(inv.selected(), Some(i));
    inv.set_scope(vec!["team-01".into()]);
    assert_eq!(inv.visible.len(), 1);
    assert_eq!(inv.selected(), None);
}

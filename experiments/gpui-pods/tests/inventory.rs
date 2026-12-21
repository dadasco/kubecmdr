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
            search: inv.query().to_owned(),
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

#[test]
fn relist_keeps_only_the_selected_uid() {
    let mut inv = Inventory::new(4);
    inv.apply(1, snapshot(10));
    inv.select(inv.visible[9]);
    inv.filter("000007");
    let mut change = snapshot(20);
    if let Change::Snapshot { generation, .. } = &mut change {
        *generation = 5
    }
    assert!(inv.relist(5, change));
    assert_eq!(inv.selected(), None);
    inv.filter("");
    assert_eq!(inv.entry(inv.selected().unwrap()).row.uid, "fixture-9");
    assert!(!inv.apply(100, delete(9)));
    assert!(!inv.relist(4, snapshot(10)));
}

#[test]
fn churn_preserves_sort_and_filter_membership() {
    let mut inv = Inventory::new(4);
    inv.apply(1, snapshot(10000));
    let start = std::time::Instant::now();
    let mut worst = 0;
    for j in 2..=121 {
        let tick = std::time::Instant::now();
        let i = j * 7919 % 10000;
        let frame = match j % 10 {
            1 => delete(i),
            2 => update((j - 1) * 7919 % 10000, j),
            3 => {
                inv.status_filter = inv
                    .status_filter
                    .is_none()
                    .then_some(kubecmdr_model::WorkloadStatus::Pending);
                inv.rebuild();
                update(i, j)
            }
            4 => {
                inv.sort(COLUMNS[(j / 10) % 10].0);
                update(i, j)
            }
            5 => {
                inv.resample(j as u32);
                update(i, j)
            }
            6 if j == 66 => snapshot(10000),
            _ => update(i, j),
        };
        assert!(inv.apply(j as u64, frame));
        worst = worst.max(tick.elapsed().as_micros());
        let ids = inv.visible.clone();
        let width = inv.max_containers;
        for i in [0, ids.len() / 2, ids.len().saturating_sub(1)] {
            if let Some(&slot) = ids.get(i) {
                assert_eq!(inv.position(slot), Some(i));
            }
        }
        inv.rebuild();
        assert_eq!(inv.visible, ids);
        assert_eq!(inv.max_containers, width);
    }
    println!(
        "120 churn frames plus full rebuild checks in {:?}, slowest change {worst} μs",
        start.elapsed()
    );
}

#[test]
fn replacement_is_authoritative() {
    use gpui_pods::fixture::Feed;
    let mut feed = Feed::new(1);
    feed.snapshot();
    let Change::Upsert { object: new, .. } = feed.replace(0) else {
        panic!()
    };
    assert_ne!(new["metadata"]["uid"], "fixture-0");
    let Change::Upsert { object: next, .. } = feed.next_change().unwrap() else {
        panic!()
    };
    assert_eq!(next["metadata"]["uid"], new["metadata"]["uid"]);
    let Change::Snapshot { objects, .. } = feed.snapshot() else {
        panic!()
    };
    assert_eq!(objects[0]["metadata"]["uid"], new["metadata"]["uid"]);
}

#[test]
fn last_benchmark_change_is_visible() {
    use gpui_pods::fixture::Feed;
    let mut feed = Feed::new(10000);
    let mut inv = Inventory::new(1);
    inv.apply(1, feed.snapshot());
    for _ in 0..119 {
        let change = feed.replay_change();
        inv.apply(feed.sequence, change);
    }
    assert_eq!(inv.entry(inv.visible[181]).row.status, "Running");
    let change = feed.replay_change();
    inv.apply(feed.sequence, change);
    assert_eq!(inv.entry(inv.visible[181]).row.status, "ContainerCreating");
}

#[test]
fn pod_columns_keep_missing_values_last_and_display_unknowns() {
    use serde_json::json;
    let mut inv = Inventory::new(4);
    let mut missing = pod(0, 0);
    missing["spec"] = json!({"containers":[{"name":"web"}]});
    missing["metadata"]["ownerReferences"] = json!([]);
    missing["status"] = json!({});
    let mut known = pod(1, 0);
    known["spec"] = json!({"containers":[{"name":"api","ports":[{"containerPort":80}]}]});
    known["metadata"]["ownerReferences"] =
        json!([{"controller":true,"kind":"ReplicaSet","name":"rs"}]);
    inv.apply(
        1,
        Change::Snapshot {
            generation: 4,
            resource_version: "1".into(),
            objects: vec![missing, known],
        },
    );
    let row = inv.entry(0);
    assert_eq!(row.value(Column::Ports), "—");
    assert_eq!(row.value(Column::Owner), "—");
    // The shared model sums all known restarts on a Pod. Individual counts remain optional.
    assert_eq!(row.row.restarts, Some(0));
    assert_eq!(row.row.pod.as_ref().unwrap().containers[0].restarts, None);
    for key in [Column::Ports, Column::Owner] {
        for _ in 0..2 {
            inv.sort(key);
            assert_eq!(inv.visible, [1, 0]);
        }
    }
}

#[test]
fn indicator_column_grows_on_watch_and_resets_on_relist() {
    let mut inv = Inventory::new(4);
    inv.apply(1, snapshot(1));
    let initial = inv.max_containers;
    let mut object = pod(0, 0);
    object["spec"]["containers"] = (0..8)
        .map(|id| serde_json::json!({"name":format!("c{id}")}))
        .collect();
    inv.apply(
        2,
        Change::Upsert {
            generation: 4,
            resource_version: "2".into(),
            object,
        },
    );
    assert!(inv.max_containers >= 8);
    inv.apply(3, snapshot(1));
    assert_eq!(inv.max_containers, initial);
}

#[test]
fn drilldown_tracks_status_changes_and_relist() {
    use kubecmdr_model::WorkloadStatus::*;
    let kind = gpui_pods::resources::Kind {
        id: "deployment".into(),
        group: "apps".into(),
        kind: "Deployment".into(),
        version: "v1".into(),
        plural: "deployments".into(),
        section: "Workloads".into(),
        namespaced: true,
    };
    let deployment = |n| serde_json::json!({"apiVersion":"apps/v1","kind":"Deployment","metadata":{"name":"api","namespace":"test","uid":"uid-1"},"spec":{"replicas":3},"status":{"availableReplicas": n}});
    let mut inv = Inventory::connected(4, kind, vec![]);
    inv.status_filter = Some(NotReady);
    inv.filter("api");
    assert!(inv.apply(
        1,
        Change::Snapshot {
            generation: 4,
            resource_version: "rv".into(),
            objects: vec![deployment(2)]
        }
    ));
    assert_eq!(inv.visible.len(), 1);
    assert!(inv.apply(
        2,
        Change::Upsert {
            generation: 4,
            resource_version: "rv2".into(),
            object: deployment(3)
        }
    ));
    assert!(inv.visible.is_empty());
    assert!(inv.apply(
        3,
        Change::Snapshot {
            generation: 4,
            resource_version: "rv3".into(),
            objects: vec![deployment(3)]
        }
    ));
    assert!(inv.visible.is_empty());
    inv.status_filter = None;
    inv.rebuild();
    assert_eq!(inv.visible.len(), 1);
}
#[test]
fn live_container_width_tracks_shrink_deletion_and_duplicate_widths() {
    let mut inv = Inventory::new(4);
    inv.apply(1, snapshot(4));
    let initial = inv.max_containers;
    let wide = |i| {
        let mut object = pod(i, 0);
        object["spec"]["containers"] = (0..60)
            .map(|id| serde_json::json!({"name":format!("sidecar-{id}")}))
            .collect();
        Change::Upsert {
            generation: 4,
            resource_version: "2".into(),
            object,
        }
    };
    inv.apply(2, wide(0));
    let widest = inv.max_containers;
    inv.apply(3, wide(0));
    inv.apply(4, wide(1));
    inv.apply(5, update(1, 1));
    assert_eq!(inv.max_containers, widest);
    inv.apply(6, delete(0));
    assert!(inv.max_containers <= initial);
    inv.apply(7, wide(2));
    inv.apply(8, update(2, 2));
    assert!(inv.max_containers <= initial);
    inv.apply(9, wide(0));
    inv.filter("no-matches");
    assert_eq!(inv.max_containers, 0);
    inv.apply(10, delete(0));
    inv.filter("");
    assert!(inv.max_containers <= initial);
}
#[test]
fn viewport_preserves_neighbors_on_inserts_deletions_slot_reuse_and_relist() {
    let mut inv = Inventory::new(4);
    inv.apply(1, snapshot(1000));
    let mut viewport = Viewport::default();
    viewport.capture(&inv, 200);
    inv.apply(2, delete(52));
    assert_eq!(viewport.restore(&inv, 200), 199);
    inv.apply(3, delete(200));
    assert_eq!(
        viewport.restore(&inv, 200),
        198,
        "next survivor keeps its screen row"
    );
    inv.apply(4, update(52, 1));
    assert_eq!(viewport.restore(&inv, 200), 199);
    inv.apply(5, snapshot(1000));
    assert_eq!(viewport.restore(&inv, 200), 200);
    assert_eq!(viewport.restore(&inv, 206), 206, "scroll input wins");
    inv.sort(Column::Name);
    assert_eq!(viewport.restore(&inv, 200), 200, "manual sorting wins");
    viewport.capture(&inv, 0);
    inv.apply(6, delete(999));
    assert_eq!(viewport.restore(&inv, 0), 0);
}
#[test]
fn viewport_keeps_rank_if_the_anchored_rows_disappear() {
    let mut inv = Inventory::new(4);
    inv.apply(1, snapshot(1000));
    let mut viewport = Viewport::default();
    viewport.capture(&inv, 500);
    for i in 490..510 {
        inv.apply(i as u64, delete(i));
    }
    assert_eq!(viewport.restore(&inv, 500), 500);
    inv.filter("abc");
    assert_eq!(viewport.restore(&inv, 500), 0);
}

#[test]
fn viewport_tolerates_one_row_resorting_on_a_watch_update() {
    let mut inv = Inventory::new(4);
    inv.apply(1, snapshot(1000));
    inv.sort(Column::Restarts);
    let mut viewport = Viewport::default();
    viewport.capture(&inv, 30);
    let first = inv.visible[30];
    let index = inv
        .entry(first)
        .row
        .uid
        .strip_prefix("fixture-")
        .unwrap()
        .parse()
        .unwrap();
    inv.apply(2, update(index, 4));
    assert!(inv.position(first).unwrap() >= 800);
    assert_eq!(viewport.restore(&inv, 30), 29);
}

#[test]
fn selection_checks_key_uid_visibility_and_slot_reuse() {
    let mut inv = Inventory::new(4);
    inv.apply(1, snapshot(10));
    let slot = inv.visible[2];
    inv.select(slot);
    inv.filter("000004");
    assert_eq!(inv.position(slot), None);
    assert!(!inv.visible_uid(slot, "fixture-2"));
    inv.apply(2, delete(2));
    inv.apply(3, update(11, 0));
    inv.filter("");
    assert!(inv.visible_uid(slot, "fixture-11"));
    assert!(!inv.visible_uid(slot, "fixture-2"));
    assert!(!inv.has_selection());
    inv.select(slot);
    let mut swapped = pod(11, 0);
    swapped["metadata"]["namespace"] = "elsewhere".into();
    inv.apply(
        4,
        Change::Snapshot {
            generation: 4,
            resource_version: "4".into(),
            objects: vec![swapped],
        },
    );
    assert!(!inv.has_selection());
    assert_eq!(inv.position(slot), None);
    assert!(!inv.visible_uid(slot, "fixture-11"));
}

#[test]
fn refining_a_name_search_tracks_watches_sorting_and_summary_columns() {
    let mut inv = Inventory::new(4);
    inv.apply(1, snapshot(1500));
    inv.sort(Column::Restarts);
    inv.status_filter = Some(kubecmdr_model::WorkloadStatus::Pending);
    inv.filter("a");
    assert!(inv.visible.len() < 1500);
    inv.status_filter = None;
    inv.filter("ap");
    assert_eq!(inv.visible.len(), 1500);
    inv.set_scope(vec!["team-03".to_owned()]);
    inv.filter("api");
    assert_eq!(inv.visible.len(), 30);
    inv.set_scope(vec![]);
    inv.filter("api-");
    assert_eq!(inv.visible.len(), 1500);
    let mut sequence = 1;
    for (i, q) in [
        "a", "Ap", "api-", "api-0", "00", "001", "0001", "xyz", "xyzz", "", "000", "0001", "00011",
    ]
    .into_iter()
    .enumerate()
    {
        sequence += 1;
        inv.apply(
            sequence,
            if i % 2 == 0 {
                delete(111)
            } else {
                update(111, i)
            },
        );
        inv.filter(q);
        let visible = inv.visible.clone();
        let stats = (inv.maxima, inv.max_containers, inv.columns());
        inv.rebuild();
        assert_eq!(inv.visible, visible, "{q}");
        assert_eq!(
            (inv.maxima, inv.max_containers, inv.columns()),
            stats,
            "{q}"
        );
    }
}

#[test]
#[ignore = "release performance probe for connected inventory filtering"]
fn typing_a_name_in_a_sorted_inventory() {
    use gpui_pods::live_protocol::{Packet, Payload, Watch};
    let count = 100_000;
    let kind = serde_json::from_value(serde_json::json!({
        "id":"pods","plural":"pods","namespaced":true,
        "kind":"Pod","group":"","version":"v1","section":"Workloads"
    }))
    .unwrap();
    let mut inv = Inventory::connected(4, kind, vec![]);
    let mut incoming = Incoming::new(4, inv.kind.clone().unwrap(), vec![], count);
    assert!(incoming.extend((0..count).rev().map(|n| pod(n, 0))));
    assert!(Watch::new(4).accept(
        Packet {
            generation: 4,
            sequence: 1,
            payload: Payload::Projected(Box::new(incoming))
        },
        &mut inv
    ));
    inv.sort(Column::Restarts);
    let query = "api-099999";
    let mut trials = Vec::new();
    for _ in 0..5 {
        let start = std::time::Instant::now();
        for end in 1..=query.len() {
            inv.filter(&query[..end]);
            assert_eq!(
                inv.visible.len(),
                10_usize.pow((query.len() - end).min(5) as u32)
            );
        }
        let elapsed = start.elapsed();
        assert_eq!(inv.entry(inv.visible[0]).row.name, query);
        trials.push(elapsed);
        inv.filter("");
        assert_eq!(inv.visible.len(), count);
    }
    trials.sort();
    println!(
        "{count} Pods sorted by restarts, ten prefixes, median {:?}, trials {trials:?}",
        trials[2]
    );
}

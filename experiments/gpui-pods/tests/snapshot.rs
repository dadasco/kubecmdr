use gpui_pods::{
    fixture::pod,
    inventory::{Column, Incoming, Inventory},
    live_protocol::{Health, Packet, Payload, Watch},
    resources::Kind,
};
use kubecmdr_model::Change;
use serde_json::json;

fn kind() -> Kind {
    serde_json::from_value(json!({"id":"pods","plural":"pods","namespaced":true,"kind":"Pod","group":"","version":"v1","section":"Workloads"})).unwrap()
}
fn packet(n: u64, batch: Incoming) -> Packet {
    Packet {
        sequence: n,
        generation: 1,
        payload: Payload::Projected(Box::new(batch)),
    }
}
fn current() -> (Watch, Inventory) {
    let mut inv = Inventory::connected(1, kind(), vec![]);
    let mut w = Watch::new(1);
    assert!(w.accept(
        Packet {
            generation: 1,
            sequence: 1,
            payload: Payload::Change {
                change: Change::Snapshot {
                    generation: 1,
                    resource_version: "1".into(),
                    objects: vec![pod(1, 0), pod(8, 0)]
                }
            }
        },
        &mut inv
    ));
    inv.select(1);
    (w, inv)
}
#[test]
fn accepts_only_complete_snapshots_for_this_generation_kind_and_scope() {
    let (mut w, mut inv) = current();
    let mut other = kind();
    other.version = "v2".into();
    for mut batch in [
        Incoming::new(1, kind(), vec![], 2),
        Incoming::new(2, kind(), vec![], 1),
        Incoming::new(1, kind(), vec!["team-09".into()], 1),
        Incoming::new(1, other, vec![], 1),
    ] {
        assert!(batch.extend(vec![pod(9, 0)]));
        assert!(!w.accept(packet(2, batch), &mut inv));
        assert_eq!(inv.selected(), Some(1));
        assert_eq!(inv.visible.len(), 2);
    }
    let mut overflow = Incoming::new(1, kind(), vec![], 1);
    assert!(!overflow.extend(vec![pod(9, 0), pod(10, 0)]));
    assert!(!w.accept(packet(2, overflow), &mut inv));
    let empty = Incoming::new(1, kind(), vec![], 0);
    assert!(w.accept(packet(2, empty), &mut inv));
    assert_eq!(inv.selected(), None);
    assert!(inv.visible.is_empty());
    assert_eq!(w.health, Health::Loaded);
}
#[test]
fn atomic_swap_honors_interactions_during_loading_and_later_watch_updates() {
    let (mut w, mut inv) = current();
    let mut batch = Incoming::new(1, kind(), vec![], 4);
    assert!(batch.extend(vec![pod(8, 1), pod(2, 0)]));
    inv.filter("00000");
    inv.sort(Column::Name);
    assert_eq!(inv.selected(), Some(1));
    assert!(batch.extend(vec![pod(2, 2), pod(12, 1)]));
    assert!(w.accept(packet(2, batch), &mut inv));
    assert_eq!(inv.selected(), Some(0));
    assert_eq!(inv.visible, [0, 1]);
    assert_eq!(inv.entry(1).row.restarts, Some(4));
    assert!(!w.accept(packet(2, Incoming::new(1, kind(), vec![], 0)), &mut inv));
    assert!(w.accept(
        Packet {
            generation: 1,
            sequence: 3,
            payload: Payload::Change {
                change: Change::Upsert {
                    generation: 1,
                    resource_version: "3".into(),
                    object: pod(9, 0)
                }
            }
        },
        &mut inv
    ));
    assert_eq!(inv.visible, [3, 0, 1]);
}
#[test]
fn projections_are_local_only_and_use_the_same_resource_validation() {
    assert!(serde_json::from_value::<Payload>(json!({"type":"projected"})).is_err());
    let mut w = Watch::new(1);
    let mut inv = Inventory::connected(1, kind(), vec!["team-01".into()]);
    let mut batch = Incoming::new(1, kind(), inv.scope().to_vec(), 3);
    assert!(batch.extend(vec![pod(1, 0), pod(2, 0), json!({})]));
    assert!(w.accept(packet(1, batch), &mut inv));
    assert_eq!(inv.visible.len(), 1);
    assert_eq!(inv.entry(0).row.name, "api-000001");
}

fn page(sequence: u64, offset: usize, total: usize, ids: &[usize]) -> Packet {
    serde_json::from_value(json!({
        "sequence":sequence,"generation":1,
        "payload":{"type":"snapshotPage","offset":offset,"total":total,"objects":ids.iter().map(|&id|pod(id,0)).collect::<Vec<_>>()}
    })).unwrap()
}

#[test]
fn transport_pages_install_once_and_keep_current_selection_and_filter() {
    use gpui_pods::live_protocol::Pages;
    let mut pages = Pages::default();
    let view = (kind(), vec![]);
    let (mut w, mut inv) = current();
    assert!(
        pages
            .accept(page(2, 0, 3, &[8, 1]), Some(&view))
            .unwrap()
            .is_none()
    );
    assert_eq!(inv.selected(), Some(1));
    inv.filter("000008");
    let last = pages
        .accept(page(3, 2, 3, &[3]), Some(&view))
        .unwrap()
        .unwrap();
    assert!(w.accept(last, &mut inv));
    assert_eq!(inv.visible, [0]);
    assert_eq!(inv.selected(), Some(0));
    let empty = pages
        .accept(page(4, 0, 0, &[]), Some(&view))
        .unwrap()
        .unwrap();
    assert!(w.accept(empty, &mut inv));
    assert!(inv.visible.is_empty());
}

#[test]
fn transport_rejects_missing_repeated_or_mixed_pages_and_discards_interrupted_rows() {
    use gpui_pods::live_protocol::Pages;
    let view = (kind(), vec![]);
    let watching = Packet {
        generation: 1,
        sequence: 3,
        payload: Payload::Status {
            message: "Watching".into(),
        },
    };
    let end = Packet {
        generation: 1,
        sequence: 3,
        payload: Payload::End,
    };
    let mut stale = page(3, 1, 2, &[5]);
    stale.generation = 99;
    for invalid in [
        page(4, 1, 2, &[1]),
        page(3, 0, 2, &[3]),
        page(3, 1, 3, &[3]),
        page(3, 1, 2, &[]),
        page(3, 1, 2, &[2, 3]),
        stale,
        watching,
        end,
    ] {
        let mut pages = Pages::default();
        assert!(
            pages
                .accept(page(2, 0, 2, &[1]), Some(&view))
                .unwrap()
                .is_none()
        );
        assert!(pages.accept(invalid, Some(&view)).is_err());
    }
    let mut pages = Pages::default();
    assert!(pages.accept(page(2, 0, 2, &[1]), None).is_err());
    assert!(
        pages
            .accept(page(2, 0, 257, &vec![1; 257]), Some(&view))
            .is_err()
    );
    pages.accept(page(3, 0, 2, &[1]), Some(&view)).unwrap();
    let status = Packet {
        generation: 1,
        sequence: 4,
        payload: Payload::Status {
            message: "Data stale. Reconnecting…".into(),
        },
    };
    assert!(pages.accept(status, Some(&view)).unwrap().is_some());
    assert!(pages.accept(page(5, 1, 2, &[3]), Some(&view)).is_err());
    assert!(
        pages
            .accept(page(6, 0, 1, &[9]), Some(&view))
            .unwrap()
            .is_some()
    );
}

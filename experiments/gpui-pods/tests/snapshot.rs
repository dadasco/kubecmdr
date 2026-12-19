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
    let mut batch = Incoming::new(1, kind(), inv.scope.clone(), 3);
    assert!(batch.extend(vec![pod(1, 0), pod(2, 0), json!({})]));
    assert!(w.accept(packet(1, batch), &mut inv));
    assert_eq!(inv.visible.len(), 1);
    assert_eq!(inv.entry(0).row.name, "api-000001");
}

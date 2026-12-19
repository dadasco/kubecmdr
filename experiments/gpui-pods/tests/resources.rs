use gpui_pods::{
    inventory::{Column, Inventory},
    resources::{Kind, discover},
};
use kubecmdr_model::Change;
use serde_json::{Value, json};
fn kind(name: &str, plural: &str, ns: bool) -> Kind {
    serde_json::from_value(json!({"id":plural,"plural":plural,"namespaced":ns,"kind":name,"group":"","version":"v1","section":"Cluster","watchable":true})).unwrap()
}
fn snapshot(objects: Vec<Value>) -> Change {
    Change::Snapshot {
        generation: 1,
        objects,
        resource_version: "opaque".into(),
    }
}
fn object(name: &str, resource: &str) -> Value {
    json!({"apiVersion":"v1","kind":resource,"metadata":{"name":name,"uid":format!("uid-{name}"),"creationTimestamp":"2026-01-01T00:00:00Z"}})
}
#[test]
fn discovery_uses_identity_and_drops_subresources() {
    let catalog = discover(vec![
        kind("Service", "services", true),
        kind("Pod", "pods/log", true),
        kind("Pod", "pods", true),
        kind("Secret", "secrets", false),
        kind("Thing", "things", true),
    ]);
    assert_eq!(catalog.len(), 3);
    assert!(catalog[0].pods());
    assert_eq!(
        catalog
            .iter()
            .find(|k| k.kind == "Service")
            .unwrap()
            .title(),
        "Services"
    );
}
#[test]
fn scoped_change_validation_and_cluster_delete() {
    let mut i = Inventory::connected(1, kind("Node", "nodes", false), vec![]);
    i.apply(1, snapshot(vec![object("x", "Pod"), object("a", "Node")]));
    assert_eq!(i.visible.len(), 1);
    let row = i.entry(i.visible[0]);
    assert_eq!(row.age_at(1767225605), Some(5));
    assert!(row.row.node.is_some());
    assert!(row.raw.is_null());
    i.select(i.visible[0]);
    assert!(!i.apply(
        2,
        Change::Delete {
            generation: 2,
            resource_version: "x".into(),
            namespace: None,
            name: "a".into(),
            uid: "uid-a".into()
        }
    ));
    assert!(i.selected().is_some());
    assert!(i.apply(
        2,
        Change::Delete {
            generation: 1,
            resource_version: "x".into(),
            namespace: None,
            name: "a".into(),
            uid: "uid-a".into()
        }
    ));
    assert!(i.visible.is_empty());
    assert_eq!(i.selected(), None);
}
#[test]
fn service_columns_and_active_scope() {
    let mut inv = Inventory::connected(1, kind("Service", "services", true), vec!["blue".into()]);
    let mut svc = object("gateway", "Service");
    svc["metadata"]["namespace"] = "blue".into();
    svc["spec"] = json!({"clusterIP":"192.0.2.1","ports":[{"port":443}]});
    let mut other = svc.clone();
    other["metadata"]["namespace"] = "other".into();
    inv.apply(1, snapshot(vec![svc, other]));
    assert_eq!(inv.visible.len(), 1);
    let entry = inv.entry(inv.visible[0]);
    assert_eq!(entry.value(Column::ClusterIp), "192.0.2.1");
    assert_eq!(entry.ports, "443/TCP");
    assert_eq!(entry.cpu, None);
}
#[test]
fn secrets_never_retain_payload_or_annotations() {
    let mut inv = Inventory::connected(1, kind("Secret", "secrets", true), vec![]);
    let mut s = object("s", "Secret");
    s["metadata"]["namespace"] = "blue".into();
    s["metadata"]["resourceVersion"] = "1".into();
    s["keys"] = json!(["example"]);
    s["type"] = "Opaque".into();
    let mut unsafe_object = s.clone();
    unsafe_object["metadata"]["name"] = "unsafe".into();
    unsafe_object["data"] = json!({"example":"synthetic"});
    unsafe_object["metadata"]["annotations"] = json!({"x":"synthetic"});
    inv.apply(1, snapshot(vec![s, unsafe_object]));
    assert_eq!(inv.visible.len(), 1);
    let entry = inv.entry(inv.visible[0]);
    assert!(entry.raw.is_null());
    assert_eq!(entry.value(Column::Config(1)), "1");
}
#[test]
fn subscriptions_use_the_host_scope() {
    use gpui_pods::live_protocol::subscription;
    let k = kind("Pod", "pods", true);
    let many = subscription("owner", &k, &["one".into(), "two".into()], 4);
    assert_eq!(many["type"], "namespaces");
    assert_eq!(many["view"]["resource"], "pods");
    assert_eq!(many["view"]["generation"], 4);
    assert_eq!(
        subscription("owner", &k, &["one".into()], 5)["view"]["namespace"],
        "one"
    );
    assert!(subscription("owner",&kind("Node","nodes",false),&["one".into()],5)["view"]["namespace"].is_null());
}
#[test]
fn stale_and_denied_are_distinct_and_old_frames_do_not_restore_rows() {
    use gpui_pods::live_protocol::*;
    let mut w = Watch::new(1);
    let mut inv = Inventory::connected(1, kind("Node", "nodes", false), vec![]);
    let packet = |generation, sequence, payload| Packet {
        generation,
        sequence,
        payload,
    };
    let frame = || Payload::Change {
        change: snapshot(vec![object("x", "Node")]),
    };
    assert!(!w.accept(packet(2, 1, frame()), &mut inv));
    assert!(w.accept(packet(1, 1, frame()), &mut inv));
    w.fail();
    assert_eq!(w.health, Health::Stale);
    assert_eq!(inv.visible.len(), 1);
    assert!(w.accept(
        packet(
            1,
            2,
            Payload::Status {
                message: "Watch unavailable. Use manual refresh.".into()
            }
        ),
        &mut inv
    ));
    w.accept(packet(1, 3, Payload::End), &mut inv);
    assert_eq!(w.health, Health::Manual);
    assert!(!w.accept(packet(1, 1, frame()), &mut inv));
}

#[test]
fn reconnecting_scope_stays_stale_while_other_updates_continue() {
    use gpui_pods::live_protocol::*;
    let mut watch = Watch::new(1);
    let mut inv = Inventory::connected(1, kind("Node", "nodes", false), vec![]);
    let mut early = object("a", "Node");
    early["metadata"]["creationTimestamp"] = "2026-01-01T01:00:00Z".into();
    let mut late = object("z", "Node");
    late["metadata"]["creationTimestamp"] = "2026-01-01T02:00:00Z".into();
    for (i, payload) in [
        Payload::Change {
            change: snapshot(vec![early]),
        },
        Payload::Status {
            message: "Data stale. Reconnecting…".into(),
        },
        Payload::Change {
            change: Change::Upsert {
                generation: 1,
                resource_version: "2".into(),
                object: late,
            },
        },
    ]
    .into_iter()
    .enumerate()
    {
        assert!(watch.accept(
            Packet {
                generation: 1,
                sequence: i as u64 + 1,
                payload
            },
            &mut inv
        ));
    }
    assert_eq!(watch.health, Health::Stale);
    inv.sort(Column::Age);
    assert_eq!(inv.entry(inv.visible[0]).row.name, "z");
    assert_eq!(inv.entry(inv.visible[0]).age_at(1767232801), Some(1));
    assert!(watch.accept(
        Packet {
            generation: 1,
            sequence: 4,
            payload: Payload::Status {
                message: "Watching".into()
            }
        },
        &mut inv
    ));
    assert_eq!(watch.health, Health::Live);
}

#[test]
fn refresh_keeps_filtered_snapshot_stale_until_replaced() {
    use gpui_pods::live_protocol::{Health, Watch};
    let mut inv = Inventory::connected(1, kind("Node", "nodes", false), vec![]);
    inv.apply(1, snapshot(vec![object("x", "Node")]));
    inv.filter("hidden");
    inv.restart(2);
    assert!(inv.has_snapshot());
    let mut retry = Watch::refreshing(2);
    retry.fail();
    assert_eq!(retry.health, Health::Stale);
    assert!(!inv.apply(
        1,
        Change::Upsert {
            generation: 2,
            resource_version: "2".into(),
            object: object("bad", "Node")
        }
    ));
    inv.filter("");
    assert_eq!(inv.visible.len(), 1);
    assert!(inv.apply(
        1,
        Change::Snapshot {
            generation: 2,
            objects: vec![],
            resource_version: "3".into()
        }
    ));
    assert!(inv.visible.is_empty());
}

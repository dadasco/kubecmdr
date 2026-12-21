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

#[test]
fn connected_projection_matches_model_for_pods_and_forgets_the_old_snapshot() {
    use gpui_pods::fixture::pod;
    let mut inv = Inventory::connected(1, kind("Pod", "pods", true), vec![]);
    let objects: Vec<_> = (0..1000).map(|id| pod(id, 0)).collect();
    inv.apply(1, snapshot(objects));
    for id in 0..1000 {
        let expected = kubecmdr_model::resource_row(&pod(id, 0), None);
        let row = inv.entry(id);
        assert!(row.raw.is_null());
        let details = expected.pod.unwrap();
        assert_eq!(row.value(Column::Ports), details.ports.join(", "));
        assert_eq!(row.value(Column::Owner), details.controlled_by.unwrap());
        assert_eq!(row.value(Column::Status), expected.status);
        assert_eq!(
            &row.row.pod.as_ref().unwrap().containers[..],
            details.containers.as_slice()
        );
    }
    inv.select(201);
    inv.apply(2, snapshot(vec![pod(201, 1), pod(8, 1)]));
    assert_eq!(inv.selected(), Some(0));
    assert_eq!(inv.visible, [1, 0]);
    inv.apply(3, snapshot(vec![]));
    assert_eq!(inv.selected(), None);
    assert!(inv.visible.is_empty());
    inv.apply(4, snapshot(vec![pod(203, 2)]));
    assert_eq!(inv.visible, [0]);
    assert_eq!(inv.entry(0).row.uid, "fixture-203");
}

#[test]
fn sorting_reuses_the_filtered_index_and_does_not_change_its_membership() {
    let mut inv = Inventory::connected(1, kind("Pod", "pods", true), vec![]);
    inv.apply(
        1,
        snapshot((0..100).map(|id| gpui_pods::fixture::pod(id, 0)).collect()),
    );
    inv.filter("api-00001");
    assert_eq!(inv.visible.len(), 10);
    inv.select(12);
    let allocation = inv.visible.as_ptr();
    for column in [
        Column::Namespace,
        Column::Owner,
        Column::Status,
        Column::Name,
    ] {
        inv.sort(column);
        assert!(std::ptr::eq(allocation, inv.visible.as_ptr()));
        assert_eq!(inv.selected(), Some(12));
        assert_eq!(inv.visible.len(), 10);
        assert!(inv.visible.iter().all(|i| (10..20).contains(i)));
    }
}

#[test]
fn condition_values_survive_projection_and_override_label_colors() {
    use gpui_pods::status::Tone::*;
    for (label, value, tone) in [
        ("Ready", "False", Bad),
        ("Ready", "True", Good),
        ("Degraded", "False", Good),
        ("Failed", "False", Good),
        ("Stalled", "True", Bad),
        ("Available", "Unknown", Unknown),
        ("Failed", "", Unknown),
        ("Healthy", "false", Unknown),
    ] {
        let mut i = Inventory::connected(1, kind("Widget", "widgets", false), vec![]);
        let mut widget = object("one", "Widget");
        widget["status"] = json!({"phase":"Running","conditions":[{"type":label,"status":value}]});
        i.apply(1, snapshot(vec![widget]));
        let row = i.entry(i.visible[0]);
        assert_eq!(row.value(Column::Status), label);
        let status = row.list_status();
        assert_eq!(status.tone(), tone);
        let value = if value.is_empty() { "Unknown" } else { value };
        assert_eq!(status.description(), Some(format!("{label}: {value}")));
        assert!(row.row_label().ends_with(&format!(", {label}: {value}")));
    }
}

#[test]
fn phase_badges_follow_explorer_warning_precedence_and_unknown_fallback() {
    use gpui_pods::status::{Status, Tone::*};
    for (label, tone) in [
        ("Running", Good),
        ("ACTIVE", Good),
        ("Bound", Good),
        ("completed", Good),
        ("Warning: FailedScheduling", Warning),
        ("Warning: BackOff", Warning),
        ("Init:ContainerCreating", Warning),
        ("PodInitializing", Warning),
        ("Waiting: Error", Bad),
        ("Pending", Warning),
        ("CrashLoopBackOff", Bad),
        ("ErrImagePull", Bad),
        ("Not Ready", Bad),
        ("reconciling", Warning),
        ("PendingApproval", Unknown),
        ("Unknown", Unknown),
        ("", Unknown),
    ] {
        let status = Status::phase(label);
        assert_eq!(status.tone(), tone, "{label}");
        assert_eq!(status.description(), None);
    }
}

#[test]
fn terminating_node_keeps_its_warning_even_if_ready() {
    let mut i = Inventory::connected(1, kind("Node", "nodes", false), vec![]);
    let mut node = object("one", "Node");
    node["metadata"]["deletionTimestamp"] = "2026-03-01T10:00:00Z".into();
    node["status"] = json!({"conditions":[{"type":"Ready","status":"True"}]});
    i.apply(1, snapshot(vec![node]));
    let row = i.entry(i.visible[0]);
    assert_eq!(row.row.node.as_ref().unwrap().fields.readiness, "Ready");
    assert_eq!(row.list_status().label, "Terminating");
    assert_eq!(row.list_status().tone(), gpui_pods::status::Tone::Warning);
}

#[test]
fn age_updates_wait_for_the_first_visible_label_to_change() {
    use gpui_pods::inventory::AgeClock;
    let mut inv = Inventory::connected(1, kind("Node", "nodes", false), vec![]);
    let mut missing = object("unknown", "Node");
    missing["metadata"]["creationTimestamp"] = Value::Null;
    let mut later = object("later", "Node");
    later["metadata"]["creationTimestamp"] = json!("2026-01-01T00:00:40Z");
    inv.apply(1, snapshot(vec![object("old", "Node"), later, missing]));
    let created = 1767225600;
    for (elapsed, label, delay) in [
        (-40, "0s", 41),
        (0, "0s", 1),
        (59, "59s", 1),
        (60, "1m", 60),
        (175, "2m", 5),
        (3599, "59m", 1),
        (3600, "1h", 3600),
        (86399, "23h", 1),
        (86400, "1d", 86400),
    ] {
        let now = created + elapsed;
        let mut clock = AgeClock::new(now);
        assert_eq!(clock.label(inv.entry(0)).as_deref(), Some(label));
        assert!(!clock.due(now + delay - 1), "{elapsed}");
        assert!(clock.due(now + delay), "{elapsed}");
        assert!(clock.due(now - 100));
    }
    let now = created + 120;
    let mut clock = AgeClock::new(now);
    assert_eq!(clock.label(inv.entry(1)).as_deref(), Some("1m"));
    assert_eq!(clock.label(inv.entry(0)).as_deref(), Some("2m"));
    assert!(clock.due(now + 40));
    let mut next = AgeClock::new(now);
    assert!(next.label(inv.entry(2)).is_none());
    assert!(!next.due(now + 86400));
}

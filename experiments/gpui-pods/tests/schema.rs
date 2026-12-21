use gpui_pods::{
    inventory::{Column, Inventory},
    resources::Kind,
};
use kubecmdr_model::Change;
use serde_json::{Value, json};

fn kind(group: &str, name: &str, plural: &str, namespaced: bool) -> Kind {
    Kind {
        id: plural.into(),
        group: group.into(),
        version: "v1".into(),
        kind: name.into(),
        plural: plural.into(),
        namespaced,
        section: "Configuration".into(),
    }
}
fn headers(i: &Inventory) -> Vec<String> {
    i.columns().into_iter().map(|(_, title)| title).collect()
}
fn widget(name: &str, phase: &str) -> Value {
    json!({"apiVersion":"example.org/v1","kind":"Widget","metadata":{"name":name,"uid":name},"status":{"phase":phase}})
}
fn snapshot(objects: Vec<Value>) -> Change {
    Change::Snapshot {
        generation: 1,
        objects,
        resource_version: "1".into(),
    }
}
#[test]
fn configuration_schema_survives_empty_lists_and_filters() {
    for (group, name, plural, expected) in [
        (
            "",
            "Secret",
            "secrets",
            vec!["Type", "Keys", "CPU", "Memory"],
        ),
        (
            "",
            "LimitRange",
            "limitranges",
            vec![
                "Item type",
                "Min",
                "Max",
                "Default limit",
                "Default request",
                "CPU",
                "Memory",
            ],
        ),
        (
            "autoscaling",
            "HorizontalPodAutoscaler",
            "horizontalpodautoscalers",
            vec![
                "Target", "Metrics", "Min", "Max", "Current", "Desired", "CPU", "Memory",
            ],
        ),
        (
            "coordination.k8s.io",
            "Lease",
            "leases",
            vec!["Holder", "Duration", "Last renewal"],
        ),
    ] {
        let mut i = Inventory::connected(1, kind(group, name, plural, true), vec![]);
        let mut full = vec!["Name", "Namespace"];
        full.extend(expected);
        full.push("Age");
        assert_eq!(headers(&i), full);
        i.apply(1, snapshot(vec![]));
        assert_eq!(headers(&i), full);
        i.filter("unmatched");
        assert_eq!(headers(&i), full);
    }
}
#[test]
fn visible_status_column_tracks_replacements_filters_and_deletes() {
    let mut i = Inventory::connected(1, kind("example.org", "Widget", "widgets", false), vec![]);
    let empty = ["Name", "Age"];
    let populated = ["Name", "Status", "Age"];
    i.apply(1, snapshot(vec![widget("one", ""), widget("two", "")]));
    assert_eq!(headers(&i), empty);
    let change = |phase| Change::Upsert {
        generation: 1,
        resource_version: "2".into(),
        object: widget("two", phase),
    };
    i.apply(2, change("Active"));
    assert_eq!(headers(&i), populated);
    i.filter("one");
    assert_eq!(headers(&i), empty);
    assert!(
        i.overview_columns()
            .iter()
            .any(|(c, _)| *c == Column::Status)
    );
    i.filter("");
    assert_eq!(headers(&i), populated);
    i.apply(3, change(""));
    assert_eq!(headers(&i), empty);
    i.apply(4, change("Pending"));
    i.apply(
        5,
        Change::Delete {
            generation: 1,
            resource_version: "4".into(),
            namespace: None,
            name: "two".into(),
            uid: "two".into(),
        },
    );
    assert_eq!(headers(&i), empty);
    i.apply(
        6,
        snapshot(vec![widget("first", "Ready"), widget("first", "")]),
    );
    assert_eq!(headers(&i), empty);
}

#[test]
fn volume_service_and_workload_schemas_match_api_identity() {
    let pv = Inventory::connected(
        1,
        kind("", "PersistentVolume", "persistentvolumes", false),
        vec![],
    );
    assert_eq!(
        headers(&pv),
        ["Name", "Claim namespace", "Claim name", "Age"]
    );
    let mut service = Inventory::connected(1, kind("", "Service", "services", true), vec![]);
    service.apply(1,snapshot(vec![json!({"apiVersion":"v1","kind":"Service","metadata":{"namespace":"one","name":"gateway","uid":"gateway"},"spec":{"type":"ClusterIP"}})]));
    assert_eq!(
        headers(&service),
        [
            "Name",
            "Namespace",
            "Status",
            "Cluster IP",
            "External IP",
            "Ports",
            "CPU",
            "Memory",
            "Age"
        ]
    );
    for group in ["apps", "example.org"] {
        let i = Inventory::connected(1, kind(group, "Deployment", "deployments", true), vec![]);
        assert_eq!(
            i.columns().iter().any(|(c, _)| *c == Column::Cpu),
            group == "apps"
        );
        assert_eq!(
            i.columns().iter().any(|(c, _)| *c == Column::Ready),
            group == "apps"
        );
    }
}

#[test]
fn secret_key_names_follow_the_selected_version_without_details_requests() {
    let mut inv = Inventory::connected(1, kind("", "Secret", "secrets", true), vec![]);
    let secret = |uid: &str, version: &str, keys: Value| {
        json!({
            "kind":"Secret","apiVersion":"v1","type":"Opaque","keys":keys,
            "metadata":{"name":"first","namespace":"default","uid":uid,"resourceVersion":version}
        })
    };
    inv.apply(1, snapshot(vec![secret("one", "1", json!(["z", "a"]))]));
    assert!(inv.secret_summary().is_none());
    inv.select(inv.visible[0]);
    assert_eq!(inv.secret_summary().unwrap().keys, ["a", "z"]);
    assert!(gpui_pods::inspection::Inspection::selected(&inv, "c", 1).is_none());
    for (seq, uid) in [(2, "one"), (3, "other")] {
        inv.apply(
            seq,
            Change::Upsert {
                generation: 1,
                resource_version: seq.to_string(),
                object: secret(uid, &seq.to_string(), json!(["rotated"])),
            },
        );
        if seq == 2 {
            let summary = inv.secret_summary().unwrap();
            assert_eq!(summary.resource_version, "2");
            assert_eq!(summary.keys, ["rotated"]);
        }
    }
    assert!(inv.secret_summary().is_none());
}

#[test]
fn status_counter_matches_visible_rows_during_watch_churn() {
    let mut inv = Inventory::connected(1, kind("example.org", "Widget", "widgets", false), vec![]);
    inv.apply(1, snapshot(vec![]));
    for n in 2u64..802 {
        let name = format!("app-{}", n.wrapping_mul(37) % 31);
        let change = if n % 4 == 0 {
            Change::Delete {
                generation: 1,
                resource_version: n.to_string(),
                namespace: None,
                name: name.clone(),
                uid: name,
            }
        } else {
            Change::Upsert {
                generation: 1,
                resource_version: n.to_string(),
                object: widget(&name, if n % 13 == 0 { "Active" } else { "" }),
            }
        };
        inv.apply(n, change);
        if n % 23 == 0 {
            inv.filter(if n % 46 == 0 { "" } else { "app-2" });
        }
        if n % 17 == 0 {
            inv.sort(if n % 34 == 0 {
                Column::Name
            } else {
                Column::Status
            });
        }
        assert_eq!(
            inv.columns().iter().any(|(c, _)| *c == Column::Status),
            inv.visible
                .iter()
                .any(|&id| !inv.entry(id).value(Column::Status).is_empty()),
            "change {n}"
        );
    }
}

#[test]
fn secret_disclosure_binds_one_listed_key_to_one_live_selection() {
    use gpui_pods::live_protocol::secrets::{LIFETIME, Target, ValueText};
    use std::time::Duration;
    let mut inv = Inventory::connected(1, kind("", "Secret", "secrets", true), vec!["blue".into()]);
    let object = |version: &str| {
        json!({"apiVersion":"v1","kind":"Secret","type":"Opaque","keys":["example"],
        "metadata":{"name":"fake","uid":"one","namespace":"blue","resourceVersion":version}})
    };
    inv.apply(1, snapshot(vec![object("v1")]));
    assert!(Target::selected(&inv, "c", 1).is_none());
    inv.select(inv.visible[0]);
    let target = Target::selected(&inv, "c", 1).unwrap();
    assert!(target.request(&inv, "c", 1, 1).is_none());
    assert!(target.request(&inv, "other", 1, 0).is_none());
    assert!(target.request(&inv, "c", 2, 0).is_none());
    assert_eq!(
        target.request(&inv, "c", 1, 0).unwrap(),
        json!({
            "type":"revealSecret","key":"example","resourceVersion":"v1",
            "object":{"name":"fake","namespace":"blue","uid":"one",
              "view":{"resource":"secrets","connection":"c","namespace":"blue","generation":1}}
        })
    );
    inv.apply(
        2,
        Change::Upsert {
            generation: 1,
            resource_version: "v2".into(),
            object: object("v2"),
        },
    );
    assert!(target.request(&inv, "c", 1, 0).is_none());
    inv.deselect();
    assert!(!target.matches(&inv, "c", 1));
    assert_eq!(LIFETIME, Duration::from_secs(30));
    for (encoding, value) in [("utf8", "line one\n"), ("base64", "/w=="), ("utf8", "")] {
        let reply = json!({"type":"secretValue","encoding":encoding,"value":value});
        let visible = ValueText::parse(reply.clone(), Duration::from_secs(29)).unwrap();
        assert_eq!(visible.text, value);
        assert_eq!(visible.binary, encoding == "base64");
        assert!(ValueText::parse(reply, LIFETIME).is_none());
    }
    for reply in [
        json!({"type":"error","value":"unused","encoding":"utf8"}),
        json!({"type":"secretValue","encoding":"utf8"}),
        json!({"type":"secretValue","encoding":"other","value":"invalid"}),
    ] {
        assert!(ValueText::parse(reply, Duration::ZERO).is_none());
    }
}

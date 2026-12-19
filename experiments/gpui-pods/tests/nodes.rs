use gpui_pods::{
    inventory::{
        Column, Inventory,
        nodes::{Allocation, NodeAllocation, NodeSummary},
    },
    live_protocol::{Packet, Payload},
    resources::Kind,
};
use kubecmdr_model::Change;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const NOW: i64 = 1767225610000;
fn node(name: &str, uid: &str) -> Value {
    json!({"apiVersion":"v1","kind":"Node",
        "metadata":{"name": name, "uid":uid,"creationTimestamp":"2026-01-01T00:00:00Z"},
        "status":{"conditions":[{"type":"Ready","status":"True"},{"type":"MemoryPressure","status":"True"}]}})
}
fn nodes() -> Inventory {
    let kind: Kind = serde_json::from_value(json!({"id":"nodes","kind":"Node","namespaced":false,"plural":"nodes","group":"","version":"v1","section":"Cluster"})).unwrap();
    let mut inv = Inventory::connected(7, kind, vec![]);
    let mut a = node("alpha", "a");
    a["status"]["addresses"] = json!([{"type":"InternalIP","address":"192.0.2.10"}]);
    a["status"]["nodeInfo"] = json!({"kubeletVersion":"v1.30.10"});
    a["metadata"]["deletionTimestamp"] = "2026-01-01T00:00:05Z".into();
    let mut b = node("beta", "b");
    b["status"]["addresses"] = json!([{"type":"InternalIP","address":"192.0.2.2"}]);
    b["status"]["nodeInfo"] = json!({"kubeletVersion":"v1.30.2"});
    b["spec"] = json!({"unschedulable":true});
    assert!(inv.apply(
        1,
        Change::Snapshot {
            generation: 7,
            resource_version: "1".into(),
            objects: vec![a, b]
        }
    ));
    inv
}
fn reading(name: &str, cpu: f64) -> NodeSummary {
    NodeSummary {
        name: name.into(),
        ready: Some(true),
        cpu: Some(cpu),
        memory: Some(1.25),
        allocatable_cpu: Some(4.),
        allocatable_memory: Some(8.),
        timestamp: Some("2026-01-01T00:00:10Z".into()),
    }
}
#[test]
fn columns_include_all_conditions_and_numeric_addresses_and_versions() {
    let mut inv = nodes();
    let headers: Vec<_> = inv.columns().into_iter().map(|(_, label)| label).collect();
    assert_eq!(
        headers,
        [
            "Name",
            "IP Address",
            "Kube Version",
            "Schedulable",
            "Conditions",
            "CPU (cores)",
            "Memory (GiB)",
            "Age"
        ]
    );
    assert_eq!(
        inv.entry(inv.visible[0]).value(Column::Conditions),
        "Ready Terminating MemoryPressure"
    );
    for key in [
        Column::Address,
        Column::Version,
        Column::Schedule,
        Column::Conditions,
    ] {
        inv.sort(key);
        assert_eq!(inv.entry(inv.visible[0]).row.name, "beta", "{key:?}");
        inv.sort(key);
        assert_eq!(inv.entry(inv.visible[0]).row.name, "alpha");
    }
}
#[test]
fn stale_and_denied_metrics_leave_capacity_visible_but_unknown_usage_sorts_last() {
    let mut inv = nodes();
    let mut stale = reading("alpha", 3.);
    stale.timestamp = Some("2025-12-31T23:57:00Z".into());
    assert!(!inv.node_metrics(inv.node_poll(6), vec![reading("alpha", 3.)], true, NOW));
    assert!(inv.node_metrics(
        inv.node_poll(7),
        vec![stale, reading("beta", 0.)],
        true,
        NOW
    ));
    for _ in 0..2 {
        inv.sort(Column::Cpu);
        assert_eq!(inv.entry(inv.visible[0]).cpu, Some(0.));
        assert_eq!(inv.entry(inv.visible[1]).cpu, None);
    }
    inv.expire_usage(NOW + 120001);
    assert!(inv.visible.iter().all(|i| inv.entry(*i).cpu.is_none()));
    inv.node_metrics(inv.node_poll(7), vec![reading("alpha", 1.)], false, NOW);
    let alpha = inv.entry(inv.visible[0]);
    assert!(alpha.memory.is_none());
    assert_eq!(alpha.node_cell(Column::Memory).unwrap().label, "— / 8");
    assert!(
        inv.entry(inv.visible[1])
            .node_cell(Column::Memory)
            .is_none()
    );
}
#[test]
fn allocations_and_live_updates_are_bound_to_node_identity() {
    let mut inv = nodes();
    let data = NodeAllocation {
        cpu: Allocation {
            requested: Some(2.),
            limit: Some(6.),
            missing_limits: 2,
            invalid_limit: false,
        },
        memory: Allocation {
            limit: Some(8.),
            invalid_limit: true,
            ..Allocation::default()
        },
    };
    assert!(!inv.node_allocations(inv.node_poll(6), Some(BTreeMap::new())));
    assert!(inv.node_allocations(
        inv.node_poll(7),
        Some(BTreeMap::from([("alpha".to_string(), data)]))
    ));
    inv.node_metrics(
        inv.node_poll(7),
        vec![reading("alpha", 0.125), reading("beta", 1.)],
        true,
        NOW,
    );
    let update = |uid| Change::Upsert {
        generation: 7,
        resource_version: "2".into(),
        object: node("alpha", uid),
    };
    inv.apply(2, update("a"));
    let first = inv.entry(inv.visible[0]);
    let cpu = first.node_cell(Column::Cpu).unwrap();
    assert_eq!(cpu.label, "0.13 / 4");
    assert_eq!(
        cpu.description,
        "Usage 0.13 of 4 allocatable, requests 2, limits 6 (150%) partial (2 missing limits)"
    );
    assert_eq!(cpu.track, Some([Some(0.03125), Some(0.5), Some(1.)]));
    assert!(
        first
            .node_cell(Column::Memory)
            .unwrap()
            .description
            .ends_with("limits —")
    );
    assert!(
        inv.entry(inv.visible[1])
            .node_cell(Column::Cpu)
            .unwrap()
            .description
            .ends_with("requests 0, limits No limit")
    );
    inv.node_allocations(inv.node_poll(7), None);
    assert!(
        inv.entry(inv.visible[0])
            .node_cell(Column::Cpu)
            .unwrap()
            .description
            .ends_with("requests —, limits —")
    );
    let pending = inv.node_poll(7);
    inv.apply(3, update("new"));
    inv.node_metrics(pending, vec![reading("alpha", 2.)], true, NOW);
    inv.node_allocations(pending, Some(BTreeMap::new()));
    assert!(inv.entry(inv.visible[0]).node_cell(Column::Cpu).is_none());
    inv.node_metrics(
        inv.node_poll(7),
        vec![reading("alpha", 3.), reading("beta", 1.)],
        true,
        NOW,
    );
    assert!(
        inv.entry(inv.visible[0])
            .node_cell(Column::Cpu)
            .unwrap()
            .description
            .ends_with("requests —, limits —")
    );
    assert_eq!(inv.entry(inv.visible[0]).cpu, Some(3.));
    inv.restart(8);
    assert!(inv.entry(inv.visible[1]).node_cell(Column::Cpu).is_none());
}

#[test]
fn browser_protocol_understands_cluster_snapshot_errors_and_optional_allocations() {
    let decode = |payload: Value| {
        serde_json::from_value::<Packet>(json!({"generation":7,"sequence":1,"payload":payload}))
            .unwrap()
            .payload
    };
    assert!(matches!(
        decode(json!({"type":"clusterInfo","nodes":[],"nodesError":null,"metricsError":"denied"})),
        Payload::ClusterInfo {
            nodes_error: None,
            metrics_error: Some(_),
            ..
        }
    ));
    assert!(matches!(
        decode(json!({"type":"workloads","allocations":null,"charts":[]})),
        Payload::Workloads {
            allocations: None,
            ..
        }
    ));
}

#[test]
fn missing_node_address_and_version_sort_as_empty_strings() {
    let mut inv = nodes();
    inv.apply(
        2,
        Change::Upsert {
            generation: 7,
            resource_version: "2".into(),
            object: node("zulu", "z"),
        },
    );
    for key in [Column::Address, Column::Version] {
        inv.sort(key);
        assert_eq!(inv.entry(inv.visible[0]).row.name, "zulu");
        inv.sort(key);
        assert_eq!(inv.entry(inv.visible[2]).row.name, "zulu");
    }
}

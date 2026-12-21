use gpui_pods::{
    inventory::{
        Column, Inventory,
        related::{Plan, Projection},
        usage::PodUsageSample,
    },
    live_protocol::{Packet, Pages, Payload, Watch},
    resources::Kind,
};
use kubecmdr_model::Change;
use serde_json::{Value, json};

const NOW: i64 = 100000;
fn kind(kind: &str) -> Kind {
    Kind {
        id: kind.into(),
        group: match kind {
            "Deployment" | "ReplicaSet" | "DaemonSet" | "StatefulSet" => "apps",
            "Job" | "CronJob" => "batch",
            "NetworkPolicy" | "Ingress" | "IngressClass" => "networking.k8s.io",
            "HTTPRoute" | "GRPCRoute" | "Gateway" | "GatewayClass" => "gateway.networking.k8s.io",
            "PodDisruptionBudget" => "policy",
            "HorizontalPodAutoscaler" => "autoscaling",
            "VerticalPodAutoscaler" => "autoscaling.k8s.io",
            _ => "",
        }
        .into(),
        version: "v1".into(),
        kind: kind.into(),
        plural: if kind.ends_with("Class") {
            kind.to_ascii_lowercase() + "es"
        } else if kind == "Ingress" {
            "ingresses".into()
        } else if kind == "NetworkPolicy" {
            "networkpolicies".into()
        } else {
            kind.to_ascii_lowercase() + "s"
        },
        section: "Workloads".into(),
        namespaced: kind != "Namespace" && !kind.ends_with("Class"),
    }
}
fn object(k: &str, ns: &str, name: &str, owner: &str) -> Value {
    let mut o = json!({"apiVersion":match kind(k).group.as_str(){""=>"v1".into(),g=>format!("{g}/v1")},"kind":k,"metadata":{"name":name,"uid":name,"creationTimestamp":"1970-01-01T00:00:01Z"}});
    if !ns.is_empty() {
        o["metadata"]["namespace"] = ns.into();
    }
    if let Some((parent, uid)) = owner.split_once('/') {
        o["metadata"]["ownerReferences"] = json!([{"apiVersion":format!("{}/v1",kind(parent).group),"kind":parent,"uid":uid,"controller":true}]);
    }
    if k == "Pod" {
        o["spec"] = json!({"containers":[{"name":"web","resources":{"requests":{"cpu":"100m","memory":"32Mi"},"limits":{"cpu":"500m","memory":"128Mi"}}}]});
        o["status"] =
            json!({"phase":"Running","containerStatuses":[{"name":"web","state":{"running":{}}}]});
    }
    o
}
fn sample(ns: &str, name: &str) -> PodUsageSample {
    serde_json::from_value(json!({"name":name,"namespace":ns,"uid":name,"timestamp":"1970-01-01T00:01:40Z","containers":[{"name":"web","cpu":0.15,"memory":0.0625}]})).unwrap()
}
fn snapshot(inv: &mut Inventory, seq: u64, objects: Vec<Value>) {
    assert!(inv.apply(
        seq,
        Change::Snapshot {
            generation: 4,
            resource_version: "rv".into(),
            objects
        }
    ));
}
fn update(inv: &mut Inventory, seq: u64, object: Value) {
    assert!(inv.apply(
        seq,
        Change::Upsert {
            generation: 4,
            resource_version: "r".into(),
            object
        }
    ));
}
fn source(k: &str, mode: Projection) -> Inventory {
    Inventory::projected(4, kind(k), vec![], mode)
}
#[test]
fn discovery_requires_exact_groups_and_intermediates() {
    let kinds = [kind("Pod"), kind("ReplicaSet"), kind("Job")];
    for (name, parent) in [
        ("Deployment", Some("ReplicaSet")),
        ("CronJob", Some("Job")),
        ("Job", None),
        ("ReplicaSet", None),
        ("StatefulSet", None),
        ("DaemonSet", None),
        ("Namespace", None),
        ("ResourceQuota", None),
        ("LimitRange", None),
    ] {
        let plan = Plan::new(&kind(name), &kinds).unwrap();
        assert_eq!(plan.pods, kind("Pod"));
        assert_eq!(plan.parent, parent.map(kind));
    }
    assert!(Plan::new(&kind("Deployment"), &kinds[..1]).is_none());
    let mut fake = kind("StatefulSet");
    fake.group = "custom.test".into();
    assert!(Plan::new(&fake, &kinds).is_none());
}

#[test]
fn deployment_rollup_follows_controller_uids_and_rejects_stale_members() {
    let mut inv = source("Deployment", Projection::Table);
    let plan = Plan::new(&kind("Deployment"), &[kind("Pod"), kind("ReplicaSet")]).unwrap();
    let mut pods = source("Pod", plan.members());
    let mut parents = source("ReplicaSet", plan.owners());
    snapshot(
        &mut inv,
        1,
        vec![
            object("Deployment", "a", "app", ""),
            object("Deployment", "b", "other", ""),
        ],
    );
    snapshot(
        &mut parents,
        1,
        vec![object("ReplicaSet", "a", "set", "Deployment/app")],
    );
    let first = object("Pod", "a", "one", "ReplicaSet/set");
    let second = object("Pod", "a", "two", "ReplicaSet/set");
    snapshot(
        &mut pods,
        1,
        vec![
            first.clone(),
            second.clone(),
            object("Pod", "b", "x", "ReplicaSet/set"),
            object("Pod", "a", "other", "Deployment/app"),
        ],
    );
    assert!(
        pods.visible.is_empty(),
        "Secondary views must not project table rows"
    );
    assert!(pods.update_usage(4, None, vec![sample("a", "one")], NOW));
    assert!(inv.aggregate(&pods, Some(&parents), NOW));
    assert_eq!(
        inv.entry(inv.visible[0]).cpu,
        None,
        "partial samples must leave gaps"
    );
    assert!(pods.update_usage(4, None, vec![sample("a", "one"), sample("a", "two")], NOW));
    assert!(inv.aggregate(&pods, Some(&parents), NOW));
    let entry = inv.entry(inv.visible[0]);
    assert_eq!((entry.cpu, entry.memory), (Some(300.), Some(128.)));
    assert_eq!(inv.entry(inv.visible[1]).cpu, None);
    let cell = inv.workload_cell(entry, Column::Cpu).unwrap();
    assert!(cell.description.contains("200m") && cell.description.contains("1000m"));
    assert_eq!(cell.track.unwrap(), [Some(0.3), Some(0.2), Some(1.)]);
    let mut replaced = first.clone();
    replaced["metadata"]["uid"] = "new".into();
    update(&mut pods, 2, replaced);
    assert!(pods.apply(
        3,
        Change::Delete {
            generation: 4,
            resource_version: "rv".into(),
            namespace: Some("a".into()),
            name: "one".into(),
            uid: "one".into()
        }
    ));
    assert!(inv.aggregate(&pods, Some(&parents), NOW));
    assert_eq!(
        inv.entry(inv.visible[0]).cpu,
        None,
        "old sample and delete do not match replacement"
    );
    let mut terminal = first.clone();
    terminal["metadata"]["uid"] = "new".into();
    terminal["status"]["phase"] = "Succeeded".into();
    update(&mut pods, 4, terminal);
    inv.aggregate(&pods, Some(&parents), NOW);
    assert_eq!(inv.entry(inv.visible[0]).cpu, Some(150.));
    update(
        &mut parents,
        2,
        object("ReplicaSet", "a", "set", "Deployment/other"),
    );
    inv.aggregate(&pods, Some(&parents), NOW);
    assert_eq!(inv.entry(inv.visible[0]).cpu, None);
    assert_eq!(
        inv.entry(inv.visible[1]).cpu,
        None,
        "controller links may not cross namespaces"
    );
}

#[test]
fn paged_namespace_rollup_preserves_bounds_and_excludes_non_running_pods() {
    let mut inv = source("Namespace", Projection::Table);
    snapshot(&mut inv, 1, vec![object("Namespace", "", "team", "")]);
    let mode = Plan::new(&kind("Namespace"), &[kind("Pod")])
        .unwrap()
        .members();
    let mut pods = source("Pod", mode);
    let mut pages = Pages::new(mode);
    let mut pending = object("Pod", "team", "early", "");
    pending["status"]["phase"] = "Pending".into();
    let view = (kind("Pod"), vec![]);
    let mut watch = Watch::new(4);
    for (i, pod) in [pending, object("Pod", "team", "ok", "")]
        .into_iter()
        .enumerate()
    {
        let frame = Packet {
            generation: 4,
            sequence: 1 + i as u64,
            payload: Payload::SnapshotPage {
                offset: i,
                total: 2,
                objects: vec![pod],
            },
        };
        if let Some(complete) = pages.accept(frame, Some(&view)).unwrap() {
            assert_eq!(i, 1);
            assert!(watch.accept(complete, &mut pods));
        }
    }
    assert!(pods.update_usage(4, None, vec![sample("team", "ok")], NOW));
    assert!(inv.aggregate(&pods, None, NOW));
    assert_eq!(inv.entry(inv.visible[0]).cpu, Some(150.));
    inv.aggregate(&pods, None, NOW + 120001);
    assert_eq!(inv.entry(inv.visible[0]).cpu, None);
    assert!(!inv.aggregate(
        &Inventory::projected(5, kind("Pod"), vec![], mode),
        None,
        NOW
    ));
}

#[test]
fn same_controller_names_in_two_namespaces_sort_by_independent_readings() {
    let mut inv = source("StatefulSet", Projection::Table);
    let plan = Plan::new(&kind("StatefulSet"), &[kind("Pod")]).unwrap();
    let mut pods = source("Pod", plan.members());
    snapshot(
        &mut inv,
        1,
        vec![
            object("StatefulSet", "a", "db", ""),
            object("StatefulSet", "b", "db", ""),
        ],
    );
    let mut pod = object("Pod", "a", "db-0", "StatefulSet/db");
    pod["spec"]["initContainers"] =
        json!([{"name":"proxy","restartPolicy":"Always","resources":{"requests":{"cpu":"50m"}}}]);
    pod["status"]["initContainerStatuses"] = json!([{"name":"proxy","state":{"running":{}}}]);
    snapshot(
        &mut pods,
        1,
        vec![pod.clone(), object("Pod", "b", "db-0", "StatefulSet/db")],
    );
    let mut one = sample("a", "db-0");
    let two = sample("b", "db-0");
    pods.update_usage(4, None, vec![one.clone(), two.clone()], NOW);
    inv.sort(Column::Cpu);
    inv.aggregate(&pods, None, NOW);
    assert_eq!(inv.entry(inv.visible[0]).cpu, Some(150.));
    assert_eq!(inv.entry(inv.visible[1]).cpu, None);
    one.containers
        .push(serde_json::from_value(json!({"name":"proxy","cpu":0.1,"memory":0.01})).unwrap());
    assert!(pods.update_usage(4, None, vec![one, two], NOW));
    inv.aggregate(&pods, None, NOW);
    inv.sort(Column::Cpu);
    let row = inv.entry(inv.visible[0]);
    assert_eq!(row.row.namespace.as_deref(), Some("a"));
    assert_eq!(row.cpu, Some(250.));
    let cell = inv.workload_cell(row, Column::Cpu).unwrap();
    assert!(cell.description.contains("requests 150m, limits —"));
    assert_eq!(cell.track.unwrap(), [Some(1.), Some(0.6), None]);
    pod["status"]["initContainerStatuses"][0]["state"] = json!({"terminated":{"exitCode":0}});
    update(&mut pods, 2, pod);
    inv.aggregate(&pods, None, NOW);
    assert_eq!(
        inv.entry(inv.visible[0]).row.namespace.as_deref(),
        Some("b")
    );
    assert_eq!(inv.entry(inv.visible[1]).cpu, None);
}
#[test]
fn mismatched_projection_cannot_install_even_when_identity_and_sequence_match() {
    let mode = Projection::Members(gpui_pods::inventory::related::Target::Namespace);
    let mut pods = source("Pod", mode);
    let batch = gpui_pods::inventory::Incoming::new(4, kind("Pod"), vec![], 0);
    assert!(!Watch::new(4).accept(
        Packet {
            generation: 4,
            sequence: 1,
            payload: Payload::Projected(Box::new(batch))
        },
        &mut pods
    ));
    assert!(!pods.has_snapshot());
}

#[test]
fn irrelevant_watch_bursts_leave_usage_projection_unchanged() {
    let mode = Projection::Members(gpui_pods::inventory::related::Target::Controller("Job"));
    let mut pods = source("Pod", mode);
    let mut active = object("Pod", "a", "member", "Job/batch");
    snapshot(&mut pods, 1, vec![active.clone()]);
    let initial = pods.related_revision();
    for i in 2..1002 {
        if i % 2 == 0 {
            active["metadata"]["resourceVersion"] = i.to_string().into();
            update(&mut pods, i, active.clone());
        } else {
            update(
                &mut pods,
                i,
                object("Pod", "a", "other", "ReplicaSet/unrelated"),
            );
        }
    }
    assert_eq!(pods.related_revision(), initial);
    active["spec"]["containers"][0]["resources"]["limits"]["cpu"] = "3".into();
    update(&mut pods, 1002, active);
    assert_ne!(pods.related_revision(), initial);
}

fn supporting(k: &str, objects: Vec<Value>) -> Inventory {
    let plan = Plan::new(&kind(k), &[kind("Pod")]).unwrap();
    let mut pods = source("Pod", plan.members());
    let samples = objects
        .iter()
        .map(|o| {
            sample(
                o["metadata"]["namespace"].as_str().unwrap(),
                o["metadata"]["name"].as_str().unwrap(),
            )
        })
        .collect();
    snapshot(&mut pods, 1, objects);
    assert!(pods.update_usage(4, None, samples, NOW));
    pods
}
fn cpu(inv: &Inventory, name: &str) -> Option<f64> {
    inv.visible
        .iter()
        .map(|&id| inv.entry(id))
        .find(|e| e.row.name == name)
        .unwrap()
        .cpu
}
#[test]
fn services_follow_all_labels_and_same_uid_changes_without_stale_totals() {
    let mut inv = source("Service", Projection::Table);
    let mut svc = object("Service", "a", "web", "");
    svc["spec"] = json!({"selector":{"tier":"ui","tag":""}});
    let mut external = object("Service", "a", "external", "");
    external["spec"] = json!({"type":"ExternalName","selector":{"tier":"ui"}});
    let mut other = object("Service", "a", "all", "");
    other["spec"] = json!({"selector":{"tier":"ui"}});
    let mut empty = object("Service", "a", "empty", "");
    empty["spec"] = json!({"selector":{}});
    snapshot(&mut inv, 1, vec![svc.clone(), external, other, empty]);
    let labeled = |ns, name, tag: &str| {
        let mut o = object("Pod", ns, name, "");
        o["metadata"]["labels"] = json!({"tier":"ui","tag":tag});
        o
    };
    let mut pending = labeled("a", "pending", "");
    pending["status"]["phase"] = "Pending".into();
    let mut pods = supporting(
        "Service",
        vec![
            labeled("a", "first", ""),
            labeled("a", "second", "other"),
            labeled("b", "cross", ""),
            pending,
        ],
    );
    assert!(inv.aggregate(&pods, None, NOW));
    assert_eq!(cpu(&inv, "web"), Some(150.));
    assert_eq!(cpu(&inv, "all"), Some(300.));
    assert_eq!(cpu(&inv, "external"), None);
    assert_eq!(cpu(&inv, "empty"), None);
    svc["spec"]["selector"] = json!({"tag":"other"});
    update(&mut inv, 2, svc.clone());
    assert_eq!(cpu(&inv, "web"), None);
    assert_eq!(cpu(&inv, "all"), Some(300.));
    assert!(inv.aggregate(&pods, None, NOW));
    assert_eq!(cpu(&inv, "web"), Some(150.));
    update(&mut pods, 2, labeled("a", "first", "other"));
    assert!(inv.aggregate(&pods, None, NOW));
    assert_eq!(cpu(&inv, "web"), Some(300.));
    let mut invalid = labeled("a", "first", "none");
    invalid["metadata"]["labels"] = json!({"note":"ignored\u{0}tag\u{0}other\u{0}text"});
    update(&mut pods, 3, invalid);
    assert!(inv.aggregate(&pods, None, NOW));
    assert_eq!(cpu(&inv, "web"), Some(150.));
    svc["spec"]["selector"] = Value::Null;
    update(&mut inv, 3, svc);
    assert!(inv.aggregate(&pods, None, NOW));
    assert_eq!(cpu(&inv, "web"), None);
}

#[test]
fn v1_policy_selectors_handle_empty_missing_negative_and_invalid_expressions() {
    for (k, field) in [
        ("NetworkPolicy", "podSelector"),
        ("PodDisruptionBudget", "selector"),
    ] {
        let mut bad = kind(k);
        bad.version = "v1beta1".into();
        assert!(Plan::new(&bad, &[kind("Pod")]).is_none());
        let mut inv = source(k, Projection::Table);
        let mut labeled = object("Pod", "a", "labeled", "");
        labeled["metadata"]["labels"] = json!({"app":"ui","ready":""});
        let pods = supporting(
            k,
            vec![
                labeled,
                object("Pod", "a", "empty", ""),
                object("Pod", "b", "other", ""),
            ],
        );
        let cases = [
            (json!({}), Some(300.)),
            (Value::Null, None),
            (
                json!({"matchLabels":{"app":"ui"},"matchExpressions":[{"key":"ready","operator":"Exists"},{"key":"app","operator":"In","values":["ui","other"]}]}),
                Some(150.),
            ),
            (
                json!({"matchExpressions":[{"key":"app","operator":"NotIn","values":["ui"]},{"key":"ready","operator":"DoesNotExist"}]}),
                Some(150.),
            ),
            (
                json!({"matchExpressions":[{"key":"app","operator":"In","values":[]}]}),
                None,
            ),
            (
                json!({"matchExpressions":[{"key":"app","operator":"Exists","values":["no"]}]}),
                None,
            ),
            (
                json!({"matchExpressions":[{"key":"app","operator":"Unknown"}]}),
                None,
            ),
            (json!({"matchLabels":{"app":true}}), None),
        ];
        for (i, (selector, expected)) in cases.into_iter().enumerate() {
            let mut resource = object(k, "a", "target", "");
            resource["spec"][field] = selector;
            snapshot(&mut inv, i as u64 + 1, vec![resource]);
            assert!(inv.aggregate(&pods, None, NOW));
            assert_eq!(cpu(&inv, "target"), expected, "{k} case {i}");
        }
    }
}

#[test]
fn only_typed_references_count_once_per_running_pod_and_namespace() {
    for k in ["Secret", "ConfigMap"] {
        let mut inv = source(k, Projection::Table);
        let resource = |name| {
            let mut o = object(k, "a", name, "");
            if k == "Secret" {
                o["keys"] = json!(["field"]);
            }
            o
        };
        snapshot(
            &mut inv,
            1,
            [
                "shared",
                "literal",
                "projected",
                "image",
                "init",
                "debug",
                "volume",
                "wrong",
            ]
            .map(resource)
            .into(),
        );
        let mut pod = object("Pod", "a", "one", "");
        let (key, from, projected, wrong) = if k == "Secret" {
            ("secretKeyRef", "secretRef", "secret", "configMapRef")
        } else {
            ("configMapKeyRef", "configMapRef", "configMap", "secretRef")
        };
        pod["spec"]["containers"][0]["env"] =
            json!([{"value":"literal"},{"valueFrom":{key:{"name":"shared","key":"field"}}}]);
        pod["spec"]["containers"][0]["envFrom"] =
            json!([{from:{"name":"shared"}},{wrong:{"name":"wrong"}}]);
        pod["spec"]["initContainers"] = json!([{"name":"init","envFrom":[{from:{"name":"init"}}]}]);
        pod["spec"]["ephemeralContainers"] =
            json!([{"name":"debug","envFrom":[{from:{"name":"debug"}}]}]);
        pod["spec"]["imagePullSecrets"] = json!([{"name":"image"}]);
        pod["spec"]["volumes"] = json!([{"projected":{"sources":[{projected:{"name":"projected"}}]}},{"configMap":{"name":"volume"}},{"csi":{"nodePublishSecretRef":{"name":"volume"}}}]);
        let mut cross = pod.clone();
        cross["metadata"]["namespace"] = "b".into();
        let mut pods = supporting(k, vec![pod.clone(), cross]);
        assert!(inv.aggregate(&pods, None, NOW));
        for n in ["shared", "init", "debug", "projected", "volume"] {
            assert_eq!(cpu(&inv, n), Some(150.), "{k} {n}");
        }
        assert_eq!(cpu(&inv, "image"), (k == "Secret").then_some(150.));
        assert_eq!(cpu(&inv, "literal"), None);
        assert_eq!(cpu(&inv, "wrong"), None);
        pod["spec"]["containers"][0]["env"] = json!([]);
        pod["spec"]["containers"][0]["envFrom"] = json!([]);
        update(&mut pods, 2, pod);
        assert!(inv.aggregate(&pods, None, NOW));
        assert_eq!(cpu(&inv, "shared"), None);
    }
}

#[path = "workload_usage/routes.rs"]
mod routes;

#[path = "workload_usage/autoscaling.rs"]
mod autoscaling;

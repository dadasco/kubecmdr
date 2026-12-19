use super::*;
use gpui_pods::inventory::related::dependencies::Links;
fn scaler(k: &str, name: &str, target: &str, workload: &str, api: &str) -> Value {
    let mut o = object(k, "a", name, "");
    let field = if k == "HorizontalPodAutoscaler" {
        "scaleTargetRef"
    } else {
        "targetRef"
    };
    o["spec"][field] = json!({"apiVersion":api,"kind":target,"name":workload});
    o
}
fn install(source: &mut Links, k: &str, objects: Vec<Value>) {
    let rows = source
        .sources
        .iter_mut()
        .find(|r| r.kind.as_ref().unwrap().kind == k)
        .unwrap();
    snapshot(rows, 1, objects);
    assert!(rows.visible.is_empty());
}
fn catalog() -> Vec<Kind> {
    [
        "Deployment",
        "ReplicaSet",
        "CronJob",
        "Job",
        "StatefulSet",
        "ReplicationController",
        "Pod",
        "Secret",
    ]
    .map(kind)
    .into()
}
fn pod(ns: &str, name: &str, owner: &str) -> Value {
    let mut p = object("Pod", ns, name, owner);
    p["metadata"]["labels"] = json!({"app":"ui"});
    p
}
#[test]
fn follow_controllers_selectors_and_custom_direct_owners_without_discovering_arbitrary_kinds() {
    for k in ["HorizontalPodAutoscaler", "VerticalPodAutoscaler"] {
        let mut inv = source(k, Projection::Table);
        snapshot(
            &mut inv,
            1,
            vec![
                scaler(k, "web", "Deployment", "api", "apps/v1"),
                scaler(k, "revision", "ReplicaSet", "new", "apps/v1"),
                scaler(k, "copy", "Deployment", "api", "apps/v1"),
                scaler(k, "standalone", "Deployment", "search", "apps/v1"),
                scaler(k, "wrong", "Deployment", "api", "wrong.example/v1"),
                scaler(k, "custom", "WorkerPool", "queue", "custom.example/v1"),
                scaler(k, "batch", "CronJob", "nightly", "batch/v1"),
                scaler(k, "unknown", "Secret", "name", "v1"),
            ],
        );
        let mut links = Links::for_view(&inv, &catalog()).unwrap();
        let mut subscribed = links
            .subscriptions()
            .map(|(k, _)| k.kind)
            .collect::<Vec<_>>();
        subscribed.sort();
        assert_eq!(subscribed, ["CronJob", "Deployment", "Job", "ReplicaSet"]);
        let mut search = object("Deployment", "a", "search", "");
        search["spec"]["selector"] = json!({"matchLabels":{"app":"ui"}});
        install(
            &mut links,
            "Deployment",
            vec![object("Deployment", "a", "api", ""), search],
        );
        install(
            &mut links,
            "ReplicaSet",
            vec![
                object("ReplicaSet", "a", "new", "Deployment/api"),
                object("ReplicaSet", "a", "old", "Deployment/api"),
            ],
        );
        install(
            &mut links,
            "CronJob",
            vec![object("CronJob", "a", "nightly", "")],
        );
        assert!(links.install(&mut inv).is_none());
        install(
            &mut links,
            "Job",
            vec![object("Job", "a", "job", "CronJob/nightly")],
        );
        assert_eq!(links.install(&mut inv), Some(true));
        let mut custom = pod("a", "worker", "");
        custom["metadata"]["ownerReferences"] = json!([{"controller":true,"apiVersion":"custom.example/v1","kind":"WorkerPool","name":"queue","uid":"queue-id"}]);
        let mut pending = pod("a", "pending", "ReplicaSet/new");
        pending["status"]["phase"] = "Pending".into();
        let pods = supporting(
            k,
            vec![
                custom,
                pending,
                pod("a", "one", "ReplicaSet/new"),
                pod("a", "two", "ReplicaSet/old"),
                pod("a", "other", ""),
                pod("b", "cross", "ReplicaSet/new"),
                pod("a", "night", "Job/job"),
            ],
        );
        assert!(inv.aggregate(&pods, None, NOW));
        for (name, expected) in [
            ("web", Some(300.)),
            ("copy", Some(300.)),
            ("revision", Some(150.)),
            ("standalone", Some(750.)),
            ("batch", Some(150.)),
            ("custom", Some(150.)),
            ("wrong", None),
            ("unknown", None),
        ] {
            assert_eq!(cpu(&inv, name), expected, "{k} {name}");
        }
        update(
            &mut inv,
            2,
            scaler(k, "web", "ReplicaSet", "old", "apps/v1"),
        );
        assert_eq!(cpu(&inv, "web"), None);
        assert_eq!(links.install(&mut inv), Some(true));
        assert!(inv.aggregate(&pods, None, NOW));
        assert_eq!(cpu(&inv, "web"), Some(150.));
    }
}
#[test]
fn retarget_and_search_reject_outdated_sources_and_use_selected_scope() {
    let k = "HorizontalPodAutoscaler";
    let mut inv = source(k, Projection::Table);
    inv.set_scope(vec!["a".into()]);
    snapshot(
        &mut inv,
        1,
        vec![
            scaler(k, "workers", "WorkerPool", "queue", "custom.test/v1"),
            scaler(k, "state", "StatefulSet", "db", "apps/v1"),
        ],
    );
    let mut links = Links::for_view(&inv, &catalog()).unwrap();
    assert_eq!(links.sources.len(), 1);
    assert_eq!(links.sources[0].scope(), ["a"]);
    install(
        &mut links,
        "StatefulSet",
        vec![object("StatefulSet", "a", "db", "")],
    );
    assert_eq!(links.install(&mut inv), Some(true));
    inv.filter("workers");
    assert!(links.install(&mut inv).is_none());
    let direct = Links::for_view(&inv, &catalog()).unwrap();
    assert!(direct.sources.is_empty());
    assert!(direct.install(&mut inv).is_some());
    update(
        &mut inv,
        2,
        scaler(k, "workers", "Deployment", "app", "apps/v1"),
    );
    assert!(direct.install(&mut inv).is_none());
    let reloaded = Links::for_view(&inv, &catalog()).unwrap();
    assert_eq!(reloaded.sources.len(), 2);
}
#[test]
fn denied_revision_watch_preserves_independent_selectors_but_excludes_incomplete_owner_totals() {
    let k = "HorizontalPodAutoscaler";
    let mut inv = source(k, Projection::Table);
    snapshot(
        &mut inv,
        1,
        vec![
            scaler(k, "web", "Deployment", "api", "apps/v1"),
            scaler(k, "owner", "Deployment", "batch", "apps/v1"),
            scaler(k, "rc", "ReplicationController", "legacy", "v1"),
            scaler(k, "bad", "StatefulSet", "db", "apps/v1"),
        ],
    );
    let mut links = Links::for_view(&inv, &catalog()).unwrap();
    let mut web = object("Deployment", "a", "api", "");
    web["spec"]["selector"] = json!({"matchLabels":{"app":"ui"}});
    install(
        &mut links,
        "Deployment",
        vec![web, object("Deployment", "a", "batch", "")],
    );
    let mut rc = object("ReplicationController", "a", "legacy", "");
    rc["spec"]["selector"] = json!({"app":"ui"});
    install(&mut links, "ReplicationController", vec![rc]);
    let mut db = object("StatefulSet", "a", "db", "");
    db["spec"]["selector"] = json!({"matchExpressions":[{"key":"app","operator":"Other"}]});
    install(&mut links, "StatefulSet", vec![db]);
    let index = links
        .subscriptions()
        .position(|(k, _)| k.kind == "ReplicaSet")
        .unwrap();
    assert_eq!(links.install(&mut inv), None);
    assert!(links.fail_workload(index));
    assert_eq!(links.install(&mut inv), Some(true));
    let pods = supporting(
        k,
        vec![
            pod("a", "direct", "Deployment/batch"),
            pod("a", "database", "StatefulSet/db"),
            pod("b", "cross", ""),
        ],
    );
    assert!(inv.aggregate(&pods, None, NOW));
    assert_eq!(cpu(&inv, "web"), Some(300.));
    assert_eq!(cpu(&inv, "rc"), Some(300.));
    assert_eq!(cpu(&inv, "bad"), None);
    assert_eq!(cpu(&inv, "owner"), None);
}
#[test]
fn repeated_targets_share_the_same_revision_set_and_total() {
    let k = "VerticalPodAutoscaler";
    let mut inv = source(k, Projection::Table);
    snapshot(
        &mut inv,
        1,
        (0..1000)
            .map(|i| scaler(k, &format!("scale-{i}"), "CronJob", "nightly", "batch/v1"))
            .collect(),
    );
    let mut links = Links::for_view(&inv, &catalog()).unwrap();
    install(
        &mut links,
        "CronJob",
        vec![object("CronJob", "a", "nightly", "")],
    );
    install(
        &mut links,
        "Job",
        (0..10000)
            .map(|i| object("Job", "a", &format!("job-{i}"), "CronJob/nightly"))
            .collect(),
    );
    let pods = supporting(
        k,
        (0..10000)
            .map(|i| pod("a", &format!("worker-{i}"), &format!("Job/job-{i}")))
            .collect(),
    );
    let start = std::time::Instant::now();
    for changed in [true, false, false] {
        assert_eq!(links.install(&mut inv), Some(changed));
        assert!(inv.aggregate(&pods, None, NOW));
    }
    eprintln!(
        "Three autoscaler membership and total passes {:?}",
        start.elapsed()
    );
    assert_eq!(inv.visible.len(), 1000);
    for &id in &inv.visible {
        assert_eq!(inv.entry(id).cpu, Some(1500000.));
    }
    inv.filter("scale-997");
    assert_eq!(links.install(&mut inv), Some(true));
    assert!(inv.aggregate(&pods, None, NOW));
    assert_eq!(cpu(&inv, "scale-997"), Some(1500000.));
}

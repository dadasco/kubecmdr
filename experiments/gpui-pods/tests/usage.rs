use gpui_pods::{
    inventory::usage::{PodUsageSample, amount, requests},
    inventory::{Column, Inventory},
};
use kubecmdr_model::Change;
use serde_json::{Value, json};

const NOW: i64 = 1767225610000;
fn pod(ns: &str, name: &str) -> Value {
    json!({"apiVersion":"v1","kind":"Pod","metadata":{"name":name,"namespace":ns,"uid":format!("u-{name}"),"creationTimestamp":"2026-01-01T00:00:00.500Z"},
"spec":{"containers":[{"name":"app"},{"name":"done"}]},
"status":{"phase":"Running","containerStatuses":[{"name":"app","state":{"running":{}}},{"name":"done","state":{"terminated":{"exitCode":0}}}]}})
}
fn sample(ns: &str, name: &str) -> PodUsageSample {
    serde_json::from_value(json!({"name":name,"namespace":ns,"uid":format!("u-{name}"),"timestamp":"2026-01-01T00:00:10Z","containers":[{"name":"app","cpu":0.00125,"memory":0.125},{"name":"done","cpu":5.0,"memory":1.0}]})).unwrap()
}
fn inventory() -> Inventory {
    let kind=serde_json::from_value(json!({"id":"pods","plural":"pods","namespaced":true,"kind":"Pod","group":"","version":"v1","section":"Workloads","watchable":true})).unwrap();
    let mut inv = Inventory::connected(1, kind, vec!["blue".into(), "green".into()]);
    assert!(inv.apply(
        1,
        Change::Snapshot {
            generation: 1,
            objects: vec![pod("blue", "a"), pod("green", "b")],
            resource_version: "rv".into()
        }
    ));
    inv
}
#[test]
fn usage_requests_match_the_selected_namespaces() {
    let i = inventory();
    let kind = i.kind.as_ref().unwrap();
    let scoped = requests("conn", kind, i.scope(), 1);
    assert_eq!(scoped.len(), 2);
    assert_eq!(
        scoped[0],
        json!({"type":"podUsage","view":{"connection":"conn","resource":"pods","namespace":"blue","generation":1}})
    );
    assert_eq!(scoped[1]["view"]["namespace"], "green");
    assert_eq!(
        requests("conn", kind, &[], 1)[0]["view"]["namespace"],
        Value::Null
    );
    let mut service = kind.clone();
    service.kind = "Service".into();
    assert!(requests("conn", &service, &[], 1).is_empty());
}
#[test]
fn usage_is_scoped_optional_and_independent_from_pod_watches() {
    let mut i = inventory();
    assert!(!i.update_usage(2, Some("blue"), vec![sample("blue", "a")], NOW));
    assert!(!i.update_usage(1, None, vec![sample("blue", "a")], NOW));
    assert!(i.update_usage(
        1,
        Some("blue"),
        vec![sample("blue", "a"), sample("green", "b")],
        NOW
    ));
    assert_eq!(i.entry(0).cpu, Some(1.25));
    assert_eq!(i.entry(0).memory, Some(128.0));
    assert_eq!(i.entry(1).cpu, None);
    let mut s = sample("green", "b");
    s.containers[0].memory = None;
    s.containers[0].cpu = Some(0.000001);
    i.update_usage(1, Some("green"), vec![s], NOW);
    assert_eq!(i.entry(1).memory, None);
    i.filter("b");
    assert_eq!(i.maxima, [0.001, 0.]);
    i.filter("");
    assert_eq!(amount(i.entry(1).cpu.unwrap()), "<0.01");
    i.sort(Column::Cpu);
    assert_eq!(i.visible, [1, 0]);
    i.update_usage(1, Some("green"), vec![], NOW);
    assert_eq!(i.visible, [0, 1]);
    assert_eq!(i.maxima, [1.25, 128.0]);
    assert!(i.apply(
        2,
        Change::Upsert {
            generation: 1,
            object: pod("blue", "a"),
            resource_version: "2".into()
        }
    ));
    assert_eq!(i.entry(0).cpu, Some(1.25));
    let mut next = pod("blue", "a");
    next["metadata"]["uid"] = "new".into();
    i.apply(
        3,
        Change::Upsert {
            generation: 1,
            object: next,
            resource_version: "3".into(),
        },
    );
    assert_eq!(i.entry(0).cpu, None);
    assert_eq!(i.maxima, [0., 0.]);
}
#[test]
fn requires_identity_freshness_and_complete_running_set() {
    let mut i = inventory();
    let mut check = |s, expected| {
        i.update_usage(1, Some("blue"), vec![s], NOW);
        assert_eq!(i.entry(0).cpu, expected)
    };
    let s = || sample("blue", "a");
    let mut wrong = s();
    wrong.uid = Some("replaced".into());
    check(wrong, None);
    let mut missing = s();
    missing.containers.remove(0);
    check(missing, None);
    let mut invalid = s();
    invalid.containers[0].cpu = Some(-2.);
    check(invalid, None);
    for t in [
        "2026-01-01T00:00:00.499Z",
        "2026-01-01T00:01:10.001Z",
        "invalid",
    ] {
        let mut bad = s();
        bad.timestamp = t.into();
        check(bad, None)
    }
    let mut no_uid = s();
    no_uid.uid = None;
    no_uid.timestamp = "2026-01-01T00:00:00.500Z".into();
    check(no_uid.clone(), None);
    no_uid.timestamp = "2026-01-01T00:00:00.501Z".into();
    check(no_uid, Some(1.25));
    check(s(), Some(1.25));
    assert!(!i.expire_usage(NOW + 120000));
    assert_eq!(i.entry(0).cpu, Some(1.25));
    assert!(i.expire_usage(NOW + 120001));
    assert!(!i.expire_usage(NOW + 120002));
    assert_eq!(i.entry(0).cpu, None);
}

#[test]
#[ignore = "local release-mode timing of three projected 10,000-Pod batches"]
fn usage_batch_timings() {
    use gpui_pods::inventory::usage::Batch;
    let names: Vec<_> = (0..10000).map(|id| format!("api-{id:05}")).collect();
    for count in [1, 50] {
        let mut i = inventory();
        i.set_scope((0..count).map(|id| format!("tenant-{id:02}")).collect());
        let objects = names
            .iter()
            .enumerate()
            .map(|(index, name)| pod(&i.scope()[index % count], name))
            .collect();
        i.apply(
            2,
            Change::Snapshot {
                generation: 1,
                objects,
                resource_version: "2".into(),
            },
        );
        i.sort(Column::Cpu);
        for pass in 0..3 {
            let mut batches: Vec<_> = i
                .scope()
                .iter()
                .map(|ns| Batch {
                    namespace: Some(ns.clone()),
                    samples: vec![],
                })
                .collect();
            for (index, name) in names.iter().enumerate() {
                let mut s = sample(&i.scope()[index % count], name);
                s.containers[0].cpu = Some(((index * 73 + pass / 2) % 997) as f64 / 1000.);
                batches[index % count].samples.push(s);
            }
            let start = std::time::Instant::now();
            assert!(i.update_batches(1, batches, NOW));
            eprintln!(
                "10k across {count} namespaces, pass {pass}: {:?}",
                start.elapsed()
            );
            assert_eq!(i.visible.len(), 10000);
            assert!(
                i.visible
                    .windows(2)
                    .all(|ids| i.entry(ids[0]).cpu <= i.entry(ids[1]).cpu)
            )
        }
    }
}

#[test]
fn same_position_watch_updates_keep_the_row_current_and_drop_obsolete_metrics() {
    let mut i = inventory();
    i.update_usage(1, Some("blue"), vec![sample("blue", "a")], NOW);
    i.select(0);
    for seq in 2..5 {
        let mut next = pod("blue", "a");
        next["status"]["containerStatuses"][0]["restartCount"] = seq.into();
        if seq == 4 {
            next["status"]["containerStatuses"][0]["state"] =
                json!({"waiting":{"reason":"ContainerCreating"}});
        }
        i.apply(
            seq,
            Change::Upsert {
                generation: 1,
                object: next,
                resource_version: seq.to_string(),
            },
        );
        assert_eq!(i.visible, [0, 1]);
        assert_eq!(i.selected(), Some(0));
        assert_eq!(i.entry(0).row.restarts.unwrap(), seq);
        assert_eq!(i.entry(0).cpu, (seq != 4).then_some(1.25));
    }
    assert_eq!(i.maxima, [0., 0.]);
}

#[test]
fn coalesces_fifty_scopes_and_clears_only_the_failed_batch() {
    use gpui_pods::inventory::usage::Batch;
    let mut i = inventory();
    i.set_scope((0..50).map(|id| format!("tenant-{id:02}")).collect());
    let objects = i.scope().iter().map(|ns| pod(ns, "api")).collect();
    i.apply(
        2,
        Change::Snapshot {
            generation: 1,
            objects,
            resource_version: "2".into(),
        },
    );
    i.sort(Column::Cpu);
    let batches = i
        .scope()
        .iter()
        .enumerate()
        .map(|(index, ns)| {
            let mut s = sample(ns, "api");
            s.containers[0].cpu = Some((50 - index) as f64 / 1000.);
            Batch {
                namespace: Some(ns.clone()),
                samples: vec![s],
            }
        })
        .collect();
    assert!(i.update_batches(1, batches, NOW));
    assert_eq!(i.visible, (0..50).rev().collect::<Vec<_>>());
    assert_eq!(i.maxima[0], 50.);
    i.update_usage(1, Some("tenant-00"), vec![], NOW);
    assert_eq!(i.maxima[0], 49.);
    assert_eq!(i.entry(0).cpu, None);
    assert_eq!(i.entry(1).cpu, Some(49.));
}

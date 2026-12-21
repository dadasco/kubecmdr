use gpui_pods::{
    cluster_info::{Chart, Summary},
    inventory::nodes::NodeSummary,
};
use kubecmdr_model::WorkloadStatus::*;
use serde_json::json;

fn node(name: &str, at: &str) -> NodeSummary {
    serde_json::from_value(json!({"name":name,"timestamp":at,"cpu":0.5,"memory":2.5,"allocatableCpu":2.,"allocatableMemory":8.,"ready":true})).unwrap()
}

#[test]
fn incomplete_metrics_do_not_produce_percentages_or_trend_points() {
    let a = node("alpha", "1970-01-01T00:02:00Z");
    let mut b = node("beta", "1970-01-01T00:01:00Z");
    b.cpu = None;
    b.ready = None;
    b.allocatable_memory = None;
    let mut s = Summary::new(vec![a, b], None, None, 180000);
    assert_eq!(s.values(), [None, None, Some(5.)]);
    assert_eq!(s.percentages(), [None, None, None]);
    assert_eq!(s.cpu.reporting, 1);
    assert_eq!(s.memory.known, 1);
    assert_eq!(s.unknown, 1);
    assert!(!s.expire(180000));
    assert!(s.expire(180001));
    assert_eq!(s.memory.reporting, 1);
    assert!(s.stale);
    assert_eq!(s.values(), [None, None, None]);
    assert!(!s.expire(190000));
}

#[test]
fn denied_metrics_keep_capacity_and_readiness_but_no_usage() {
    let row = || node("worker", "1970-01-01T00:02:00Z");
    let s = Summary::new(vec![row()], None, None, 120000);
    assert_eq!(s.percentages(), [Some(100.), Some(25.), Some(31.25)]);
    let s = Summary::new(vec![row()], None, Some("forbidden".into()), 120000);
    assert_eq!(s.values(), [Some(1.), None, None]);
    assert_eq!(s.cpu.total, 2.);
    assert_eq!(s.rows[0].cpu, None);
}

#[test]
fn denied_inventory_keeps_independently_authorized_samples_without_totals_for_trends() {
    let row = || node("worker", "1970-01-01T00:02:00Z");
    let s = Summary::new(vec![row()], Some("forbidden".into()), None, 120000);
    assert_eq!(s.rows.len(), 1);
    assert_eq!(s.rows[0].name, "worker");
    assert_eq!(s.rows[0].ready, None);
    assert_eq!(s.rows[0].sampled, Some(120000));
    assert_eq!(s.cpu.used, 0.5);
    assert_eq!(s.memory.used, 2.5);
    assert_eq!(s.cpu.known, 0);
    assert_eq!(s.memory.known, 0);
    assert_eq!(s.values(), [None; 3]);
    assert_eq!(s.percentages(), [None; 3]);
    let s = Summary::new(
        vec![row()],
        Some("forbidden".into()),
        Some("forbidden".into()),
        120000,
    );
    assert!(s.rows.is_empty());
    assert_eq!(s.values(), [None, None, None]);
}

#[test]
fn invalid_samples_cannot_become_valid_as_screen_ages() {
    let mut s = Summary::new(
        vec![
            node("a", "bad"),
            node("b", "1970-01-01T00:05:00Z"),
            node("c", "1970-01-01T00:02:00Z"),
        ],
        None,
        None,
        120000,
    );
    assert_eq!(s.memory.reporting, 1);
    assert!(s.invalid);
    assert!(s.expire(250000));
    assert_eq!(s.memory.reporting, 0);
}

#[test]
fn ring_and_legend_use_the_same_order_and_skip_empty_segments() {
    let c:Chart=serde_json::from_value(json!({"kind":"Pod","resource":"pods","counts":{"failed":2,"running":2,"unknown":0,"pending":4}})).unwrap();
    assert_eq!(c.total(), 8);
    assert_eq!(c.status_at(0.), Some(Running));
    assert_eq!(c.status_at(0.25), Some(Pending));
    assert_eq!(c.status_at(0.99), Some(Failed));
    let empty: Chart =
        serde_json::from_value(json!({"kind":"Pod","resource":"pods","counts":{}})).unwrap();
    assert_eq!(empty.status_at(0.), None);
}

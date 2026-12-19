use gpui_pods::{
    inventory::usage::ContainerUsage,
    pod_metrics::{Metrics, Problem, Reading},
};
const NOW: i64 = 1767225610000;
fn snapshot() -> Reading {
    Reading {
        timestamp: Some("2026-01-01T00:00:10Z".into()),
        containers: vec![
            ContainerUsage {
                name: "proxy".into(),
                cpu: Some(0.125),
                memory: Some(0.5),
            },
            ContainerUsage {
                name: "app".into(),
                cpu: Some(0.025),
                memory: Some(0.25),
            },
        ],
        partial: false,
    }
}
#[test]
fn totals_keep_units_separate_and_reject_bad_samples() {
    let mut m = Metrics::default();
    m.finish(Some(snapshot()), NOW);
    assert_eq!(m.trend.latest().values, [Some(150.), Some(768.)]);
    assert_eq!(m.problem, None);
    let mut s = snapshot();
    s.containers[1].cpu = None;
    m.finish(Some(s), NOW + 1);
    assert_eq!(m.trend.latest().values, [None, Some(768.)]);
    assert_eq!(m.problem, Some(Problem::Missing));
    let mut partial = snapshot();
    partial.partial = true;
    m.finish(Some(partial), NOW + 2);
    assert_eq!(m.problem, Some(Problem::Partial));
    assert_eq!(m.trend.latest().values, [None, None]);
    m.finish(Some(snapshot()), NOW + 120001);
    assert_eq!(m.problem, Some(Problem::Stale));
    assert_eq!(m.trend.latest().values, [None, None]);
    m.finish(Some(snapshot()), NOW - 60001);
    assert_eq!(m.problem, Some(Problem::Time));
    assert_eq!(m.trend.latest().values, [None, None]);
    m.finish(None, NOW + 1);
    assert_eq!(m.problem, Some(Problem::Unavailable));
    assert!(m.containers.is_empty());
}
#[test]
fn gaps_expire_and_repeated_refreshes_are_bounded() {
    let mut m = Metrics::default();
    for i in 0..250 {
        m.finish(Some(snapshot()), NOW + i * 100);
    }
    assert_eq!(m.trend.history.len(), 240);
    m.finish(None, NOW + 25000);
    m.finish(Some(snapshot()), NOW + 26000);
    assert_eq!(m.trend.segments(0).len(), 2);
    m.finish(Some(snapshot()), NOW + 100000);
    assert_eq!(m.trend.segments(0).len(), 3);
    m.finish(None, NOW + 3700001);
    assert_eq!(m.trend.history.len(), 1);
    assert!(m.trend.segments(0).is_empty());
}

#[test]
fn chart_inspection_uses_elapsed_time_and_can_select_a_gap() {
    let mut m = Metrics::default();
    assert!(m.trend.nearest(0.1).is_none());
    m.finish(Some(snapshot()), NOW);
    m.finish(None, NOW + 25_000);
    m.finish(Some(snapshot()), NOW + 30_000);
    assert_eq!(m.trend.nearest(0.0).unwrap().checked, NOW);
    assert_eq!(m.trend.nearest(0.4).unwrap().checked, NOW);
    assert_eq!(m.trend.nearest(0.8).unwrap().values, [None, None]);
    assert_eq!(m.trend.nearest(1.0).unwrap().checked, NOW + 30_000);
}

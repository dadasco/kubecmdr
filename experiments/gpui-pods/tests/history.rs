use gpui_pods::{
    live_protocol::FeedFailure,
    pod_metrics::{CloudHistory, Metrics},
};
use serde_json::json;
const END: i64 = 1797645600000;
#[test]
fn cloud_points_use_fixed_hour_units_and_independent_last_readings() {
    let points = json!([
    {"timestamp":END-3600001,"cpu":8.0,"memory":8.0,"ready":null},
    {"timestamp":END-120000,"cpu":0.0125,"memory":0.25,"ready":null},
    {"timestamp":END-60000,"cpu":0.1,"memory":null,"ready":null},
    {"timestamp":END,"cpu":null,"memory":0.5,"ready":null},
    {"timestamp":END+1,"cpu":8.0,"memory":8.0,"ready":null}
    ]);
    let source: CloudHistory =
        serde_json::from_value(json!({"end":END,"points":points,"partial":true})).unwrap();
    let m = Metrics::from_history(source).unwrap();
    assert_eq!(m.history.len(), 3);
    assert_eq!(m.most_recent(0).unwrap().values[0], Some(100.));
    assert_eq!(m.most_recent(1).unwrap().values[1], Some(512.));
    assert!(m.position(END - 120000) > 0.96);
    assert_eq!(m.segments(1).len(), 2);
    assert_eq!(m.nearest(1.).unwrap().checked, END);
}
#[test]
fn invalid_or_empty_history_falls_back_to_live() {
    let data: CloudHistory =
        serde_json::from_value(json!({"end":END,"partial":false,"points":[]})).unwrap();
    assert!(Metrics::from_history(data).is_none());
    let error: FeedFailure =
        serde_json::from_value(json!({"code":"forbidden","retryable":false})).unwrap();
    assert!(!error.retryable);
    assert!(
        error
            .history_message()
            .contains("monitoring.timeSeries.list")
    );
}

use gpui_pods::{
    live_protocol::FeedFailure,
    trends::{CloudHistory, Series},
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
    let m = Series::pod(source).unwrap();
    assert_eq!(m.history.len(), 3);
    assert_eq!(m.range(), Some((END - 3_600_000, END)));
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
    assert!(Series::pod(data).is_none());
    let error: FeedFailure =
        serde_json::from_value(json!({"code":"forbidden","retryable":false})).unwrap();
    assert!(!error.retryable);
    assert!(
        error
            .history_message(true)
            .contains("monitoring.timeSeries.list")
    );
}

#[test]
fn cluster_trends_keep_node_counts_cores_and_gib_and_missing_buckets() {
    let source = serde_json::from_value(json!({"end":END,"partial":true,"points":[
        {"timestamp":END-120000,"cpu":3.0,"memory":2.5,"ready":5},
        {"timestamp":END-60000,"cpu":null,"memory":3.5,"ready":4},
        {"timestamp":END,"cpu":1.5,"memory":-1.0,"ready":null}
    ]}))
    .unwrap();
    let series = Series::cluster(source).unwrap();
    assert_eq!(series.latest().values, [None, Some(1.5), None]);
    assert_eq!(series.most_recent(0).unwrap().values[0], Some(4.));
    assert_eq!(series.most_recent(2).unwrap().values[2], Some(3.5));
    assert_eq!(series.segments(1).len(), 2);
    assert_eq!(series.segments(0).len(), 1);
}

#[test]
fn cluster_live_window_is_bounded_even_with_manual_refresh_and_clock_changes() {
    let mut series = Series::<3>::default();
    for i in 0..300 {
        series.append(END + i * 100, [Some(5.), None, Some(8.5)]);
    }
    assert_eq!(series.history.len(), 240);
    series.append(END - 1, [None; 3]);
    assert_eq!(series.history.len(), 1);
    series.append(END + 3600000, [Some(1.), Some(2.), Some(3.)]);
    assert_eq!(series.history.len(), 1);
    assert_eq!(series.nearest(0.).unwrap().checked, END + 3600000);
}

#[test]
fn cloud_rejects_out_of_order_points_and_handles_ready_only_samples() {
    let data =
        |points| serde_json::from_value(json!({"end":END,"partial":true,"points":points})).unwrap();
    assert!(
        Series::cluster(data(
            json!([{"timestamp":END,"ready":2},{"timestamp":END-60000,"ready":3}])
        ))
        .is_none()
    );
    let readings = json!([{"timestamp":END,"ready":0}]);
    assert!(Series::cluster(data(readings.clone())).is_some());
    assert!(Series::pod(data(readings)).is_none());
}

#[test]
fn live_axis_and_inspection_follow_the_rolling_window() {
    let mut series = Series::<2>::default();
    assert_eq!(series.range(), None);
    assert_eq!(series.cursor_index(END), None);
    series.append(END, [Some(1.), Some(3.)]);
    assert_eq!(series.range(), Some((END - 30_000, END)));
    series.append(END + 30_000, [None, Some(4.)]);
    series.append(END + 60_000, [Some(2.), Some(4.)]);
    assert_eq!(series.range(), Some((END, END + 60_000)));
    assert_eq!(
        series.nearest(0.25).unwrap().checked,
        END,
        "tie chooses earlier reading"
    );
    assert_eq!(
        series.nearest(0.51).unwrap().values[0],
        None,
        "gaps stay selectable"
    );
    assert_eq!(series.cursor_index(END + 30_000), Some(1));
    assert_eq!(series.cursor_index(END + 1), Some(1));
    assert_eq!(series.cursor_index(END - 1), Some(0));
    // A refresh after the clock moved back no longer contains that timestamp.
    series.append(END + 5_000, [Some(2.), None]);
    assert_eq!(series.cursor_index(END + 60_000), Some(0));
}

#[test]
fn keyboard_and_slider_steps_include_missing_samples_and_clamp_at_both_ends() {
    use gpui_pods::trends::CursorMove::*;
    let mut series = Series::<2>::default();
    assert_eq!(series.move_cursor(None, Next), None);
    series.append(END, [Some(1.), None]);
    series.append(END + 1, [None; 2]);
    series.append(END + 2, [Some(2.), None]);
    assert_eq!(series.move_cursor(None, Previous), Some(END + 1));
    assert_eq!(series.move_cursor(Some(END + 1), Next), Some(END + 2));
    assert_eq!(series.move_cursor(Some(END), Previous), Some(END));
    assert_eq!(series.move_cursor(None, Next), Some(END + 2));
    assert_eq!(series.move_cursor(None, Select(1)), Some(END + 1));
    assert_eq!(series.move_cursor(None, Select(usize::MAX)), Some(END + 2));
}

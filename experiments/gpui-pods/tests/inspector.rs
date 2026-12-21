use gpui_pods::{
    fixture::{NOW, pod},
    inspector::Inspector,
    metrics::Sample,
};
use kubecmdr_model::resource_row;
#[test]
fn stale_snapshot() {
    let a = pod(0, 0);
    let mut panel = Inspector::new(&a, 10);
    panel.refresh(Err("Unavailable".into()), 20);
    assert_eq!(panel.time, 10);
    assert!(panel.error.is_some());
    panel.refresh(Ok(&pod(1, 1)), 25);
    assert_eq!(panel.pod, a);
    panel.refresh(Ok(&pod(0, 1)), 30);
    assert!(panel.error.is_none());
    assert_eq!(panel.time, 30);
    assert_ne!(panel.pod, a);
}
#[test]
fn late_sample() {
    let row = resource_row(&pod(0, 0), Some(NOW)).into();
    let mut sample = Sample::fixture(&row, 4, 0).unwrap();
    assert_eq!(sample.usage(&row, 4, 0).0, Some(0));
    assert_eq!(sample.usage(&row, 3, 0).0, None);
    assert_eq!(sample.usage(&row, 4, 121).0, None);
    sample.time = 65;
    assert_eq!(sample.usage(&row, 4, 0).0, None);
    sample.time = 0;
    sample.uid = "wrong";
    assert_eq!(sample.usage(&row, 4, 0).0, None);
}
#[test]
fn missing_container() {
    let row = resource_row(&pod(1, 0), Some(NOW)).into();
    let mut sample = Sample::fixture(&row, 2, 1).unwrap();
    assert_eq!(sample.usage(&row, 2, 15).0, Some(44));
    sample.containers.pop();
    assert_eq!(sample.usage(&row, 2, 15).0, None);
}

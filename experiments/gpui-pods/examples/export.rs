//! Emit one matching input for the isolated React harness.
use gpui_pods::{
    fixture::{Feed, NOW},
    metrics::Sample,
};
use kubecmdr_model::{Change, resource_row};
use serde_json::json;
fn main() {
    let count = std::env::args().nth(1).unwrap().parse().unwrap();
    assert!([1000, 10000, 50000, 100000].contains(&count));
    let mut feed = Feed::new(count);
    let Change::Snapshot { objects, .. } = feed.snapshot() else {
        unreachable!()
    };
    let samples = objects
        .iter()
        .filter_map(|obj| {
            let row = resource_row(obj, Some(NOW)).into();
            let s = Sample::fixture(&row, 1, 0)?;
            let containers=s.containers.iter().map(|(name,cpu,memory)|{
            json!({"name":name,"cpu":*cpu as f64/1000.,"memory":*memory as f64/1024.})
        }).collect::<Vec<_>>();
            Some(json!({
                "uid":s.uid, "name":s.name, "namespace":s.namespace,
                "timestamp":NOW, "containers":containers
            }))
        })
        .collect::<Vec<_>>();
    let changes = (0..120)
        .map(|_| {
            let Change::Upsert { object, .. } = feed.replay_change() else {
                unreachable!()
            };
            object
        })
        .collect::<Vec<_>>();
    serde_json::to_writer(
        std::io::BufWriter::new(std::io::stdout().lock()),
        &(objects, samples, changes, NOW),
    )
    .unwrap();
}

use kubecmdr_model::allocation::{pod_allocation, quantity};
use serde_json::json;

#[test]
fn pod_overrides_and_overhead_are_applied_once() {
    let a = pod_allocation(&json!({
        "resources":{"requests":{"cpu":"1.5"},"limits":{"memory":"1Gi"}},
        "containers":[{"resources":{"requests":{"memory":"32Mi"},"limits":{"cpu":"500m"}}}],
        "overhead":{"cpu":"30m","memory":"8Mi"}
    }));
    assert_eq!(a.cpu.requested, Some(1.53));
    assert_eq!(a.cpu.limit, Some(0.53));
    assert_eq!(a.memory.requested, Some(40. * 1048576.));
    assert_eq!(a.memory.limit, Some(1032. * 1048576.));
}

#[test]
fn peak_init_stage_includes_persistent_sidecars_and_unknown_limits_stay_partial() {
    let a = pod_allocation(&json!({
        "initContainers":[
            {"restartPolicy":"Always","resources":{"requests":{"cpu":"250m"},"limits":{"cpu":"1"}}},
            {"resources":{"requests":{"cpu":"2"}}},
            {"restartPolicy":"Always","resources":{"requests":{"cpu":"250m"},"limits":{"cpu":"500m"}}}
        ],
        "containers":[{"resources":{"requests":{"cpu":"1"},"limits":{"cpu":"1"}}}]
    }));
    assert_eq!(a.cpu.requested, Some(2.25));
    assert_eq!(a.cpu.limit, Some(2.5));
    assert!(a.cpu.missing);
    assert_eq!(a.cpu.complete_limit(), None);
    assert_eq!(a.memory.requested, Some(0.));
    assert_eq!(a.memory.limit, None);
}

#[test]
fn invalid_requests_are_independent_and_zero_limits_exclude_overhead() {
    let a = pod_allocation(&json!({
        "containers":[{"resources":{"requests":{"cpu":"bogus"},"limits":{"cpu":"0"}}}],
        "overhead":{"cpu":"500m","memory":"4Mi"}
    }));
    assert_eq!(a.cpu.requested, None);
    assert_eq!(a.cpu.complete_limit(), Some(0.));
    assert_eq!(a.memory.requested, Some(4. * 1048576.));
    assert_eq!(quantity(&json!("2e-3")), Some(0.002));
    assert_eq!(quantity(&json!("-1")), None);
}

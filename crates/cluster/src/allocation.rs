use kubecmdr_core::{Allocation, NodeAllocation};
use kubecmdr_model::allocation::{pod_allocation, ResourceAllocation, GIB};
use serde_json::Value;
use std::collections::BTreeMap;

pub(crate) fn add_pod(nodes: &mut BTreeMap<String, NodeAllocation>, pod: &Value) {
    let spec = &pod["spec"];
    let Some(name) = spec["nodeName"].as_str().filter(|n| !n.is_empty()) else {
        return;
    };
    if matches!(
        pod["status"]["phase"].as_str(),
        Some("Succeeded" | "Failed")
    ) {
        return;
    }
    let node = nodes.entry(name.to_owned()).or_default();
    let values = pod_allocation(spec);
    add_resource(&mut node.cpu, values.cpu, 1.0);
    add_resource(&mut node.memory, values.memory, GIB);
}

fn add_resource(total: &mut Allocation, values: ResourceAllocation, unit: f64) {
    total.requested = total
        .requested
        .zip(values.requested)
        .map(|(sum, amount)| sum + amount / unit);
    total.missing_limits += u32::from(values.missing);
    total.invalid_limit |= values.invalid_limit;
    if total.invalid_limit {
        total.limit = None;
    } else if let Some(amount) = values.limit {
        total.limit = Some(total.limit.unwrap_or_default() + amount / unit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn effective_peak_and_coverage() {
        let mut nodes = BTreeMap::new();
        let mut pod = json!({"spec":{
            "nodeName":"n",
            "initContainers":[
                {"restartPolicy":"Always","resources":{"requests":{"cpu":"250m"}}},
                {"resources":{"requests":{"cpu":"1"}}}
            ],
            "containers":[{"resources":{"requests":{"cpu":"500m","memory":"512Mi"},"limits":{"cpu":"2"}}}],
            "overhead":{"cpu":"50m"}
        }});
        add_pod(&mut nodes, &pod);
        assert_eq!(nodes["n"].cpu.requested, Some(1.3));
        assert_eq!(nodes["n"].memory.requested, Some(0.5));
        assert_eq!(nodes["n"].cpu.missing_limits, 1);
        assert_eq!(nodes["n"].cpu.limit, Some(2.05));
        pod["spec"]["resources"]["limits"]["cpu"] = json!("3");
        nodes.clear();
        add_pod(&mut nodes, &pod);
        assert_eq!(nodes["n"].cpu.missing_limits, 0);
        assert_eq!(nodes["n"].cpu.limit, Some(3.05));
        assert_eq!(nodes["n"].memory.missing_limits, 1);
    }

    #[test]
    fn concurrent_sidecars_and_apps_keep_partial_subtotals() {
        let mut nodes = BTreeMap::new();
        let pod = json!({"spec":{
            "nodeName":"n",
            "initContainers":[
                {"restartPolicy":"Always","resources":{"limits":{"cpu":"1"}}},
                {"restartPolicy":"Always","resources":{"limits":{"cpu":"2"}}}
            ],
            "containers":[{"resources":{"limits":{"cpu":"500m"}}},{},{}],
            "resources":{"requests":{"memory":"1Gi"}},
            "overhead":{"memory":"256Mi"}
        }});
        add_pod(&mut nodes, &pod);
        add_pod(&mut nodes, &pod);
        let node = &nodes["n"];
        assert_eq!(node.cpu.limit, Some(7.0));
        assert_eq!(node.cpu.requested, Some(0.0));
        assert_eq!(node.cpu.missing_limits, 2);
        assert_eq!(node.memory.requested, Some(2.5));
        assert_eq!(node.memory.limit, None);
        assert!(!node.memory.invalid_limit);
        assert_eq!(node.memory.missing_limits, 2);
    }

    #[test]
    fn invalid_quantities_remain_isolated_after_later_valid_pods() {
        for field in ["requests", "limits"] {
            let mut nodes = BTreeMap::new();
            let mut pod = json!({"spec":{"nodeName":"n","containers":[{"resources":{
                "requests":{"cpu":"1","memory":"512Mi"}, "limits":{"cpu":"2","memory":"1Gi"}
            }}]}});
            let valid = pod.clone();
            pod["spec"]["containers"][0]["resources"][field]["cpu"] = json!("broken");
            add_pod(&mut nodes, &pod);
            add_pod(&mut nodes, &valid);
            let node = &nodes["n"];
            assert_eq!(node.cpu.requested, (field != "requests").then_some(2.0));
            assert_eq!(node.cpu.limit, (field != "limits").then_some(4.0));
            assert_eq!(node.cpu.invalid_limit, field == "limits");
            assert_eq!(node.memory.requested, Some(1.0));
            assert_eq!(node.memory.limit, Some(2.0));
        }
    }

    #[test]
    fn invalid_pod_limit_does_not_cover_missing_container_limits() {
        let mut nodes = BTreeMap::new();
        let pod = json!({"spec":{
            "nodeName":"n", "containers":[{}],
            "resources":{"limits":{"cpu":"invalid","memory":"0"}},
            "overhead":{"memory":"128Mi"}
        }});
        add_pod(&mut nodes, &pod);
        assert!(nodes["n"].cpu.invalid_limit);
        assert_eq!(nodes["n"].cpu.missing_limits, 1);
        assert_eq!(nodes["n"].memory.limit, Some(0.0));
    }

    #[test]
    fn only_assigned_nonterminal_pods_including_deleting() {
        let mut nodes = BTreeMap::new();
        let mut pod = json!({"metadata":{"deletionTimestamp":"2026-01-01T00:00:00Z"},
            "spec":{"containers":[{}]},"status":{"phase":"Running"}});
        add_pod(&mut nodes, &pod);
        pod["spec"]["nodeName"] = json!("");
        add_pod(&mut nodes, &pod);
        pod["spec"]["nodeName"] = json!("n");
        add_pod(&mut nodes, &pod);
        for phase in ["Failed", "Succeeded"] {
            pod["status"]["phase"] = json!(phase);
            add_pod(&mut nodes, &pod);
        }
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes["n"].cpu.missing_limits, 1);
    }
}

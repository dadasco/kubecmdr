use super::{Page, Section, list, text};
use crate::pod_containers::items;
use serde_json::Value;

fn ips(status: &Value, plural: &str, single: &str) -> String {
    let ips = list(&status[plural])
        .iter()
        .map(|addr| text(&addr["ip"]))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    if ips.is_empty() {
        text(&status[single]).into()
    } else {
        ips
    }
}
fn binding(port: &Value) -> String {
    let mut parts = Vec::new();
    if let Some(name) = port["name"].as_str().filter(|s| !s.is_empty()) {
        parts.push(name.to_owned());
    }
    let container = port["containerPort"]
        .as_u64()
        .map_or_else(|| "—".into(), |n| n.to_string());
    let protocol = port["protocol"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("TCP");
    parts.push(format!("{container}/{protocol}"));
    if let Some(host) = port["hostPort"].as_u64().filter(|p| *p > 0) {
        let ip = port["hostIP"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("*");
        parts.push(format!("on {ip}:{host}"));
    }
    parts.join(" · ")
}

impl Page {
    pub fn networking(pod: &Value) -> Self {
        let spec = &pod["spec"];
        let status = &pod["status"];
        let mut addresses = Section::new("Addresses");
        addresses.push("Pod IPs", ips(status, "podIPs", "podIP"));
        addresses.push("Host IPs", ips(status, "hostIPs", "hostIP"));
        addresses.push(
            "Host network",
            spec["hostNetwork"]
                .as_bool()
                .unwrap_or_default()
                .to_string(),
        );
        addresses.select(
            spec,
            &[
                ("hostname", "Hostname"),
                ("subdomain", "Subdomain"),
                ("hostAliases", "Host aliases"),
                ("dnsPolicy", "DNS policy"),
                ("dnsConfig", "DNS configuration"),
            ],
        );
        let mut ports = Section::new("Container ports");
        for c in items(pod) {
            for port in list(&c.spec["ports"]) {
                ports.push(c.name, binding(port));
            }
        }
        Self {
            sections: vec![addresses, ports],
            ..Self::default()
        }
    }
    pub fn scheduling(pod: &Value) -> Self {
        let spec = &pod["spec"];
        let mut placement = Section::new("Placement");
        placement.select(
            spec,
            &[
                ("nodeName", "Node"),
                ("schedulerName", "Scheduler"),
                ("priorityClassName", "Priority class"),
                ("priority", "Priority"),
                ("preemptionPolicy", "Preemption"),
                ("runtimeClassName", "Runtime class"),
                ("nodeSelector", "Node selector"),
                ("schedulingGates", "Gates"),
            ],
        );
        let mut rules = Section::new("Scheduling constraints");
        rules.select(
            spec,
            &[
                ("tolerations", "Tolerations"),
                ("topologySpreadConstraints", "Topology spread"),
            ],
        );
        for (key, label) in [
            ("nodeAffinity", "Node affinity"),
            ("podAffinity", "Pod affinity"),
            ("podAntiAffinity", "Pod anti-affinity"),
        ] {
            let value = &spec["affinity"][key];
            rules.add(
                &format!("Required · {label}"),
                &value["requiredDuringSchedulingIgnoredDuringExecution"],
            );
            rules.add(
                &format!("Preferred · {label}"),
                &value["preferredDuringSchedulingIgnoredDuringExecution"],
            );
        }
        Self {
            sections: vec![placement, rules],
            ..Self::default()
        }
    }
}

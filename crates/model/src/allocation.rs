//! Effective CPU (cores) and memory (bytes) for one Pod, shared by
//! cluster summaries and workload tables.
use serde_json::Value;

pub const GIB: f64 = 1073741824.;

pub fn quantity(value: &Value) -> Option<f64> {
    let text = value.as_str()?;
    let (number, scale) = match text.find(|c: char| c.is_ascii_alphabetic()) {
        None => (text, 1.),
        Some(i) => {
            let (number, suffix) = text.split_at(i);
            let scale = match suffix {
                "n" => 1e-9,
                "u" => 1e-6,
                "m" => 1e-3,
                "k" => 1e3,
                "M" => 1e6,
                "G" => 1e9,
                "T" => 1e12,
                "P" => 1e15,
                "E" => 1e18,
                "Ki" => 1024.,
                "Mi" => 1024. * 1024.,
                "Gi" => GIB,
                "Ti" => GIB * 1024.,
                "Pi" => GIB * 1024. * 1024.,
                "Ei" => GIB * GIB,
                _ if suffix.starts_with(['e', 'E']) => 10f64.powi(suffix[1..].parse().ok()?),
                _ => return None,
            };
            (number, scale)
        }
    };
    let n = number.parse::<f64>().ok()? * scale;
    (0.0..=i64::MAX as f64).contains(&n).then_some(n)
}

pub struct PodAllocation {
    pub cpu: ResourceAllocation,
    pub memory: ResourceAllocation,
}

pub struct ResourceAllocation {
    pub requested: Option<f64>,
    /// Sum of configured limits, possibly partial. Node summaries expose
    /// coverage, whereas workload rows require every container to have a limit.
    pub limit: Option<f64>,
    pub missing: bool,
    pub invalid_limit: bool,
}

impl ResourceAllocation {
    pub fn complete_limit(&self) -> Option<f64> {
        self.limit.filter(|_| !self.missing && !self.invalid_limit)
    }
}

pub fn pod_allocation(spec: &Value) -> PodAllocation {
    PodAllocation {
        cpu: resource_allocation(spec, "cpu"),
        memory: resource_allocation(spec, "memory"),
    }
}

fn resource_allocation(spec: &Value, resource: &str) -> ResourceAllocation {
    let overhead = spec["overhead"].get(resource).map_or(Some(0.), quantity);
    let request = effective(spec, "requests", resource);
    let limit = effective(spec, "limits", resource);
    let configured = limit
        .configured
        .then_some(limit.amount)
        .flatten()
        .and_then(|amount| {
            let extra = if amount > 0. { overhead? } else { 0. };
            Some(amount + extra)
        });
    ResourceAllocation {
        requested: request
            .amount
            .zip(overhead)
            .map(|(amount, extra)| amount + extra),
        limit: configured,
        missing: limit.missing,
        invalid_limit: limit.configured && configured.is_none(),
    }
}

struct Effective {
    amount: Option<f64>,
    configured: bool,
    missing: bool,
}

fn effective(spec: &Value, field: &str, resource: &str) -> Effective {
    let pod_value = spec["resources"][field].get(resource);
    if let Some(amount) = pod_value.and_then(quantity) {
        return Effective {
            amount: Some(amount),
            configured: true,
            missing: false,
        };
    }

    // A malformed override invalidates the amount but cannot establish coverage.
    let mut configured = pod_value.is_some();
    let mut missing = false;
    let mut valid = pod_value.is_none();
    let mut read = |container: &Value| {
        let Some(value) = container["resources"][field].get(resource) else {
            missing = true;
            return 0.0;
        };
        configured = true;
        quantity(value).unwrap_or_else(|| {
            valid = false;
            0.0
        })
    };

    let mut peak: f64 = 0.0;
    let mut sidecars = 0.0;
    for init in spec["initContainers"].as_array().into_iter().flatten() {
        let stage = sidecars + read(init);
        peak = peak.max(stage);
        if init["restartPolicy"] == "Always" {
            sidecars = stage;
        }
    }
    let apps: f64 = spec["containers"]
        .as_array()
        .into_iter()
        .flatten()
        .map(read)
        .sum();
    Effective {
        amount: valid.then_some(peak.max(sidecars + apps)),
        configured,
        missing,
    }
}

//! Deterministic and network-free. Both platforms use the same event generator.
use kubecmdr_model::Change;
use serde_json::{Value, json};

pub const NOW: &str = "2026-12-19T12:00:00Z";
pub fn namespace(i: usize) -> String {
    format!("team-{:02}", i % 50)
}
pub fn pod(i: usize, revision: usize) -> Value {
    let pending = (i + revision) % 13 == 2;
    let failing = (i + revision) % 19 == 5 && !pending;
    let names = ["api", "proxy", "collector"];
    let containers: Vec<_> = (0..1 + i % 3)
        .map(|k| {
            json!({
                "name": names[k],
                "image": format!("example.invalid/{}:v1", names[k]),
                "ports": [{"containerPort": ([8080,9090,4317][k])}]
            })
        })
        .collect();
    let statuses: Vec<_> = containers
        .iter()
        .enumerate()
        .map(|(k, c)| {
            let ready = !(pending || failing && k == 0);
            let state = if ready {
                json!({"running": {}})
            } else {
                let reason = if pending {
                    "ContainerCreating"
                } else {
                    "CrashLoopBackOff"
                };
                json!({"waiting": {"reason": reason}})
            };
            json!({
                "name": c["name"], "ready": ready, "state": state,
                "restartCount": if k==0 { (i + revision) % 5 } else { 0 }
            })
        })
        .collect();
    json!({
        "apiVersion": "v1", "kind": "Pod",
        "metadata": {
            "uid": format!("fixture-{i}"), "name": format!("api-{i:06}"),
            "namespace": namespace(i), "resourceVersion": revision.to_string(),
            "creationTimestamp": format!("2026-12-{:02}T{:02}:{:02}:00Z", 19-i%18, 10-i%10, i%60),
            "labels": {"app":"api", "tier":"backend", "zone": format!("zone-{}",i%3)},
            "ownerReferences": [{"controller":true,"kind":"ReplicaSet","name":format!("api-{:03}",i%125)}]
        },
        "spec": {
            "nodeName": format!("worker-{:02}",i%32), "containers": containers,
            "serviceAccountName":"default", "restartPolicy":"Always", "dnsPolicy":"ClusterFirst",
            "volumes":[{"name":"scratch","emptyDir":{}}]
        },
        "status": {
            "phase": if pending {"Pending"} else {"Running"},
            "podIP": format!("192.0.2.{}",i%254+1), "containerStatuses": statuses
        }
    })
}

pub struct Feed {
    pub generation: u64,
    pub count: usize,
    pub sequence: u64,
    replacement: Option<usize>,
}
impl Feed {
    pub fn new(count: usize) -> Self {
        Self {
            count,
            generation: 1,
            sequence: 0,
            replacement: None,
        }
    }
    pub fn switch_context(&mut self) {
        self.replacement = None;
    }
    fn object(&self, i: usize, revision: usize) -> Value {
        let mut value = pod(i, revision);
        if self.replacement == Some(i) {
            value["metadata"]["uid"] = format!("fixture-{i}-replacement").into()
        }
        value
    }
    pub fn replace(&mut self, i: usize) -> Change {
        self.replacement = Some(i);
        self.upsert(i)
    }
    // End the 120-frame trial with a visible Running → ContainerCreating change.
    pub fn replay_change(&mut self) -> Change {
        assert!(self.count >= 1000);
        if self.sequence == 120 {
            self.upsert(181)
        } else {
            self.next_change().unwrap()
        }
    }

    pub fn snapshot(&mut self) -> Change {
        self.sequence += 1;
        Change::Snapshot {
            generation: self.generation,
            resource_version: self.sequence.to_string(),
            objects: (0..self.count).map(|i| self.object(i, 0)).collect(),
        }
    }
    pub fn next_change(&mut self) -> Option<Change> {
        if self.count == 0 {
            return None;
        }
        let i = ((self.sequence - 1) * 7919 % self.count as u64) as usize;
        Some(self.upsert(i))
    }
    fn upsert(&mut self, i: usize) -> Change {
        self.sequence += 1;
        Change::Upsert {
            generation: self.generation,
            resource_version: self.sequence.to_string(),
            object: self.object(i, self.sequence as usize - 1),
        }
    }
}

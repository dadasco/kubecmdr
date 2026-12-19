//! Volume binding checks and authorization shared by both GPUI targets.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub cluster: String,
    pub namespace: String,
    pub claim: String,
    pub can_extend: bool,
    pub temporary_claim: bool,
}
impl Info {
    pub fn warning(&self, cleanup: Option<&Value>) -> Option<String> {
        let pending = cleanup.filter(|v| v["type"] == "pending");
        if cleanup.is_some_and(|v| v["type"] == "released")
            || (pending.is_none() && !self.temporary_claim)
        {
            return None;
        }
        let ns = pending
            .and_then(|v| v["namespace"].as_str())
            .unwrap_or(&self.namespace);
        let name = pending
            .and_then(|v| v["name"].as_str())
            .unwrap_or(&self.claim);
        let target = format!("{} · {ns}/{name}", self.cluster);
        Some(if self.temporary_claim {
            let status = if pending.is_some() {
                "Cleanup pending"
            } else {
                "Cleanup could not be confirmed"
            };
            format!(
                "{status}. Check both the Job and PVC named {target}. Verify the PV still uses Retain before removing the PVC."
            )
        } else {
            format!("Cleanup pending for Job {target}. Volume release may be delayed.")
        })
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    offer: String,
    #[serde(flatten)]
    pub info: Info,
    claim_uid: String,
    pub pv: String,
    pv_uid: String,
    pub mode: String,
    pub consumers: Vec<String>,
    pub image: String,
    pub hosted: bool,
}
pub struct Binding {
    pub info: Info,
    claim_uid: String,
    pv: String,
    pv_uid: String,
}
impl Binding {
    pub fn matches(&self, object: &Value) -> bool {
        if object["namespace"].is_null() {
            object["name"] == self.pv && object["uid"] == self.pv_uid
        } else {
            !self.claim_uid.is_empty()
                && object["name"] == self.info.claim
                && object["namespace"] == self.info.namespace
                && object["uid"] == self.claim_uid
        }
    }
}
impl Offer {
    pub fn binding(&self) -> Binding {
        Binding {
            info: self.info.clone(),
            claim_uid: self.claim_uid.clone(),
            pv: self.pv.clone(),
            pv_uid: self.pv_uid.clone(),
        }
    }
    pub fn valid(&self, object: &Value, hosted: bool, namespace: Option<&str>) -> bool {
        self.hosted == hosted
            && !(hosted && self.info.temporary_claim)
            && ![
                &self.offer,
                &self.pv,
                &self.pv_uid,
                &self.info.namespace,
                &self.info.claim,
                &self.info.cluster,
                &self.mode,
                &self.image,
            ]
            .iter()
            .any(|s| s.is_empty())
            && (if self.info.temporary_claim {
                object["namespace"].is_null()
            } else {
                !self.claim_uid.is_empty()
            })
            && namespace.is_none_or(|ns| self.info.temporary_claim && self.info.namespace == ns)
            && self.binding().matches(object)
    }
    pub fn start(&self, trusted: bool, rebind: bool) -> Option<Value> {
        if (!self.hosted && !trusted) || (self.info.temporary_claim && (self.hosted || !rebind)) {
            return None;
        }
        let mut cmd = json!({"type":"startVolume","offer":self.offer,"trusted":trusted});
        if self.info.temporary_claim {
            cmd["confirmRebind"] = true.into()
        }
        Some(cmd)
    }
}
#[derive(Deserialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Starting,
    Scheduling,
    Mounting,
    Ready,
    Ending,
    Ended,
}
#[derive(Deserialize)]
pub struct Status {
    pub phase: Phase,
    pub remaining: u32,
    pub reason: Option<String>,
    pub cleanup: Option<Value>,
}

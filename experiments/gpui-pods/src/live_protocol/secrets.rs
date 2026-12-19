//! Build one key request from the selected core Secret. The host checks access.
//! Revealed text never enters the inventory or the general inspector snapshot.
use super::{Value, json, subscription};
use crate::inventory::Inventory;
use std::time::Duration;

pub const LIFETIME: Duration = Duration::from_secs(30);

pub struct Target {
    object: Value,
    version: String,
    scope: Vec<String>,
}

impl Target {
    pub fn selected(inv: &Inventory, connection: &str, generation: u64) -> Option<Self> {
        let summary = inv.secret_summary()?;
        let row = &inv.entry(inv.selected()?).row;
        let namespace = row.namespace.as_deref()?;
        if connection.is_empty()
            || row.uid.is_empty()
            || namespace.is_empty()
            || row.name.is_empty()
            || summary.resource_version.is_empty()
            || (!inv.scope().is_empty() && !inv.scope().iter().any(|s| s == namespace))
        {
            return None;
        }
        let mut request = subscription(connection, inv.kind.as_ref()?, inv.scope(), generation);
        Some(Self {
            object: json!({"view":request["view"].take(),"uid":row.uid,"name":row.name,"namespace":namespace}),
            version: summary.resource_version.clone(),
            scope: inv.scope().to_vec(),
        })
    }

    pub fn matches(&self, inv: &Inventory, connection: &str, generation: u64) -> bool {
        let Some(summary) = inv.secret_summary() else {
            return false;
        };
        let row = &inv.entry(inv.selected().unwrap()).row;
        let view = &self.object["view"];
        view["connection"] == connection
            && view["generation"] == generation
            && inv.scope() == self.scope
            && inv.kind.as_ref().is_some_and(|k| k.id == view["resource"])
            && self.object["uid"] == row.uid
            && self.object["name"] == row.name
            && self.object["namespace"].as_str() == row.namespace.as_deref()
            && self.version == summary.resource_version
    }

    pub fn request(
        &self,
        inv: &Inventory,
        connection: &str,
        generation: u64,
        index: usize,
    ) -> Option<Value> {
        if !self.matches(inv, connection, generation) {
            return None;
        }
        let key = inv
            .secret_summary()?
            .keys
            .get(index)
            .filter(|k| !k.is_empty())?;
        Some(
            json!({"type":"revealSecret","object":self.object,"key":key,"resourceVersion":self.version}),
        )
    }
}

// Intentionally neither Debug nor Serialize.
pub struct ValueText {
    pub text: String,
    pub binary: bool,
}
impl ValueText {
    pub fn parse(mut reply: Value, elapsed: Duration) -> Option<Self> {
        if elapsed >= LIFETIME || reply["type"] != "secretValue" {
            return None;
        }
        let binary = match reply["encoding"].as_str()? {
            "utf8" => false,
            "base64" => true,
            _ => return None,
        };
        let Value::String(text) = reply.get_mut("value")?.take() else {
            return None;
        };
        Some(Self { text, binary })
    }
}

//! Only expose known public fields, even when a volume driver sends extra data.
use super::{Page, Section, list, text};
use crate::pod_containers::items;
use serde_json::{Value, json};
use std::collections::HashMap;

fn fields(source: &Value, keys: &[&str]) -> Value {
    let mut out = json!({});
    for &key in keys {
        let v = &source[key];
        if v.is_boolean() || v.is_string() || v.is_number() {
            out[key] = v.clone();
        }
    }
    out
}
fn reference(v: &Value) -> Value {
    let mut out = fields(v, &["name", "secretName", "optional", "defaultMode"]);
    out["items"] = Value::Array(
        list(&v["items"])
            .iter()
            .map(|v| fields(v, &["key", "path", "mode"]))
            .collect(),
    );
    out
}
fn downward(v: &Value) -> Value {
    let mut out = fields(v, &["defaultMode"]);
    out["items"] = Value::Array(
        list(&v["items"])
            .iter()
            .map(|item| {
                let mut result = fields(item, &["path", "mode"]);
                if item["fieldRef"].is_object() {
                    result["fieldRef"] = fields(&item["fieldRef"], &["fieldPath", "apiVersion"]);
                }
                if item["resourceFieldRef"].is_object() {
                    result["resourceFieldRef"] = fields(
                        &item["resourceFieldRef"],
                        &["containerName", "resource", "divisor"],
                    );
                }
                result
            })
            .collect(),
    );
    out
}
fn projection(v: &Value) -> Value {
    let mut out = json!({});
    for (key, value) in v.as_object().into_iter().flatten() {
        out[key] = match key.as_str() {
            "secret" | "configMap" => reference(value),
            "downwardAPI" => downward(value),
            "serviceAccountToken" => fields(value, &["audience", "expirationSeconds", "path"]),
            "clusterTrustBundle" => fields(value, &["signerName", "name", "optional", "path"]),
            "podCertificate" => fields(
                value,
                &[
                    "signerName",
                    "keyType",
                    "maxExpirationSeconds",
                    "credentialBundlePath",
                    "keyPath",
                    "certificateChainPath",
                ],
            ),
            _ => Value::String("Details hidden".into()),
        };
    }
    out
}
fn source(kind: &str, v: &Value) -> Value {
    match kind {
        "secret" | "configMap" => reference(v),
        "downwardAPI" => downward(v),
        "projected" => {
            let mut out = fields(v, &["defaultMode"]);
            out["sources"] = Value::Array(list(&v["sources"]).iter().map(projection).collect());
            out
        }
        "csi" => {
            let mut out = fields(v, &["driver", "readOnly", "fsType"]);
            if v["nodePublishSecretRef"].is_object() {
                out["nodePublishSecretRef"] = fields(&v["nodePublishSecretRef"], &["name"]);
            }
            out
        }
        "emptyDir" => fields(v, &["medium", "sizeLimit"]),
        "persistentVolumeClaim" => fields(v, &["claimName", "readOnly"]),
        "hostPath" => fields(v, &["path", "type"]),
        "nfs" => fields(v, &["server", "path", "readOnly"]),
        "image" => fields(v, &["reference", "pullPolicy"]),
        _ => Value::String("Details hidden".into()),
    }
}
impl Page {
    pub fn storage(pod: &Value) -> Self {
        // Resolve each attachment once instead of rescanning every container
        // for each volume. Include init sidecars, ephemeral containers and devices.
        let mut mounts: HashMap<&str, Vec<(String, String)>> = HashMap::new();
        for c in items(pod) {
            for attachment in list(&c.spec["volumeMounts"])
                .iter()
                .chain(list(&c.spec["volumeDevices"]))
            {
                let Some(name) = attachment["name"].as_str().filter(|s| !s.is_empty()) else {
                    continue;
                };
                let data = fields(
                    attachment,
                    &[
                        "name",
                        "mountPath",
                        "devicePath",
                        "readOnly",
                        "recursiveReadOnly",
                        "subPath",
                        "subPathExpr",
                        "mountPropagation",
                    ],
                );
                mounts.entry(name).or_default().push((
                    c.name.into(),
                    serde_json::to_string_pretty(&data).unwrap_or_default(),
                ));
            }
        }
        let mut page = Self::default();
        for volume in list(&pod["spec"]["volumes"]) {
            let name = text(&volume["name"]);
            let mut section = Section::new(name);
            for (key, v) in volume.as_object().into_iter().flatten() {
                if key != "name" {
                    section.add(key, &source(key, v));
                }
            }
            section.mounts = Some(mounts.remove(name).unwrap_or_default());
            page.sections.push(section);
        }
        page
    }
}

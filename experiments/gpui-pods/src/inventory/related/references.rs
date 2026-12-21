//! Mirror podReferences.ts. Only names from typed Pod reference fields are
//! retained. Never inspect literal environment values or request Secret data.
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reference {
    ConfigMap,
    Secret,
}

fn items(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

impl Reference {
    pub(super) fn names(self, spec: &Value) -> Option<Box<[Box<str>]>> {
        let mut names = vec![];
        let mut add = |value: &Value| {
            if let Some(name) = value.as_str().filter(|n| !n.is_empty()) {
                names.push(Box::<str>::from(name));
            }
        };
        let (key, source, projected) = match self {
            Self::ConfigMap => ("configMapKeyRef", "configMapRef", "configMap"),
            Self::Secret => ("secretKeyRef", "secretRef", "secret"),
        };
        for field in ["containers", "initContainers", "ephemeralContainers"] {
            for container in items(&spec[field]) {
                for env in items(&container["env"]) {
                    add(&env["valueFrom"][key]["name"]);
                }
                for env in items(&container["envFrom"]) {
                    add(&env[source]["name"]);
                }
            }
        }
        if self == Self::Secret {
            for auth in items(&spec["imagePullSecrets"]) {
                add(&auth["name"]);
            }
        }
        for volume in items(&spec["volumes"]) {
            for source in items(&volume["projected"]["sources"]) {
                add(&source[projected]["name"]);
            }
            if self == Self::ConfigMap {
                add(&volume["configMap"]["name"]);
                continue;
            }
            add(&volume["secret"]["secretName"]);
            add(&volume["azureFile"]["secretName"]);
            add(&volume["csi"]["nodePublishSecretRef"]["name"]);
            for driver in [
                "cephfs",
                "cinder",
                "flexVolume",
                "iscsi",
                "rbd",
                "scaleIO",
                "storageos",
            ] {
                add(&volume[driver]["secretRef"]["name"]);
            }
        }
        names.sort_unstable();
        names.dedup();
        (!names.is_empty()).then(|| names.into_boxed_slice())
    }
}

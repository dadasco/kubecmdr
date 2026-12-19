//! Binding checks and a read-only, lazy directory tree shared by both GPUI targets.
use crate::files::{self, Listing, Visible};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::rc::Rc;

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

pub struct Folder {
    expanded: bool,
    pub listing: Listing,
    pub visible: Visible,
}
pub struct Row {
    pub parent: Rc<str>,
    pub index: Option<usize>,
    pub depth: usize,
}
#[derive(Default)]
pub struct Tree {
    folders: HashMap<Rc<str>, Folder>,
    pub rows: Vec<Row>,
    pub hidden: bool,
}
impl Tree {
    pub fn list(&self, path: &str) -> Option<&Folder> {
        self.folders.get(path)
    }
    pub fn insert(&mut self, path: &str, value: Value) -> bool {
        let Some(listing) = Listing::parse(value) else {
            return false;
        };
        self.remove(path);
        let visible = listing.visible(self.hidden);
        self.folders.insert(
            path.into(),
            Folder {
                expanded: true,
                listing,
                visible,
            },
        );
        self.rebuild();
        true
    }
    pub fn open(&self, path: &str) -> bool {
        self.list(path).is_some_and(|f| f.expanded)
    }
    pub fn toggle(&mut self, path: &str) {
        if let Some(folder) = self.folders.get_mut(path) {
            folder.expanded = !folder.expanded;
            self.rebuild()
        }
    }
    pub fn reveal(&mut self, path: &str) {
        let mut current = path;
        let mut changed = false;
        loop {
            if let Some(folder) = self.folders.get_mut(current)
                && !folder.expanded
            {
                folder.expanded = true;
                changed = true;
            }
            if current == "/" {
                break;
            }
            let Some((parent, _)) = current.rsplit_once('/') else {
                break;
            };
            current = if parent.is_empty() { "/" } else { parent };
        }
        if changed {
            self.rebuild()
        }
    }
    pub fn invalidate(&mut self, path: &str) {
        self.remove(path);
        self.rebuild()
    }
    fn remove(&mut self, path: &str) {
        self.folders.retain(|p, _| {
            path != "/" && &**p != path && !p.strip_prefix(path).is_some_and(|s| s.starts_with('/'))
        })
    }
    pub fn show_hidden(&mut self, hidden: bool) {
        self.hidden = hidden;
        for f in self.folders.values_mut() {
            f.visible = f.listing.visible(hidden)
        }
        self.rebuild()
    }
    // Keep one directory path per listing, and never recurse on a storage-controlled path.
    fn rebuild(&mut self) {
        self.rows.clear();
        let mut stack = vec![Row {
            parent: "/".into(),
            index: None,
            depth: 0,
        }];
        while let Some(row) = stack.pop() {
            let path = match row.index {
                None => Some("/".to_owned()),
                Some(i) => {
                    let e = &self.folders[&row.parent].listing.entries[i];
                    (e.kind == "directory")
                        .then(|| files::child(&row.parent, &e.name))
                        .flatten()
                }
            };
            if let Some((parent, folder)) = path
                .as_deref()
                .and_then(|p| self.folders.get_key_value(p))
                .filter(|(_, f)| f.expanded)
            {
                stack.extend(folder.visible.indices.iter().rev().map(|&i| Row {
                    parent: parent.clone(),
                    index: Some(i),
                    depth: row.depth + 1,
                }));
            }
            self.rows.push(row)
        }
    }
}

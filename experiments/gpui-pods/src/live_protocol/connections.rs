//! Display metadata stays separate from the host-issued selection.
use super::{Choice, Value, json};
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Provider {
    Google,
    Adc,
    Kubeconfig,
}

#[derive(Clone)]
pub struct Entry {
    pub title: String,
    pub detail: String,
    pub choice: Choice,
}
impl Entry {
    pub fn selection(&self) -> &Value {
        &self.choice.command["selection"]
    }

    pub fn matches(&self, query: &str) -> bool {
        query.is_empty()
            || self.title.to_lowercase().contains(query)
            || self.detail.to_lowercase().contains(query)
    }
}
pub struct Source {
    pub id: String,
    pub label: String,
    pub contexts: Vec<Entry>,
}
#[derive(Default)]
pub struct Connections {
    pub providers: Vec<Provider>,
    pub sources: Vec<Source>,
    pub accounts: Vec<Entry>,
    pub saved: Vec<Entry>,
    pub adc: Option<Choice>,
    local: bool,
    forget: Option<String>,
}

fn items(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

pub fn sources(result: &Value) -> Vec<Source> {
    items(&result["sources"])
        .filter_map(|s| {
            let label = s["label"].as_str()?;
            let source = s["id"].as_str()?;
            let contexts = items(&s["contexts"])
                .filter_map(|c| {
                    let name = c["name"].as_str()?;
                    let selection = json!({"type":"local","source":source,"context":name});
                    Some(Entry {
                        title: name.into(),
                        detail: c["namespace"].as_str().unwrap_or_default().into(),
                        choice: Choice {
                            label: format!("{name} · {label}"),
                            command: json!({"type":"connect","selection":selection}),
                        },
                    })
                })
                .collect();
            Some(Source {
                id: source.into(),
                label: label.into(),
                contexts,
            })
        })
        .collect()
}

fn describe(identity: Option<&str>, selection: &Value, label: &str) -> String {
    let google = selection["type"] == "google";
    let name = if google { "cluster" } else { "context" };
    let extra = selection[name]
        .as_str()
        .filter(|n| *n != label)
        .unwrap_or_default();
    let target = if google {
        let endpoint = selection["endpoint"]
            .as_str()
            .unwrap_or_default()
            .to_uppercase();
        [
            selection["project"].as_str(),
            selection["location"].as_str(),
            Some(extra),
            Some(&endpoint),
        ]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" / ")
    } else {
        extra.to_owned()
    };
    [identity, Some(target.as_str())]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

impl Connections {
    pub fn new(caps: &Value, result: &Value, local: &Value) -> Self {
        let hosted = caps["mode"] == "hosted";
        let accounts = items(&result["accounts"])
            .filter_map(|a| {
                let label = a["label"].as_str()?;
                let account = a["id"].as_str()?;
                let detail = match a["provider"].as_str()? {
                    "google" => "Google",
                    "adc" if !hosted => "ADC",
                    _ => return None,
                };
                Some(Entry {
                    title: label.into(),
                    detail: detail.into(),
                    choice: Choice {
                        label: format!("{label} · Projects"),
                        command: json!({"type":"projects","account":account}),
                    },
                })
            })
            .collect();
        if hosted {
            return Self {
                accounts,
                ..Default::default()
            };
        }
        let providers = [
            ("google", Provider::Google),
            ("adc", Provider::Adc),
            ("kubeconfig", Provider::Kubeconfig),
        ]
        .into_iter()
        .filter_map(|(id, p)| items(&caps["providers"]).any(|v| v == id).then_some(p))
        .collect();
        let adc = local["adc"]["id"]
            .as_str()
            .zip(local["adc"]["label"].as_str())
            .map(|(id, label)| Choice {
                label: label.to_owned(),
                command: json!({"type":"activateAdc","source":id}),
            });
        let mut directory = Self {
            local: matches!(caps["mode"].as_str(), Some("desktop" | "localWeb")),
            forget: None,
            adc,
            providers,
            sources: sources(result),
            accounts,
            saved: Vec::new(),
        };
        directory.saved = items(&local["saved"])
            .filter_map(|saved| {
                let label = saved["label"].as_str()?;
                Some(directory.target(&saved["selection"], label))
            })
            .collect();
        directory
    }
    pub fn account(&self, id: &str) -> Option<&Entry> {
        self.accounts
            .iter()
            .find(|e| e.choice.command["account"] == id)
    }
    pub fn request_forget(&mut self, id: &str) {
        self.forget = (self.local && self.account(id).is_some()).then(|| id.to_owned());
    }
    pub fn forgetting(&self) -> Option<&str> {
        self.forget.as_deref()
    }
    pub fn filter_confirmation(&mut self, query: &str) {
        if let Some(id) = self.forgetting() {
            if !self
                .account(id)
                .is_some_and(|entry| entry.matches(&query.trim().to_lowercase()))
            {
                self.cancel_forget();
            }
        }
    }
    pub fn cancel_forget(&mut self) {
        self.forget = None;
    }
    pub fn confirm_forget(&mut self, id: &str) -> Option<Value> {
        if self.forget.take().as_deref() != Some(id) {
            return None;
        }
        self.account(id)?;
        Some(json!({"type":"forget","account":id}))
    }
}

pub struct Sharing {
    pub eligible: bool,
    pub shared: bool,
    pub reason: String,
    revision: u64,
}
impl Sharing {
    pub fn parse(info: &Value) -> Option<Self> {
        if info["type"] != "oidcInfo"
            || !matches!(
                info["state"].as_str(),
                Some("ready" | "login" | "reconnect" | "unsaved" | "noRefresh")
            )
        {
            return None;
        }
        Some(Self {
            eligible: info["eligible"].as_bool()?,
            shared: info["share"].as_bool()?,
            reason: info["reason"].as_str().unwrap_or_default().into(),
            revision: info["revision"].as_u64()?,
        })
    }
    pub fn toggle(&self, source: &str) -> Option<Value> {
        (self.eligible || self.shared).then(|| {
            json!({"type":"oidcSet","source":source,"expected":self.revision,"share":!self.shared})
        })
    }
}

pub enum Mutation<'a> {
    Save(&'a str),
    Edit(&'a str, &'a str),
    Remove,
}

/// A proposed change stays separate from the catalog until the host confirms it.
pub struct Change {
    pub command: Value,
    replacement: Option<Entry>,
}

impl Change {
    pub fn accepts(&self, reply: &Value) -> bool {
        reply["type"]
            == if self.replacement.is_some() {
                "saved"
            } else {
                "removed"
            }
    }
}

fn name(selection: &Value) -> &str {
    selection[if selection["type"] == "local" {
        "context"
    } else {
        "cluster"
    }]
    .as_str()
    .unwrap_or_default()
}

impl Connections {
    pub fn saved_entry(&self, selection: &Value) -> Option<&Entry> {
        self.saved.iter().find(|e| e.selection() == selection)
    }

    fn target(&self, selection: &Value, title: &str) -> Entry {
        let identity = if selection["type"] == "local" {
            self.sources
                .iter()
                .find(|s| selection["source"] == s.id)
                .map(|s| s.label.as_str())
        } else {
            selection["account"]
                .as_str()
                .and_then(|id| self.account(id))
                .map(|e| e.title.as_str())
        };
        Entry {
            title: title.into(),
            detail: describe(identity, selection, title),
            choice: Choice {
                label: title.into(),
                command: json!({"type":"connect","selection":selection}),
            },
        }
    }

    pub fn current(&self, selection: &Value) -> Entry {
        self.saved_entry(selection)
            .cloned()
            .unwrap_or_else(|| self.target(selection, name(selection)))
    }

    pub fn unsaved_contexts(&self, active: &Value) -> Vec<Entry> {
        let known: std::collections::HashSet<_> = self
            .saved
            .iter()
            .map(Entry::selection)
            .chain(std::iter::once(active))
            .filter_map(|s| Some((s["source"].as_str()?, s["context"].as_str()?)))
            .collect();
        self.sources
            .iter()
            .flat_map(|source| {
                source.contexts.iter().filter_map(|context| {
                    if known.contains(&(source.id.as_str(), context.title.as_str())) {
                        return None;
                    }
                    let mut entry = context.clone();
                    entry.detail = source.label.clone();
                    Some(entry)
                })
            })
            .collect()
    }

    pub fn contexts(&self, selection: &Value) -> &[Entry] {
        self.sources
            .iter()
            .find(|s| selection["source"] == s.id)
            .map(|s| s.contexts.as_slice())
            .unwrap_or_default()
    }

    pub fn mutation(
        &self,
        action: Mutation<'_>,
        selection: &Value,
    ) -> Result<Change, &'static str> {
        let saved = self.saved_entry(selection).is_some();
        if saved == matches!(action, Mutation::Save(_)) {
            return Err("The saved clusters changed. Reopen the menu and try again.");
        }
        let label = match action {
            Mutation::Save(s) | Mutation::Edit(s, _) => s.trim(),
            Mutation::Remove => {
                return Ok(Change {
                    command: json!({"type":"removeConnection","selection":selection}),
                    replacement: None,
                });
            }
        };
        if label.len() > 256 || label.chars().any(char::is_control) {
            return Err("Use a display name up to 256 bytes without control characters.");
        }
        let mut next = selection.clone();
        let command = if let Mutation::Edit(_, context) = action {
            if label.is_empty() {
                return Err("Enter a display name.");
            }
            let mut command = json!({"type":"editConnection","selection":selection,"label":label});
            if selection["type"] == "local" && selection["context"] != context {
                if self
                    .contexts(selection)
                    .iter()
                    .filter(|e| e.title == context)
                    .count()
                    != 1
                {
                    return Err("Choose a context from this file.");
                }
                next["context"] = json!(context);
                if self.saved_entry(&next).is_some() {
                    return Err("This context is already saved.");
                }
                command["context"] = json!(context);
            }
            command
        } else {
            json!({"type":"saveConnection","selection":selection,"label":(!label.is_empty()).then_some(label)})
        };
        let title = if label.is_empty() { name(&next) } else { label };
        Ok(Change {
            command,
            replacement: Some(self.target(&next, title)),
        })
    }

    pub fn apply(&mut self, change: Change) {
        let index = self
            .saved
            .iter()
            .position(|e| e.selection() == &change.command["selection"]);
        match (index, change.replacement) {
            (Some(i), Some(entry)) => self.saved[i] = entry,
            (None, Some(entry)) => self.saved.push(entry),
            (Some(i), None) => {
                self.saved.remove(i);
            }
            _ => {}
        }
    }
}

//! Display metadata stays separate from the host-issued selection.
use super::{Choice, Value, json};
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Provider {
    Google,
    Adc,
    Kubeconfig,
}

pub struct Entry {
    pub title: String,
    pub detail: String,
    pub choice: Choice,
}
pub struct Source {
    pub label: String,
    pub contexts: Vec<Entry>,
}
#[derive(Default)]
pub struct Connections {
    pub providers: Vec<Provider>,
    pub sources: Vec<Source>,
    pub accounts: Vec<Entry>,
    pub saved: Vec<Entry>,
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
                label: label.into(),
                contexts,
            })
        })
        .collect()
}

fn describe(result: &Value, selection: &Value, label: &str) -> String {
    let google = selection["type"] == "google";
    let (list, key, name) = if google {
        ("accounts", "account", "cluster")
    } else {
        ("sources", "source", "context")
    };
    let identity = items(&result[list])
        .find(|entry| entry["id"] == selection[key])
        .and_then(|entry| entry["label"].as_str());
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
        let saved = items(&local["saved"])
            .filter_map(|saved| {
                let label = saved["label"].as_str()?;
                let selection = &saved["selection"];
                Some(Entry {
                    title: label.into(),
                    detail: describe(result, selection, label),
                    choice: Choice {
                        label: label.into(),
                        command: json!({"type":"connect","selection":selection}),
                    },
                })
            })
            .collect();
        Self {
            providers,
            sources: sources(result),
            accounts,
            saved,
        }
    }
}

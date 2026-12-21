//! OIDC recovery is bound to the exact local selection and its host-issued snapshot.
use super::{Choice, Value, json};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WatchState {
    Healthy,
    NoRefresh,
    Attention,
    Revoked,
    Invalid,
}

impl WatchState {
    pub fn check(info: &Value, observed: &mut bool) -> Self {
        if info["type"] != "oidcInfo" || !info["revoked"].is_boolean() {
            return Self::Invalid;
        }
        if info["revoked"] == true {
            return Self::Revoked;
        }
        // Older hosts may omit the authentication type when connecting.
        let result = match info["state"].as_str() {
            Some("none") if !*observed => return Self::Healthy,
            Some("none" | "reconnect") => Self::Revoked,
            Some("login" | "unsaved") => Self::Attention,
            Some("noRefresh") => Self::NoRefresh,
            Some("ready") => Self::Healthy,
            _ => Self::Invalid,
        };
        *observed = true;
        result
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    SignIn,
    Retry,
    Save,
}

#[derive(Clone)]
pub struct Recovery {
    pub choice: Choice,
    pub issuer: Option<String>,
    snapshot: Option<String>,
    reconnect: bool,
    temporary: bool,
    unsaved: bool,
    pub error: &'static str,
}

pub fn info_request(choice: &Choice) -> Option<Value> {
    let selection = &choice.command["selection"];
    if choice.command["type"] != "connect" || selection["type"] != "local" {
        return None;
    }
    let source = selection["source"].as_str()?;
    let context = selection["context"].as_str()?;
    Some(json!({"type":"oidcInfo","source":source,"context":context}))
}

impl Recovery {
    pub fn new(choice: &Choice, info: &Value, code: &str) -> Option<Self> {
        info_request(choice)?;
        let info = if info["type"] == "oidcInfo" {
            info
        } else {
            &Value::Null
        };
        let state = info["state"].as_str();
        if !matches!(state, Some("login" | "unsaved" | "reconnect"))
            && info["revoked"] != true
            && !code.starts_with("oidc")
        {
            return None;
        }
        let field = |key: &str| {
            info[key]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        Some(Self {
            choice: choice.clone(),
            issuer: field("issuer"),
            snapshot: field("snapshot"),
            reconnect: state == Some("reconnect") || info["revoked"] == true,
            temporary: code == "oidcTemporary",
            unsaved: code == "oidcUnsaved" || state == Some("unsaved"),
            error: match code {
                "oidcLogin" | "oidcUnsaved" => "",
                code if code.starts_with("oidc") => guidance(code),
                _ => "",
            },
        })
    }

    pub fn heading(&self) -> String {
        let title = if self.unsaved {
            "Save credentials for"
        } else if self.temporary || self.reconnect {
            "Reconnect to"
        } else {
            "Sign-in required for"
        };
        let context = self.choice.command["selection"]["context"]
            .as_str()
            .unwrap_or_default();
        format!("{title} {context}")
    }

    pub fn action(&self) -> Option<Action> {
        if self.unsaved {
            Some(Action::Save)
        } else if self.temporary {
            Some(Action::Retry)
        } else if self.issuer.is_some() && self.snapshot.is_some() {
            Some(Action::SignIn)
        } else {
            None
        }
    }

    pub fn command(&self) -> Option<Value> {
        let mut command = info_request(&self.choice)?;
        match self.action()? {
            Action::Retry => return None,
            Action::Save => command["type"] = json!("oidcRetrySave"),
            Action::SignIn => {
                command["type"] = json!("oidcBegin");
                command["snapshot"] = json!(self.snapshot);
            }
        }
        Some(command)
    }

    pub fn failed(&mut self, code: &str) {
        self.error = if code == "oidcUnsaved" {
            let already_pending = self.unsaved;
            self.unsaved = true;
            if already_pending {
                "Credentials still could not be saved."
            } else {
                ""
            }
        } else {
            guidance(code)
        };
    }
}

// Never echo transport errors, file contents or provider responses into the UI.
fn guidance(code: &str) -> &'static str {
    match code {
        "oidcTemporary" => {
            "The sign-in service is temporarily unavailable. Check your connection and retry."
        }
        "oidcIssuer" => {
            "Check the issuer, TLS certificates and client settings before trying again."
        }
        "oidcLogin" => {
            "Sign-in was declined or expired. Try again or renew credentials externally."
        }
        "oidcBrowser" => {
            "Browser sign-in could not finish. Try again or renew credentials externally."
        }
        "oidcStorage" => "Check secure storage and kubeconfig access, then try again.",
        _ => "Check your kubeconfig and reload it to try again.",
    }
}

//! Transient state for one inspector's host-owned YAML edit. Never log or persist the draft.
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashSet;

pub const MAX_BYTES: usize = 1024 * 1024;
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Review,
    Back,
    Accept(usize),
    Apply,
    ApplyLocal,
}
use Action::*;

#[derive(Deserialize)]
pub struct Diff {
    pub path: String,
    pub before: Option<String>,
    pub current: Option<String>,
    pub after: Option<String>,
    pub server: bool,
}
pub struct Preview {
    pub rows: Vec<Diff>,
    order: Vec<usize>,
    user_count: usize,
    pub conflict: bool,
    pub local_only: bool,
    id: String,
    until: u64,
}

impl Preview {
    pub fn timestamp_notice(&self) -> Option<&'static str> {
        (!self.conflict).then_some(
            "Applying these changes sets kubecmdr.io/last-edited-at to the Kubernetes API server time.",
        )
    }

    pub fn user_count(&self) -> usize {
        self.user_count
    }

    /// The host resolves conflicts by the original index, even for interleaved rows.
    pub fn display_row(&self, position: usize) -> Option<(usize, &Diff)> {
        let index = *self.order.get(position)?;
        Some((index, self.rows.get(index)?))
    }
}

/// Render JSON pointers the same way as the React review. Decode each segment
/// separately so a slash inside an annotation name never becomes a path separator.
pub fn field_label(pointer: &str) -> String {
    if pointer.is_empty() {
        return "Resource".into();
    }
    let mut label = String::new();
    for raw in pointer.strip_prefix('/').unwrap_or(pointer).split('/') {
        let field = raw.replace("~1", "/").replace("~0", "~");
        let mut chars = field.chars();
        if chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, '_' | '$'))
            && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '-'))
        {
            if !label.is_empty() {
                label.push('.');
            }
            label.push_str(&field);
        } else {
            label.push('[');
            if !field.is_empty()
                && (!field.starts_with('0') || field == "0")
                && field.bytes().all(|b| b.is_ascii_digit())
            {
                label.push_str(&field);
            } else {
                label.push_str(&serde_json::to_string(&field).unwrap());
            }
            label.push(']');
        }
    }
    label
}

mod diagnostic;
pub use diagnostic::{Diagnostic, edit_error, review_error};

pub enum Effect {
    Stay,
    Invalid(Diagnostic),
    Draft(String),
    Finished(Value),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Exit {
    Editor,
    Window,
    Quit,
}

#[derive(Default)]
pub struct Session {
    exit: Option<Exit>,
    keep_on_no_change: bool,
    edit: Option<String>,
    pub baseline: std::sync::Arc<str>,
    submitted: String,
    used: HashSet<String>,
    pub preview: Option<Preview>,
    pub pending: Option<Action>,
    pub locked: bool,
    pub notice: &'static str,
}

impl Session {
    /// Return true only if the caller may leave immediately. A second close
    /// request cannot change what an already visible confirmation will do.
    pub fn request_exit(&mut self, target: Exit, dirty: bool) -> bool {
        if self.applying() || self.confirming() {
            return false;
        }
        if dirty {
            self.exit = Some(target);
            // Keep editing can precede the reply from this review.
            self.keep_on_no_change = self.pending == Some(Review);
        }
        !dirty
    }
    pub fn confirming(&self) -> bool {
        self.exit.is_some()
    }
    pub fn take_exit(&mut self) -> Option<Exit> {
        self.exit.take()
    }
    pub fn ready(&self) -> bool {
        self.edit.is_some()
    }
    pub fn applying(&self) -> bool {
        matches!(self.pending, Some(Apply | ApplyLocal))
    }
    pub fn dirty(&self, text: &str) -> bool {
        // A completed host edit can still have a protected, copyable draft.
        (self.ready() || self.locked) && text != self.baseline.as_ref()
    }
    pub fn can_review(&self, text: &str) -> bool {
        self.dirty(text)
            && !self.locked
            && self.preview.is_none()
            && self.pending.is_none()
            && text.len() <= MAX_BYTES
            && !text.trim().is_empty()
    }
    fn clear(&mut self, message: &'static str) {
        self.preview = None;
        self.submitted = String::new();
        self.notice = message;
    }
    pub fn invalidate(&mut self) {
        self.locked = true;
        self.clear("Resource unavailable. Copy your draft before closing.");
    }
    pub fn expire(&mut self, now: u64) -> bool {
        if self.pending.is_none()
            && self
                .preview
                .as_ref()
                .is_some_and(|p| !p.conflict && now >= p.until)
        {
            self.clear("Review expired. Review changes again.");
            return true;
        }
        false
    }
    pub fn request(&mut self, action: Action, text: &str, now: u64) -> Option<Value> {
        if self.locked || self.confirming() || self.pending.is_some() || self.expire(now) {
            return None;
        }
        if self.preview.is_some() && self.submitted != text {
            self.clear("The draft changed. Review changes again.");
            return None;
        }
        let edit = self.edit.as_ref()?;
        let command = match action {
            Review if self.can_review(text) => {
                self.submitted = text.to_owned();
                json!({"type":"reviewYaml","edit":edit,"yaml":text})
            }
            Back if self.preview.is_some() => json!({"type":"backToYaml","edit":edit}),
            Accept(index) => {
                let p = self.preview.as_ref()?;
                if !p.conflict || p.rows.get(index)?.server {
                    return None;
                }
                json!({"type":"acceptYamlCurrent","edit":edit,"conflictSet":p.id,"index":index})
            }
            Apply | ApplyLocal => {
                let p = self.preview.as_ref()?;
                let confirm_local = action == ApplyLocal;
                if p.conflict || p.local_only != confirm_local || !self.used.insert(p.id.clone()) {
                    return None;
                }
                let mut command = json!({"type":"applyYaml","review":p.id});
                if confirm_local {
                    command["confirmLocal"] = json!(true);
                }
                command
            }
            _ => return None,
        };
        self.keep_on_no_change = false;
        self.pending = Some(action);
        self.notice = "";
        Some(command)
    }
    pub fn cancel(&self) -> Option<Value> {
        if self.applying() {
            return None;
        }
        Some(json!({"type":"cancelYaml","edit":self.edit.as_ref()?}))
    }
    pub fn finish(&mut self, reply: Result<Value, String>, now: u64) -> Effect {
        let action = self.pending.take();
        if self.locked {
            if matches!(action, Some(Apply | ApplyLocal)) {
                self.notice = "Resource unavailable. Check Kubernetes for the outcome of Apply.";
            }
            return Effect::Stay;
        }
        if let Ok(value) = reply {
            if let Some(effect) = self.accept(action, value, now) {
                return effect;
            }
            self.fail(action, "")
        } else {
            let code = reply.unwrap_err();
            if (action == Some(Review)
                || (matches!(action, Some(Apply | ApplyLocal))
                    && code.starts_with("invalid_yaml:")))
                && let Some(error) = Diagnostic::from_code(&code)
            {
                self.clear("");
                return Effect::Invalid(error);
            }
            self.fail(action, &code)
        }
        Effect::Stay
    }
    fn accept(&mut self, action: Option<Action>, mut v: Value, now: u64) -> Option<Effect> {
        let kind = v["type"].as_str()?;
        match (action, kind) {
            (None, "yamlDraft") if !self.ready() => {}
            (Some(Accept(_)), "yamlDraft") => {}
            (Some(Back), "yamlCleared") => {
                self.clear("");
                return Some(Effect::Stay);
            }
            (Some(Apply | ApplyLocal | Review), "yamlReview" | "yamlConflict") => {
                let conflict = kind == "yamlConflict";
                let local_only = match v.get("localOnly") {
                    None => false,
                    Some(Value::Bool(local)) if !conflict => *local,
                    _ => return None,
                };
                let id = v[if conflict { "conflictSet" } else { "review" }]
                    .as_str()?
                    .to_owned();
                if id.is_empty() || self.used.contains(&id) {
                    return None;
                }
                if v["rows"].as_array()?.iter().any(|r| {
                    ["before", "current", "after"]
                        .iter()
                        .any(|k| r.get(*k).is_none())
                }) {
                    return None;
                }
                let rows: Vec<Diff> = serde_json::from_value(v["rows"].take()).ok()?;
                if rows.is_empty() {
                    return None;
                }
                let mut order = Vec::with_capacity(rows.len());
                order.extend((0..rows.len()).filter(|&i| !rows[i].server));
                let user_count = order.len();
                order.extend((0..rows.len()).filter(|&i| rows[i].server));
                self.preview = Some(Preview {
                    order,
                    user_count,
                    rows,
                    conflict,
                    local_only,
                    id,
                    until: now.saturating_add(300_000),
                });
                self.notice = if conflict {
                    "Resolve conflicts or return to the editor."
                } else if matches!(action, Some(Apply | ApplyLocal)) {
                    "The preview changed. Check it before applying again."
                } else {
                    ""
                };
                return Some(Effect::Stay);
            }
            (Some(Apply | ApplyLocal | Review), "yamlResult")
                if v["written"].is_boolean()
                    && v["adjusted"].is_boolean()
                    && v["object"].is_object()
                    && v["yaml"].is_string() =>
            {
                if action == Some(Review) && self.keep_on_no_change && v["written"] == false {
                    // A no-change review releases the host edit. Don't dismiss
                    // the user's pending choice or lose a comment-only draft.
                    self.edit = None;
                    self.locked = true;
                    self.clear(
                        "No changes needed. Copy your draft or reopen the editor to make changes.",
                    );
                    return Some(Effect::Stay);
                }
                self.clear("");
                return Some(Effect::Finished(v));
            }
            _ => return None,
        }
        let edit = v["edit"].as_str()?.to_owned();
        if edit.is_empty() || self.edit.as_ref().is_some_and(|old| *old == edit) {
            return None;
        }
        let (Value::String(baseline), Value::String(yaml)) =
            (v["baseline"].take(), v["yaml"].take())
        else {
            return None;
        };
        if baseline.len() > MAX_BYTES || yaml.len() > MAX_BYTES {
            return None;
        }
        self.baseline = baseline.into();
        self.edit = Some(edit);
        self.clear(if action.is_some() && yaml == self.baseline.as_ref() {
            "Current value retained. No draft changes remain."
        } else if action.is_some() {
            "Current value retained. Review the remaining changes."
        } else {
            ""
        });
        Some(Effect::Draft(yaml))
    }
    fn fail(&mut self, action: Option<Action>, code: &str) {
        self.locked = action.is_none()
            || matches!(code, "editExpired" | "timeout")
            || matches!(action, Some(Accept(_))) && code.is_empty();
        self.clear(match (action, code) {
            (Some(Apply | ApplyLocal), "timeout") => {
                "Apply outcome is unknown. Copy the draft and reopen to check the resource."
            }
            (Some(Apply | ApplyLocal), "" | "outcomeUnknown" | "network") => {
                "Apply outcome is unknown. Check the current resource before applying again."
            }
            (_, "invalid_yaml" | "invalidFields") => {
                "Invalid YAML or protected field. Check the draft and review again."
            }
            (_, "forbidden" | "denied") => "Permission denied. Check access to this resource.",
            (_, "staleState") => "The resource changed. Review the current draft again.",
            (None, _) => "Unable to open the editable resource. Check access and try again.",
            _ if self.locked => "Edit no longer active. Copy your draft and reopen the editor.",
            _ => "The operation failed. Check access and review again.",
        });
    }
}
mod draft;
pub use draft::DraftView;
mod buffer;
pub use buffer::Buffer;

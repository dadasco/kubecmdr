//! Only carry known YAML diagnostics and checked coordinates across the host bridge.
use super::MAX_BYTES;
use std::fmt;

const MISSING_DATE: &str =
    "Cannot timestamp this edit. The Kubernetes Date header is missing or invalid.";
const TIMESTAMP_CHANGED: &str = "Kubernetes removed or changed kubecmdr.io/last-edited-at during preview. Cannot apply this YAML edit.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    reason: &'static str,
    position: Option<(usize, usize)>,
}

impl Diagnostic {
    const GENERIC: Self = Self {
        reason: "Invalid YAML or protected field. Check the draft and review again.",
        position: None,
    };

    pub(super) fn from_code(code: &str) -> Option<Self> {
        match code {
            "invalid_yaml" => Some(Self::GENERIC),
            "invalidFields" => Some(Self {
                reason: "Kubernetes rejected the requested fields. Check the draft.",
                position: None,
            }),
            _ => Self::parse(code.strip_prefix("invalid_yaml:")?),
        }
    }

    fn parse(message: &str) -> Option<Self> {
        // Match the engine's edit/document.rs diagnostics without echoing arbitrary
        // server text, field values or excerpts from a draft.
        const MESSAGES: &[&str] = &[
            MISSING_DATE,
            TIMESTAMP_CHANGED,
            "Remove kubecmdr.io/last-edited-at from the draft. kubecmdr sets it on Apply.",
            "Resource annotations must be a mapping.",
            "Keep the metadata mapping in the draft.",
            "Keep apiVersion, kind, metadata.name and metadata.namespace unchanged.",
            "Remove the protected status field from the draft.",
            "Remove the protected metadata.uid field from the draft.",
            "Remove the protected metadata.resourceVersion field from the draft.",
            "Remove the protected metadata.generation field from the draft.",
            "Remove the protected metadata.managedFields field from the draft.",
            "Remove the protected metadata.creationTimestamp field from the draft.",
            "Remove the protected metadata.deletionTimestamp field from the draft.",
            "Remove the protected metadata.deletionGracePeriodSeconds field from the draft.",
            "Remove the protected metadata.selfLink field from the draft.",
            "Remove the protected metadata.finalizers field from the draft.",
            "The YAML review exceeds the 4 MiB display limit.",
            "The YAML patch exceeds 5,000 operations.",
            "The YAML patch exceeds the 2 MiB limit.",
            "The Kubernetes response exceeds the 4 MiB editing limit.",
            "The resource root must stay a mapping.",
            "Kubernetes rejected the requested fields. Check the draft.",
            "Kubernetes rejected the YAML patch or does not support strict dry runs.",
            "Provide exactly one YAML mapping.",
        ];
        const PARSER: &[&str] = &[
            "Invalid YAML source character",
            "Invalid YAML syntax",
            "Provide exactly one YAML mapping",
            "YAML tags, anchors and aliases are forbidden",
            "The YAML exceeds 100,000 nodes",
            "Mapping keys must be strings",
            "YAML merge keys are forbidden",
            "Duplicate mapping key",
            "The YAML exceeds 64 levels of nesting",
            "Unsupported YAML number",
        ];
        if let Some(&reason) = MESSAGES.iter().find(|&&s| s == message) {
            return Some(Self {
                reason,
                position: None,
            });
        }
        let (prefix, location) = message.strip_suffix(").")?.rsplit_once(" (line ")?;
        let (line, column) = location.split_once(", column ")?;
        let coordinate = |s: &str| {
            if !s.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            s.parse::<usize>()
                .ok()
                .filter(|n| (1..=MAX_BYTES + 1).contains(n))
        };
        Some(Self {
            reason: PARSER
                .iter()
                .copied()
                .find(|&s| s == prefix)
                .unwrap_or("Invalid YAML"),
            position: Some((coordinate(line)?, coordinate(column)?)),
        })
    }

    pub fn row(self) -> Option<usize> {
        self.position.map(|(line, _)| line - 1)
    }
    pub(super) fn offset(self, buffer: &super::Buffer, text: &str) -> Option<usize> {
        let (line, column) = self.position?;
        (line <= buffer.len()).then(|| buffer.offset(text, line - 1, column - 1))
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.reason)?;
        if let Some((line, column)) = self.position {
            write!(f, " (line {line}, column {column}).")?;
        }
        Ok(())
    }
}

/// Only the formatter can issue tagged diagnostics. Apply can repeat the
/// server checks, but an uncertain write must retain its original error code.
#[cfg_attr(
    all(target_family = "wasm", feature = "yaml-edits"),
    wasm_bindgen::prelude::wasm_bindgen(js_name = editError)
)]
pub fn edit_error(code: &str, message: &str, reviewing: bool) -> String {
    match (code, message) {
        ("editUnavailable", MISSING_DATE) | ("invalidFields", TIMESTAMP_CHANGED) => {
            review_error(message)
        }
        ("invalid_yaml" | "invalidFields", _) if reviewing => review_error(message),
        _ if code.starts_with("invalid_yaml:") => "invalid_yaml".into(),
        _ => code.into(),
    }
}

pub fn review_error(message: &str) -> String {
    Diagnostic::parse(message)
        .map_or_else(|| "invalid_yaml".into(), |d| format!("invalid_yaml:{d}"))
}

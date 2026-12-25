//! Metadata indexes belong to a single details snapshot. Keep the values in
//! that snapshot and only format a long value when the user expands it.
use serde_json::Value;

pub const PREVIEW: usize = 12;
pub struct Group(Vec<Box<str>>);
impl Group {
    pub fn new(map: &Value) -> Self {
        let mut keys: Vec<Box<str>> = map
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(_, v)| v.is_string())
            .map(|(k, _)| k.as_str().into())
            .collect();
        keys.sort_by_cached_key(|k| k.to_lowercase());
        Self(keys)
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn get<'a>(&'a self, map: &'a Value, index: usize) -> Option<(&'a str, &'a str)> {
        let key = self.0.get(index)?.as_ref();
        Some((key, map.get(key)?.as_str()?))
    }
}
pub fn collapsed(name: &str, value: &str) -> bool {
    if name == "kubectl.kubernetes.io/last-applied-configuration" && !value.is_empty() {
        return true;
    }
    if value.encode_utf16().nth(120).is_some() {
        return true;
    }
    let mut breaks = 0;
    let mut cr = false;
    for c in value.bytes() {
        if c == b'\r' || (c == b'\n' && !cr) {
            breaks += 1;
        }
        cr = c == b'\r';
    }
    breaks > 1
}

pub struct Document {
    formatted: Option<String>,
    starts: Vec<usize>,
}
impl Document {
    pub fn new(raw: &str) -> Self {
        Self::index(raw, pretty(raw))
    }
    pub fn plain(raw: &str) -> Self {
        Self::index(raw, None)
    }
    fn index(raw: &str, formatted: Option<String>) -> Self {
        let mut starts = vec![0];
        let mut chars = 0;
        let mut lines = 0;
        let mut cr = false;
        for (i, c) in formatted.as_deref().unwrap_or(raw).char_indices() {
            let continuation = cr && c == '\n';
            if !continuation && (chars >= 512 || lines >= 20) {
                starts.push(i);
                chars = 0;
                lines = 0;
            }
            chars += 1;
            if c == '\r' || (c == '\n' && !cr) {
                lines += 1;
            }
            cr = c == '\r';
        }
        Self { formatted, starts }
    }
    pub fn text<'a>(&'a self, raw: &'a str) -> &'a str {
        self.formatted.as_deref().unwrap_or(raw)
    }
    pub fn len(&self) -> usize {
        self.starts.len()
    }
    pub fn is_empty(&self) -> bool {
        self.starts.is_empty()
    }
    pub fn chunk<'a>(&'a self, raw: &'a str, i: usize) -> Option<&'a str> {
        let s = self.text(raw);
        s.get(*self.starts.get(i)?..self.starts.get(i + 1).copied().unwrap_or(s.len()))
    }
    /// Adjacent list items already create a line break. Only consume a
    /// separator between them, preserving the final value exactly.
    pub fn display_chunk<'a>(&'a self, raw: &'a str, i: usize) -> Option<&'a str> {
        let text = self.chunk(raw, i)?;
        if i + 1 == self.len() {
            return Some(text);
        }
        Some(
            text.strip_suffix("\r\n")
                .or_else(|| text.strip_suffix(['\n', '\r']))
                .unwrap_or(text),
        )
    }
}

// Validate syntax, then indent the original tokens. Reserializing a parsed
// object can reorder keys, normalize escapes or round numeric identifiers.
fn pretty(raw: &str) -> Option<String> {
    let units = raw.encode_utf16().take(65537).count();
    if units > 65536 || !raw.trim_start().starts_with(['{', '[']) {
        return None;
    }
    serde_json::from_str::<serde::de::IgnoredAny>(raw).ok()?;
    let mut result = String::with_capacity(raw.len());
    let mut budget = 262144 - units;
    let mut depth = 0usize;
    let mut quoted = false;
    let mut escape = false;
    let mut last = None;
    for ch in raw.chars() {
        if quoted {
            result.push(ch);
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                quoted = false;
                last = Some(ch);
            }
            continue;
        }
        if ch.is_ascii_whitespace() {
            continue;
        }
        let close = matches!(ch, ']' | '}');
        if close {
            depth = depth.checked_sub(1)?;
        }
        let opened = matches!(last, Some('[' | '{'));
        if (close && !opened) || (!close && (opened || last == Some(','))) {
            result.push('\n');
            result.extend(std::iter::repeat_n(' ', depth * 2));
        }
        if matches!(ch, '[' | '{') {
            depth += 1;
            if depth > 32 {
                return None;
            }
        }
        if matches!(ch, '[' | '{' | ']' | '}' | ',' | ':') {
            budget = budget.checked_sub(2 + depth * 2)?;
        }
        result.push(ch);
        if ch == ':' {
            result.push(' ');
        }
        quoted = ch == '"';
        last = Some(ch);
    }
    Some(result)
}

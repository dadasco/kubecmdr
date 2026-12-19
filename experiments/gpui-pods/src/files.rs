//! Read-only container file projection. Names are individual path components.
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashSet;
#[derive(Deserialize)]
pub struct Entry {
    pub name: String,
    pub kind: String,
    pub bytes: u64,
    pub modified: i64,
}
impl Entry {
    pub fn action(&self) -> Option<&'static str> {
        match self.kind.as_str() {
            "directory" => Some("list"),
            "regular" => Some("preview"),
            _ => None,
        }
    }
}
pub fn child(parent: &str, name: &str) -> Option<String> {
    if matches!(name, "" | "." | "..") || name.contains(['/', '\0']) {
        return None;
    }
    let path = format!("{}/{name}", parent.trim_end_matches('/'));
    (path.len() <= 4096).then_some(path)
}
#[derive(Deserialize)]
pub struct Listing {
    pub entries: Vec<Entry>,
    pub partial: bool,
}
impl Listing {
    pub fn parse(v: Value) -> Option<Self> {
        if v["type"] != "listing" {
            return None;
        }
        let mut list: Self = serde_json::from_value(v).ok()?;
        if list.entries.len() > 5000 {
            return None;
        }
        let mut names = HashSet::new();
        for e in &list.entries {
            child("/", &e.name)?;
            if !names.insert(&e.name)
                || !matches!(
                    e.kind.as_str(),
                    "directory" | "regular" | "link" | "special"
                )
            {
                return None;
            }
        }
        list.entries.sort_unstable_by(|a, b| {
            (a.kind != "directory", &a.name).cmp(&(b.kind != "directory", &b.name))
        });
        Some(list)
    }
    pub fn visible(&self, hidden: bool) -> Visible {
        let mut indices = Vec::with_capacity(self.entries.len());
        let (mut dirs, mut files, mut bytes) = (0, 0, 0u64);
        for (i, e) in self.entries.iter().enumerate() {
            if !hidden && e.name.starts_with('.') {
                continue;
            }
            indices.push(i);
            match e.kind.as_str() {
                "regular" => {
                    files += 1;
                    bytes = bytes.saturating_add(e.bytes)
                }
                "directory" => dirs += 1,
                _ => {}
            }
        }
        Visible {
            indices,
            summary: (dirs, files, bytes),
        }
    }
}
#[derive(Default)]
pub struct Visible {
    pub indices: Vec<usize>,
    pub summary: (usize, usize, u64),
}
pub fn visible_ancestor(path: &str) -> &str {
    path.find("/.")
        .map_or(path, |i| if i == 0 { "/" } else { &path[..i] })
}
// Bound the shaping work per row. Store only byte offsets and line numbers,
// including for a preview made entirely of newlines.
pub struct Preview {
    text: String,
    starts: Vec<(u32, u32)>,
    pub longest: usize,
    pub truncated: bool,
}
impl Preview {
    pub fn new(text: String, truncated: bool) -> Option<Self> {
        if text.len() > 1024 * 1024 {
            return None;
        }
        let mut longest = 0;
        let mut starts = Vec::new();
        let (mut offset, mut line) = (0usize, 1u32);
        while offset < text.len() {
            let start = offset;
            starts.push((offset as u32, line));
            let end = text.floor_char_boundary((offset + 2048).min(text.len()));
            if let Some(i) = text[offset..end].find('\n') {
                offset += i + 1;
                line += 1
            } else {
                offset = end
            }
            longest = longest.max(offset - start);
        }
        Some(Self {
            longest,
            text,
            starts,
            truncated,
        })
    }
    #[cfg(feature = "volume-browser")]
    pub fn pages(&self) -> usize {
        self.starts
            .last()
            .map_or(0, |(_, n)| (*n as usize).div_ceil(500))
    }
    #[cfg(feature = "volume-browser")]
    pub fn page(&self, page: usize) -> std::ops::Range<usize> {
        let at = |page: usize| {
            self.starts
                .partition_point(|(_, n)| (*n as usize) <= page.saturating_mul(500))
        };
        at(page)..at(page.saturating_add(1))
    }
    #[cfg(feature = "volume-browser")]
    pub fn offset(&self, i: usize) -> usize {
        self.starts
            .get(i)
            .map_or(self.text.len(), |(n, _)| *n as usize)
    }
    #[cfg(feature = "volume-browser")]
    pub fn page_text(&self, page: usize) -> &str {
        let rows = self.page(page);
        &self.text[self.offset(rows.start)..self.offset(rows.end)]
    }
    pub fn rows(&self) -> usize {
        self.starts.len()
    }
    pub fn line(&self, i: usize) -> (u32, &str) {
        let (start, line) = self.starts[i];
        let end = self
            .starts
            .get(i + 1)
            .map_or(self.text.len(), |t| t.0 as usize);
        (
            line,
            self.text[start as usize..end].trim_end_matches(['\r', '\n']),
        )
    }
}
pub fn size(n: u64) -> String {
    let mut value = n as f64;
    for unit in ["B", "KiB", "MiB", "GiB", "TiB"] {
        if value < 1024. || unit == "TiB" {
            return format!("{} {unit}", (value * 10.).round() / 10.);
        }
        value /= 1024.;
    }
    unreachable!()
}

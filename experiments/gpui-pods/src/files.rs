//! Read-only Pod and volume file projection. Names are individual path components.
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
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
    pub fn pages(&self) -> usize {
        self.starts
            .last()
            .map_or(0, |(_, n)| (*n as usize).div_ceil(500))
    }
    pub fn page(&self, page: usize) -> std::ops::Range<usize> {
        let at = |page: usize| {
            self.starts
                .partition_point(|(_, n)| (*n as usize) <= page.saturating_mul(500))
        };
        at(page)..at(page.saturating_add(1))
    }
    pub fn offset(&self, i: usize) -> usize {
        self.starts
            .get(i)
            .map_or(self.text.len(), |(n, _)| *n as usize)
    }
    pub fn page_text(&self, page: usize) -> &str {
        let rows = self.page(page);
        &self.text[self.offset(rows.start)..self.offset(rows.end)]
    }
    pub fn raw_row(&self, i: usize) -> Option<&str> {
        let start = self.starts.get(i)?.0 as usize;
        self.text.get(start..self.offset(i + 1))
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
                        .then(|| child(&row.parent, &e.name))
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

//! Discovery is stable for the connection. Keep filtering and title formatting
//! out of frame rendering, including during watch bursts and table scrolling.
use crate::resources::{Kind, SECTIONS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Section(usize),
    Group(usize),
    Kind(usize),
}

struct Entry {
    full: String,
    lower: String,
    short: Option<String>,
    section: usize,
}

#[derive(Default)]
pub struct Catalog {
    pub kinds: Vec<Kind>,
    entries: Vec<Entry>,
    order: Vec<usize>,
}

fn group(k: &Kind) -> &str {
    if k.section != "Discovered" {
        ""
    } else if k.group.is_empty() {
        "core"
    } else {
        &k.group
    }
}

impl Catalog {
    pub fn new(kinds: Vec<Kind>) -> Self {
        let mut entries: Vec<_> = kinds
            .iter()
            .map(|k| {
                let full = k.title();
                Entry {
                    lower: full.to_lowercase(),
                    full,
                    short: None,
                    section: SECTIONS
                        .iter()
                        .position(|(name, _)| *name == k.section)
                        .unwrap_or(SECTIONS.len() - 1),
                }
            })
            .collect();
        // Keep the original index. Selecting a filtered row still needs
        // the exact API identity supplied by the host.
        let mut order: Vec<_> = (0..kinds.len()).collect();
        order.sort_by(|&a, &b| {
            let key = |i: usize| {
                (
                    entries[i].section,
                    !kinds[i].pods(),
                    group(&kinds[i]),
                    entries[i].lower.as_str(),
                )
            };
            key(a).cmp(&key(b))
        });
        for (pos, &i) in order.iter().enumerate() {
            let k = &kinds[i];
            if group(k).is_empty() {
                continue;
            }
            let same = |j: &usize| group(&kinds[*j]) == group(k) && kinds[*j].kind == k.kind;
            let duplicate =
                pos > 0 && same(&order[pos - 1]) || order.get(pos + 1).is_some_and(same);
            entries[i].short = Some(if duplicate {
                format!("{} · {}", k.kind, k.version)
            } else {
                k.kind.clone()
            });
        }
        Self {
            kinds,
            entries,
            order,
        }
    }
    pub fn label(&self, item: Item) -> &str {
        match item {
            Item::Section(i) => SECTIONS[i].0,
            Item::Group(i) => group(&self.kinds[i]),
            Item::Kind(i) => self.entries[i]
                .short
                .as_deref()
                .unwrap_or(&self.entries[i].full),
        }
    }
    pub fn full(&self, i: usize) -> &str {
        &self.entries[i].full
    }
}

#[derive(Default)]
pub struct Matches {
    query: Option<String>,
    pub rows: Vec<Item>,
    pub highlight: Option<usize>,
}
impl Matches {
    pub fn update(&mut self, catalog: &Catalog, text: &str) -> bool {
        let q = text.trim().to_lowercase();
        if self.query.as_ref() == Some(&q) {
            return false;
        }
        self.rows.clear();
        self.highlight = None;
        let mut section = None;
        let mut previous = "";
        for &i in &catalog.order {
            let entry = &catalog.entries[i];
            if !entry.lower.contains(&q) {
                continue;
            }
            if section != Some(entry.section) {
                section = Some(entry.section);
                self.rows.push(Item::Section(entry.section));
                previous = "";
            }
            let name = group(&catalog.kinds[i]);
            if !name.is_empty() && previous != name {
                self.rows.push(Item::Group(i));
                previous = name;
            }
            self.rows.push(Item::Kind(i));
        }
        self.query = Some(q);
        true
    }
    pub fn step(&mut self, down: bool) -> Option<usize> {
        let kind = |row: &Item| matches!(row, Item::Kind(_));
        let next = if down {
            let from = self.highlight.map_or(0, |i| i + 1);
            self.rows[from..]
                .iter()
                .position(kind)
                .map(|pos| pos + from)
        } else {
            self.rows[..self.highlight.unwrap_or(self.rows.len())]
                .iter()
                .rposition(kind)
        };
        self.highlight = next.or(self.highlight);
        self.highlight
    }
    pub fn chosen(&self) -> Option<usize> {
        match self.highlight.and_then(|i| self.rows.get(i)) {
            Some(Item::Kind(i)) => Some(*i),
            _ if self.query.as_ref().is_some_and(|q| !q.is_empty()) => self.first(),
            _ => None,
        }
    }
    pub fn first(&self) -> Option<usize> {
        self.rows.iter().find_map(|r| {
            if let Item::Kind(i) = r {
                Some(*i)
            } else {
                None
            }
        })
    }
}

//! Discovery is stable for the connection. Keep filtering and title formatting
//! out of frame rendering, including during watch bursts and table scrolling.
use crate::resources::{Kind, SECTIONS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Info,
    Flux,
    Routes,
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
    routes: bool,
    flux: bool,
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
        let routes = kinds
            .iter()
            .any(crate::inventory::related::route_table::supported);
        Self {
            routes,
            flux: kinds.iter().any(Kind::flux),
            kinds,
            entries,
            order,
        }
    }
    pub fn label(&self, item: Item) -> &str {
        match item {
            Item::Info => "Info",
            Item::Flux => "FluxCD",
            Item::Routes => "Routes",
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
        if !catalog.kinds.is_empty() && "info".contains(&q) {
            self.rows.extend([Item::Section(0), Item::Info]);
            section = Some(0);
        }
        let mut flux = catalog.flux && "fluxcd".contains(&q);
        let mut routes = catalog.routes && "routes".contains(&q);
        let network = SECTIONS
            .iter()
            .position(|(name, _)| *name == "Network")
            .unwrap();
        for &i in &catalog.order {
            let entry = &catalog.entries[i];
            if flux && entry.section > 0 {
                if section != Some(0) {
                    self.rows.push(Item::Section(0));
                    section = Some(0);
                }
                self.rows.push(Item::Flux);
                flux = false;
            }
            if routes && entry.section >= network {
                self.rows.extend([Item::Section(network), Item::Routes]);
                section = Some(network);
                routes = false;
            }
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
        if flux {
            if section != Some(0) {
                self.rows.push(Item::Section(0));
            }
            self.rows.push(Item::Flux);
        }
        if routes {
            self.rows.extend([Item::Section(network), Item::Routes]);
        }
        self.query = Some(q);
        true
    }
    pub fn step(&mut self, down: bool) -> Option<usize> {
        let kind =
            |row: &Item| matches!(row, Item::Kind(_) | Item::Info | Item::Routes | Item::Flux);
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
    pub fn chosen(&self) -> Option<Item> {
        if let Some(i) = self.highlight {
            return self.rows.get(i).copied();
        }
        if self.query.as_ref().is_none_or(|q| q.is_empty()) {
            return None;
        }
        self.rows
            .iter()
            .copied()
            .find(|r| matches!(r, Item::Kind(_) | Item::Info | Item::Routes | Item::Flux))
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

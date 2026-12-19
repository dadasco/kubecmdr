//! Namespace selection for the connected explorer. Only matching indices
//! change on each keystroke. Selected names survive unavailable discovery.
use std::collections::HashSet;

pub(crate) fn valid(name: &str) -> bool {
    (1..=63).contains(&name.len())
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Discovery {
    Loading,
    Denied,
    Loaded,
}
pub struct Row<'a> {
    pub name: &'a str,
    pub selected: bool,
    pub manual: bool,
}
pub struct Options {
    pub discovery: Discovery,
    pub highlight: Option<usize>,
    names: Vec<String>,
    discovered: usize,
    selected: Vec<String>,
    matches: Vec<(usize, bool)>,
    query: String,
    manual: bool,
}
impl Options {
    pub fn new(discovery: Discovery, scope: &[String]) -> Self {
        let mut options = Self {
            discovery,
            highlight: None,
            names: vec![],
            discovered: 0,
            selected: scope.to_vec(),
            matches: vec![],
            query: String::new(),
            manual: false,
        };
        options.merge();
        options
    }
    pub fn finish(&mut self, names: Option<Vec<String>>) {
        self.discovery = if names.is_some() {
            Discovery::Loaded
        } else {
            Discovery::Denied
        };
        self.names = names.unwrap_or_default();
        self.names.sort_unstable();
        self.names.dedup();
        self.discovered = self.names.len();
        self.merge();
    }
    pub fn select(&mut self, scope: &[String]) -> bool {
        let reset_scroll = !self.query.is_empty();
        self.selected = scope.to_vec();
        self.query.clear();
        self.merge();
        reset_scroll
    }
    fn merge(&mut self) {
        self.names.truncate(self.discovered);
        for name in &self.selected {
            if self.names[..self.discovered].binary_search(name).is_err() {
                self.names.push(name.clone());
            }
        }
        self.rebuild();
    }
    pub fn filter(&mut self, query: &str) -> bool {
        let query = query.trim().to_ascii_lowercase();
        if self.query == query {
            return false;
        }
        self.query = query;
        self.rebuild();
        true
    }
    fn rebuild(&mut self) {
        self.highlight = None;
        self.matches.clear();
        let selected: HashSet<_> = self.selected.iter().collect();
        let mut exact = false;
        for (i, name) in self.names.iter().enumerate() {
            if name.contains(&self.query) {
                self.matches.push((i, selected.contains(name)));
                exact |= name == &self.query;
            }
        }
        self.manual = !exact
            && (self.discovery != Discovery::Loaded || self.matches.is_empty())
            && valid(&self.query);
    }
    pub fn len(&self) -> usize {
        self.matches.len() + usize::from(self.manual)
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn row(&self, pos: usize) -> Option<Row<'_>> {
        if self.manual && pos == self.matches.len() {
            return Some(Row {
                name: &self.query,
                selected: false,
                manual: true,
            });
        }
        self.matches.get(pos).map(|&(i, selected)| Row {
            name: &self.names[i],
            selected,
            manual: false,
        })
    }
    pub fn step(&mut self, down: bool) -> Option<usize> {
        let last = self.len().checked_sub(1)?;
        self.highlight = Some(match (self.highlight, down) {
            (None, true) => 0,
            (None, false) => last,
            (Some(i), true) => (i + 1).min(last),
            (Some(i), false) => i.saturating_sub(1),
        });
        self.highlight
    }
    pub fn chosen(&self) -> Option<&str> {
        if let Some(pos) = self.highlight {
            return self.row(pos).map(|r| r.name);
        }
        if self.query.is_empty() {
            return None;
        }
        if self.manual
            || self.names[..self.discovered]
                .binary_search(&self.query)
                .is_ok()
            || self.selected.contains(&self.query)
        {
            return Some(&self.query);
        }
        self.row(0).map(|r| r.name)
    }
}

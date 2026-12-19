//! Namespace selection for the connected explorer. Only matching indices
//! change on each keystroke. Selected names survive unavailable discovery.
use std::collections::HashSet;

pub fn valid(name: &str) -> bool {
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
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Cursor {
    #[default]
    Search,
    All,
    Row(usize),
}

pub struct Options {
    pub discovery: Discovery,
    cursor: Cursor,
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
            cursor: Cursor::Search,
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
        let focused = self.focused_name().map(str::to_owned);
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
        // Discovery may reorder or replace the choices while focus is in the list.
        if let Some(name) = focused {
            if let Some(i) = self
                .matches
                .iter()
                .position(|&(i, _)| self.names[i] == name)
            {
                self.cursor = Cursor::Row(i);
            } else if name == self.query {
                // Keep an explicitly focused manual choice for this filter. A partial
                // match arriving before Enter must never change its target.
                self.manual = true;
                self.cursor = Cursor::Row(self.matches.len());
            } else {
                self.focus_search();
            }
        }
    }
    fn focused_name(&self) -> Option<&str> {
        match self.cursor {
            Cursor::Row(i) => self.row(i).map(|row| row.name),
            _ => None,
        }
    }
    pub fn select(&mut self, scope: &[String]) -> bool {
        let reset_scroll = !self.query.is_empty();
        let focused = self.focused_name().map(str::to_owned);
        self.selected = scope.to_vec();
        self.query.clear();
        self.merge();
        if reset_scroll || focused.as_deref() != self.focused_name() {
            self.focus_search();
        }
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
        self.focus_search();
        self.query = query;
        self.rebuild();
        true
    }
    fn rebuild(&mut self) {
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
    pub fn has_matches(&self) -> bool {
        !self.matches.is_empty()
    }
    pub fn cursor(&self) -> Cursor {
        self.cursor
    }
    pub fn focus_search(&mut self) {
        self.cursor = Cursor::Search;
    }
    pub fn step(&mut self, down: bool) -> Cursor {
        use Cursor::*;
        self.cursor = match (self.cursor, down) {
            (Search, true) | (Row(0), false) => All,
            (Search, false) => self.len().checked_sub(1).map(Row).unwrap_or(All),
            (All, false) => Search,
            (All, true) if !self.is_empty() => Row(0),
            (Row(i), false) => Row(i - 1),
            (Row(i), true) if i + 1 < self.len() => Row(i + 1),
            _ => Search,
        };
        self.cursor
    }
    pub fn chosen(&self) -> Option<&str> {
        match self.cursor {
            Cursor::All => return Some(""),
            Cursor::Row(pos) => return self.row(pos).map(|r| r.name),
            Cursor::Search => {}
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

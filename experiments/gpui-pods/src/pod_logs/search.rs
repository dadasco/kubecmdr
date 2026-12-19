use super::Tail;
pub(super) use crate::text_search::Hits;
use regex::Regex;
use std::ops::Range;
#[derive(Default)]
pub(super) struct Search {
    pub query: String,
    sensitive: bool,
    pub filter: bool,
    pub pattern: Option<Regex>,
    count: usize,
    active: Option<Active>,
}
struct Active {
    // Offset from the start of the entire stream, stable through line and byte eviction.
    anchor: u64,
    index: usize,
    row: usize,
    line: usize,
    start: usize,
}
impl Tail {
    pub fn filter(&mut self, query: &str) {
        self.search(query, false, true);
    }
    pub fn search(&mut self, query: &str, sensitive: bool, filter: bool) -> bool {
        let state = &mut self.search;
        if state.query == query && state.sensitive == sensitive && state.filter == filter {
            return false;
        }
        if state.query != query || state.sensitive != sensitive {
            state.query = query.to_owned();
            state.sensitive = sensitive;
            state.pattern = crate::text_search::pattern(query, sensitive);
            for line in &mut self.lines {
                line.hits = None;
            }
        }
        state.filter = filter;
        state.active = None;
        self.reindex(self.first);
        true
    }
    pub fn status(&self) -> String {
        let s = &self.search;
        if s.query.is_empty() {
            return String::new();
        }
        if s.pattern.is_none() {
            return "Search too long".into();
        }
        if let Some(a) = &s.active {
            return format!("{} of {}", a.index + 1, s.count);
        }
        if !s.filter || self.ends.is_empty() {
            return "No matches".into();
        }
        if self.ends.len() == 1 {
            return "1 matching line".into();
        }
        format!("{} matching lines", self.ends.len())
    }
    pub(super) fn anchor(&self) -> Option<u64> {
        self.search.active.as_ref().map(|a| a.anchor)
    }
    pub fn active_row(&self) -> Option<usize> {
        self.search.active.as_ref().map(|a| a.row)
    }
    pub fn advance(&mut self, previous: bool) {
        let Some(a) = &self.search.active else { return };
        let count = self.search.count;
        let next = if previous {
            a.index + count - 1
        } else {
            a.index + 1
        };
        self.search.active = self.locate(Some(next % count), 0);
    }
    pub(super) fn reconcile(&mut self) {
        if self.search.filter || self.search.pattern.is_none() {
            return;
        }
        self.search.count = self
            .lines
            .iter()
            .filter_map(|l| l.hits.as_ref())
            .map(|h| h.count)
            .sum();
        let anchor = self.search.active.as_ref().map_or(0, |a| a.anchor);
        self.search.active = self
            .locate(None, anchor)
            .or_else(|| self.locate(Some(0), 0));
    }
    // Find a requested ordinal, or the first retained match at or after the old anchor.
    fn locate(&self, index: Option<usize>, anchor: u64) -> Option<Active> {
        let pattern = self.search.pattern.as_ref()?;
        let mut base = self.received - self.bytes as u64;
        let mut before = 0;
        for (i, line) in self.lines.iter().enumerate() {
            let hits = line.hits.as_ref()?;
            let end = base + line.raw().len() as u64;
            if hits.count > 0 && index.map_or(anchor < end, |n| n < before + hits.count) {
                if let Some((n, m)) = hits.locate(
                    pattern,
                    line.visible(),
                    index.map(|n| n - before),
                    anchor.saturating_sub(base) as usize,
                ) {
                    let row = if i == 0 {
                        0
                    } else {
                        self.ends[i - 1].1 - self.first_row
                    };
                    return Some(Active {
                        anchor: base + m.start as u64,
                        index: before + n,
                        row: row + line.visible()[..m.start].chars().count() / self.columns(),
                        line: i,
                        start: m.start,
                    });
                }
            }
            before += hits.count;
            base = end;
        }
        None
    }
    pub fn highlights(&self, pos: usize) -> Vec<(Range<usize>, bool)> {
        let Some(pattern) = self.search.pattern.as_ref() else {
            return vec![];
        };
        let Some((i, span)) = self.row_span(pos) else {
            return vec![];
        };
        let line = &self.lines[i];
        let Some(hits) = line.hits.as_ref() else {
            return vec![];
        };
        hits.intersections(pattern, line.visible(), &span)
            .map(|(_, m)| {
                let active = self
                    .search
                    .active
                    .as_ref()
                    .is_some_and(|a| a.line == i && a.start == m.start);
                (
                    m.start.saturating_sub(span.start)..m.end.min(span.end) - span.start,
                    active,
                )
            })
            .collect()
    }
}

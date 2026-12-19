//! Literal search with Unicode simple case folding. All offsets are original UTF-8 bytes.
use super::Tail;
use regex::{Regex, RegexBuilder};
use std::ops::Range;

// Keep one checkpoint per group of hits, even for a million identical bytes.
// Bound both the number of matches and the gap we rescan for a visible row.
struct Block {
    first: usize,
    span: Range<usize>,
}
#[derive(Default)]
pub(super) struct Hits {
    blocks: Vec<Block>,
    pub count: usize,
}
impl Hits {
    pub fn new(pattern: &Regex, text: &str) -> Self {
        let mut hits = Self::default();
        hits.extend(pattern, text, 0, 0);
        hits
    }
    // A literal can span two chunks. Restart after the last complete match, at most
    // four UTF-8 bytes per query byte back from the previously visible end.
    pub fn extend(&mut self, pattern: &Regex, text: &str, old: usize, query_len: usize) {
        let start = text
            .floor_char_boundary(old.saturating_sub(4 * query_len))
            .max(self.blocks.last().map_or(0, |b| b.span.end));
        for m in pattern.find_iter(&text[start..]) {
            let m = start + m.start()..start + m.end();
            if let Some(b) = self.blocks.last_mut()
                && self.count - b.first < 64
                && m.end - b.span.start <= 4096
            {
                b.span.end = m.end;
            } else {
                self.blocks.push(Block {
                    first: self.count,
                    span: m,
                });
            }
            self.count += 1;
        }
    }
    // Trim only complete matches. Splitting a match can change all later
    // non-overlapping pairs ("aaaaa" searched for "aa"), requiring a fresh scan.
    pub fn trim(&mut self, pattern: &Regex, text: &str, cut: usize) -> bool {
        let first = self.blocks.partition_point(|b| b.span.end <= cut);
        let Some((removed, range)) = self
            .ranges(pattern, text, first, usize::MAX)
            .find(|(_, m)| m.end > cut)
        else {
            *self = Self::default();
            return true;
        };
        if range.start < cut {
            return false;
        }
        self.blocks.drain(..first);
        self.blocks[0].span.start = range.start;
        self.blocks[0].first = removed;
        self.count -= removed;
        for block in &mut self.blocks {
            block.first -= removed;
            block.span.start -= cut;
            block.span.end -= cut;
        }
        true
    }
    fn ranges<'a>(
        &'a self,
        pattern: &'a Regex,
        text: &'a str,
        from: usize,
        end: usize,
    ) -> impl Iterator<Item = (usize, Range<usize>)> + 'a {
        self.blocks[from..]
            .iter()
            .take_while(move |b| b.span.start < end)
            .flat_map(move |b| {
                let start = b.span.start;
                pattern
                    .find_iter(&text[b.span.clone()])
                    .enumerate()
                    .map(move |(i, m)| (b.first + i, start + m.start()..start + m.end()))
            })
    }
    fn intersections<'a>(
        &'a self,
        pattern: &'a Regex,
        text: &'a str,
        span: &Range<usize>,
    ) -> impl Iterator<Item = (usize, Range<usize>)> + 'a {
        let first = self.blocks.partition_point(|b| b.span.end <= span.start);
        let (start, end) = (span.start, span.end);
        self.ranges(pattern, text, first, end)
            .skip_while(move |(_, m)| m.end <= start)
            .take_while(move |(_, m)| m.start < end)
    }
}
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
            state.pattern = if query.is_empty() || query.len() > 4096 {
                None
            } else {
                RegexBuilder::new(&regex::escape(query))
                    .case_insensitive(!sensitive)
                    .build()
                    .ok()
            };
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
                let block = if let Some(n) = index {
                    hits.blocks.partition_point(|b| before + b.first <= n) - 1
                } else {
                    hits.blocks
                        .partition_point(|b| base + b.span.end as u64 <= anchor)
                };
                if let Some((n, m)) = hits
                    .ranges(pattern, line.visible(), block, usize::MAX)
                    .find(|(n, m)| {
                        index.map_or(base + m.start as u64 >= anchor, |want| before + n == want)
                    })
                {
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

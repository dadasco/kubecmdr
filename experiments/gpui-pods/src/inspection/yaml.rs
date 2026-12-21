//! Index the exact host document once. Search and rendering borrow its UTF-8 bytes.
use super::{Token, syntax::Syntax};
use crate::{
    inventory::Entry,
    text_search::{Hits, pattern},
};
use regex::Regex;
use serde_json::Value;
use std::ops::Range;
use std::sync::OnceLock;

const MAX_COLUMNS: usize = 4096;
#[derive(Default)]
struct Search {
    query: String,
    sensitive: bool,
    pattern: Option<Regex>,
    hits: Hits,
    index: usize,
    filtered: Option<Vec<usize>>,
    matching_lines: usize,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum YamlStyle {
    Syntax(Token),
    Match(bool),
}

pub struct Snapshot {
    pub object: Value,
    pub entry: Entry,
    yaml: String,
    syntax: OnceLock<Syntax>,
    starts: Vec<usize>,
    continuations: Vec<usize>,
    search: Search,
    pub longest: usize,
}
impl Snapshot {
    pub(super) fn new(object: Value, yaml: String) -> Self {
        let mut starts = Vec::new();
        let mut continuations = Vec::new();
        let mut offset = 0;
        let mut longest = 0;
        for line in yaml.split_inclusive('\n') {
            starts.push(offset);
            let visible = line.trim_end_matches(['\n', '\r']);
            if visible.len() <= MAX_COLUMNS {
                longest = longest.max(visible.chars().count());
            } else {
                for (n, (byte, _)) in visible.char_indices().enumerate() {
                    if n > 0 && n % MAX_COLUMNS == 0 {
                        continuations.push(starts.len());
                        starts.push(offset + byte);
                    }
                    longest = longest.max((n + 1).min(MAX_COLUMNS));
                }
            }
            offset += line.len();
        }
        Self {
            entry: Entry::project(&object, true),
            object,
            yaml,
            syntax: OnceLock::new(),
            starts,
            continuations,
            search: Search::default(),
            longest,
        }
    }
    pub fn yaml(&self) -> &str {
        &self.yaml
    }
    pub fn len(&self) -> usize {
        self.search
            .filtered
            .as_ref()
            .map_or(self.starts.len(), Vec::len)
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn filter(&mut self, query: &str) {
        self.search(query, false, true);
    }
    pub fn search(&mut self, query: &str, sensitive: bool, filter: bool) -> bool {
        let state = &mut self.search;
        let filtered = filter && !query.is_empty();
        if query == state.query
            && sensitive == state.sensitive
            && filtered == state.filtered.is_some()
        {
            return false;
        }
        if query != state.query || sensitive != state.sensitive {
            state.query = query.to_owned();
            state.sensitive = sensitive;
            state.pattern = pattern(query, sensitive);
            state.hits = state
                .pattern
                .as_ref()
                .map(|p| Hits::new(p, &self.yaml))
                .unwrap_or_default();
        }
        state.index = 0;
        state.matching_lines = 0;
        state.filtered = filtered.then(|| {
            let mut rows = Vec::new();
            if let Some(pattern) = &state.pattern {
                let mut start = 0;
                for line in self.yaml.split_inclusive('\n') {
                    let limit = self.starts[start] + line.len();
                    let mut end = start + 1;
                    while self.starts.get(end).is_some_and(|&offset| offset < limit) {
                        end += 1
                    }
                    if pattern.is_match(line) {
                        state.matching_lines += 1;
                        rows.extend(start..end)
                    }
                    start = end;
                }
            }
            rows
        });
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
        if s.hits.count == 0 {
            return "No matches".into();
        }
        if s.filtered.is_some() {
            if s.matching_lines == 1 {
                return "1 matching line".into();
            }
            return format!("{} matching lines", s.matching_lines);
        }
        format!("{} of {}", s.index + 1, s.hits.count)
    }
    pub fn active_row(&self) -> Option<usize> {
        let s = &self.search;
        if s.filtered.is_some() {
            return None;
        }
        let (_, m) = s
            .hits
            .locate(s.pattern.as_ref()?, &self.yaml, Some(s.index), 0)?;
        self.starts
            .partition_point(|&b| b <= m.start)
            .checked_sub(1)
    }
    pub fn advance(&mut self, previous: bool) {
        let s = &mut self.search;
        let n = s.hits.count;
        if n > 0 && s.filtered.is_none() {
            s.index = (s.index + if previous { n - 1 } else { 1 }) % n;
        }
    }
    fn raw_span(&self, pos: usize) -> Option<(usize, Range<usize>)> {
        let i = if let Some(rows) = &self.search.filtered {
            *rows.get(pos)?
        } else {
            pos
        };
        let start = *self.starts.get(i)?;
        let end = self.starts.get(i + 1).copied().unwrap_or(self.yaml.len());
        Some((i, start..end))
    }
    pub fn raw_row(&self, pos: usize) -> Option<&str> {
        let (_, span) = self.raw_span(pos)?;
        self.yaml.get(span)
    }
    fn span(&self, pos: usize) -> Option<(usize, Range<usize>)> {
        let (i, span) = self.raw_span(pos)?;
        let start = span.start;
        let visible = self.yaml[span].trim_end_matches(['\n', '\r']);
        let line = i + 1 - self.continuations.partition_point(|&c| c <= i);
        Some((line, start..start + visible.len()))
    }
    pub fn line(&self, pos: usize) -> Option<(usize, &str)> {
        let (n, span) = self.span(pos)?;
        Some((n, &self.yaml[span]))
    }
    pub fn syntax(&self, pos: usize) -> impl Iterator<Item = (Range<usize>, Token)> + '_ {
        let span = self.span(pos).map_or(0..0, |(_, range)| range);
        self.syntax
            .get_or_init(|| Syntax::new(&self.yaml))
            .row(span)
    }
    // GPUI needs sorted, non-overlapping byte ranges. A search result
    // replaces the foreground over every token and separator it crosses.
    pub fn paint(
        &self,
        pos: usize,
        hits: Vec<(Range<usize>, bool)>,
    ) -> Vec<(Range<usize>, YamlStyle)> {
        paint_yaml(self.syntax(pos), hits)
    }
    pub fn highlights(&self, pos: usize) -> Vec<(Range<usize>, bool)> {
        let s = &self.search;
        let Some(pattern) = &s.pattern else {
            return vec![];
        };
        let Some((_, span)) = self.span(pos) else {
            return vec![];
        };
        s.hits
            .intersections(pattern, &self.yaml, &span)
            .map(|(i, m)| {
                let active = s.filtered.is_none() && i == s.index;
                (
                    m.start.saturating_sub(span.start)..m.end.min(span.end) - span.start,
                    active,
                )
            })
            .collect()
    }
}

pub fn paint_yaml(
    tokens: impl Iterator<Item = (Range<usize>, Token)>,
    hits: Vec<(Range<usize>, bool)>,
) -> Vec<(Range<usize>, YamlStyle)> {
    let mut tokens = tokens.peekable();
    let mut spans = Vec::new();
    for (hit, active) in hits {
        while let Some((range, color)) = tokens.peek_mut() {
            if range.start >= hit.end {
                break;
            }
            if range.start < hit.start {
                spans.push((
                    range.start..range.end.min(hit.start),
                    YamlStyle::Syntax(*color),
                ));
            }
            if range.end > hit.end {
                range.start = hit.end;
                break;
            }
            tokens.next();
        }
        spans.push((hit, YamlStyle::Match(active)));
    }
    spans.extend(tokens.map(|(range, color)| (range, YamlStyle::Syntax(color))));
    spans
}

//! Rolling UTF-8 output. Keep the same tail limits as PodLogs.tsx.
use std::collections::VecDeque;
#[path = "pod_logs/line.rs"]
mod line;
use line::Line;
#[path = "pod_logs/search.rs"]
mod search;

const LINE_LIMIT: usize = 2000;
const BYTE_LIMIT: usize = 1024 * 1024;
// Bound glyph shaping even if a single log entry fills the entire tail.
const MAX_COLUMNS: usize = 4096;

#[derive(Default)]
pub struct Tail {
    lines: VecDeque<Line>,
    bytes: usize,
    first: usize,
    received: u64,
    search: search::Search,
    wrap_at: Option<usize>,
    // Each matching line contributes one exclusive end, regardless of wrap count.
    ends: VecDeque<(usize, usize)>,
    first_row: usize,
}
impl Tail {
    fn columns(&self) -> usize {
        self.wrap_at.unwrap_or(MAX_COLUMNS)
    }
    pub fn longest(&self) -> usize {
        self.wrap_at.unwrap_or_else(|| {
            self.ends
                .iter()
                .map(|(i, _)| self.lines[i - self.first].raw().len())
                .max()
                .unwrap_or_default()
                .min(MAX_COLUMNS)
        })
    }
    pub fn len(&self) -> usize {
        self.ends.back().map_or(0, |(_, end)| end - self.first_row)
    }
    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }
    pub fn text(&self) -> String {
        self.ends
            .iter()
            .map(|(id, _)| self.lines[id - self.first].raw())
            .collect()
    }
    /// Absolute start of the retained tail. Eviction invalidates display coordinates.
    pub fn offset(&self) -> u64 {
        self.received - self.bytes as u64
    }
    pub fn raw_row(&self, pos: usize) -> Option<&str> {
        let (i, mut span) = self.row_span(pos)?;
        let line = &self.lines[i];
        if span.end == line.visible().len() {
            span.end = line.raw().len();
        }
        line.raw().get(span)
    }
    pub fn row(&self, pos: usize) -> Option<&str> {
        let (i, span) = self.row_span(pos)?;
        Some(&self.lines[i].visible()[span])
    }
    fn row_span(&self, pos: usize) -> Option<(usize, std::ops::Range<usize>)> {
        if pos >= self.len() {
            return None;
        }
        let absolute = self.first_row + pos;
        let i = self.ends.partition_point(|(_, end)| *end <= absolute);
        let start = if i == 0 {
            self.first_row
        } else {
            self.ends[i - 1].1
        };
        let id = self.ends[i].0 - self.first;
        Some((id, self.lines[id].span(absolute - start, self.columns())))
    }
    pub fn wrap(&mut self, columns: Option<usize>) -> bool {
        let columns = columns.map(|n| n.clamp(1, MAX_COLUMNS));
        if self.wrap_at == columns {
            return false;
        }
        self.wrap_at = columns;
        self.reindex(self.first);
        true
    }
    /// Return whether the viewport should follow this update. A Find stays in context.
    pub fn append(&mut self, chunk: &str) -> bool {
        if chunk.is_empty() {
            return false;
        }
        let anchor = self.anchor();
        self.received += chunk.len() as u64;
        // A single oversized packet replaces the entire previous window.
        let chunk = if chunk.len() >= BYTE_LIMIT {
            self.lines.clear();
            self.ends.clear();
            self.first = 0;
            self.first_row = 0;
            self.bytes = 0;
            &chunk[chunk.ceil_char_boundary(chunk.len() - BYTE_LIMIT)..]
        } else {
            chunk
        };
        let mut changed = self.first + self.lines.len();
        if self.lines.back().is_some_and(|l| !l.raw().ends_with('\n')) {
            changed -= 1
        }
        for part in chunk.split_inclusive('\n') {
            if let Some(line) = self.lines.back_mut()
                && !line.raw().ends_with('\n')
            {
                line.extend(part, &self.search);
            } else {
                let mut next = if self.lines.len() == LINE_LIMIT {
                    let expired = self.lines.pop_front().unwrap();
                    self.bytes -= expired.raw().len();
                    self.first += 1;
                    expired
                } else {
                    Line::default()
                };
                next.reset(part);
                self.lines.push_back(next)
            }
            self.bytes += part.len();
        }
        // A packet with many short lines should trim the prefix and rebase its
        // match offsets only once. The line count is bounded throughout.
        while self.bytes > BYTE_LIMIT {
            let excess = self.bytes.saturating_sub(BYTE_LIMIT);
            let front = self.lines.front_mut().unwrap();
            if excess < front.raw().len() {
                self.bytes -= front.trim(excess, &self.search);
                if !front.raw().is_empty() {
                    changed = self.first;
                    break;
                }
            }
            self.bytes -= self.lines.pop_front().unwrap().raw().len();
            self.first += 1;
        }
        self.reindex(changed.max(self.first));
        self.search.filter
            || self.search.query.is_empty()
            || (self.anchor().is_some() && self.anchor() != anchor)
    }
    fn reindex(&mut self, mut changed: usize) {
        while self.ends.front().is_some_and(|r| r.0 < self.first) {
            self.first_row = self.ends.pop_front().unwrap().1;
        }
        while self.ends.back().is_some_and(|r| r.0 >= changed) {
            self.ends.pop_back();
        }
        // Rebase occasionally so multi-day browser streams stay within 32-bit offsets.
        if self.first > 1 << 26 || self.first_row > 1 << 26 {
            self.ends.clear();
            self.first = 0;
            self.first_row = 0;
            changed = 0;
        }
        let mut end = self.ends.back().map_or(self.first_row, |r| r.1);
        let columns = self.columns();
        for id in changed..self.first + self.lines.len() {
            let line = &mut self.lines[id - self.first];
            if let Some(pattern) = &self.search.pattern
                && line.hits.is_none()
            {
                line.hits = Some(Box::new(search::Hits::new(pattern, line.visible())));
            }
            if self.search.filter
                && !self.search.query.is_empty()
                && line.hits.as_ref().is_none_or(|h| h.count == 0)
            {
                continue;
            }
            end += line.row_count(columns);
            self.ends.push_back((id, end));
        }
        self.reconcile();
    }
}

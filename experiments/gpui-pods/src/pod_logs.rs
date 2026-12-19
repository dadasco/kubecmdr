//! Rolling UTF-8 output. Keep the same tail limits as PodLogs.tsx.
use std::{collections::VecDeque, ops::Range};

const LINE_LIMIT: usize = 2000;
// Bound glyph shaping even if a single log entry fills the entire tail.
const MAX_COLUMNS: usize = 4096;
const BYTE_LIMIT: usize = 1024 * 1024;

#[derive(Default)]
pub struct Tail {
    lines: VecDeque<String>,
    bytes: usize,
    first: usize,
    query: String,
    wrap_at: Option<usize>,
    rows: VecDeque<(usize, Range<usize>)>,
}
impl Tail {
    pub fn longest(&self) -> usize {
        self.wrap_at.unwrap_or_else(|| {
            self.lines
                .iter()
                .map(String::len)
                .max()
                .unwrap_or_default()
                .min(MAX_COLUMNS)
        })
    }
    pub fn len(&self) -> usize {
        self.rows.len()
    }
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
    pub fn text(&self) -> String {
        // Each visible logical line has exactly one initial span.
        self.rows
            .iter()
            .filter(|(_, r)| r.start == 0)
            .map(|(id, _)| self.lines[id - self.first].as_str())
            .collect()
    }
    pub fn row(&self, pos: usize) -> Option<&str> {
        let (id, span) = self.rows.get(pos)?;
        self.lines
            .get(id.checked_sub(self.first)?)?
            .get(span.clone())
    }
    pub fn filter(&mut self, query: &str) {
        let query = query.to_lowercase();
        if self.query != query {
            self.query = query;
            self.reindex(self.first)
        }
    }
    pub fn wrap(&mut self, columns: Option<usize>) -> bool {
        let columns = columns.map(|n| n.max(1));
        if self.wrap_at != columns {
            self.wrap_at = columns;
            self.reindex(self.first);
            return true;
        }
        false
    }
    pub fn append(&mut self, chunk: &str) {
        if chunk.is_empty() {
            return;
        }
        let mut changed = self.first + self.lines.len();
        if self.lines.back().is_some_and(|line| !line.ends_with('\n')) {
            changed -= 1
        }
        for part in chunk.split_inclusive('\n') {
            if let Some(last) = self.lines.back_mut()
                && !last.ends_with('\n')
            {
                last.push_str(part);
            } else {
                self.lines.push_back(part.to_owned());
            }
            self.bytes += part.len();
            while self.lines.len() > LINE_LIMIT || self.bytes > BYTE_LIMIT {
                let within_limit = self.lines.len() <= LINE_LIMIT;
                let Some(line) = self.lines.front_mut() else {
                    break;
                };
                let excess = self.bytes.saturating_sub(BYTE_LIMIT);
                if within_limit && excess < line.len() {
                    let cut = line.ceil_char_boundary(excess);
                    self.bytes -= cut;
                    line.drain(..cut);
                    if line.capacity() > BYTE_LIMIT * 2 {
                        line.shrink_to_fit()
                    }
                    if !line.is_empty() {
                        changed = self.first;
                        break;
                    }
                }
                self.bytes -= self.lines.pop_front().unwrap().len();
                self.first += 1;
            }
        }
        self.reindex(changed.max(self.first));
    }

    fn reindex(&mut self, changed: usize) {
        while self.rows.front().is_some_and(|r| r.0 < self.first) {
            self.rows.pop_front();
        }
        while self.rows.back().is_some_and(|r| r.0 >= changed) {
            self.rows.pop_back();
        }
        for id in changed..self.first + self.lines.len() {
            let line = self.lines[id - self.first].trim_end_matches(['\n', '\r']);
            if !self.query.is_empty() && !line.to_lowercase().contains(&self.query) {
                continue;
            }
            let mut start = 0;
            let cols = self.wrap_at.unwrap_or(MAX_COLUMNS);
            if line.len() > cols {
                if line.is_ascii() {
                    while line.len() - start > cols {
                        self.rows.push_back((id, start..start + cols));
                        start += cols
                    }
                } else {
                    for (end, _) in line.char_indices().step_by(cols).skip(1) {
                        self.rows.push_back((id, start..end));
                        start = end;
                    }
                }
            }
            self.rows.push_back((id, start..line.len()));
        }
    }
}

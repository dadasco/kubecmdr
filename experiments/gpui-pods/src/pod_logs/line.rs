//! Byte offsets for logical lines. ASCII rows need no per-row allocation.
use std::collections::VecDeque;
use unicode_width::UnicodeWidthChar;

#[derive(Default)]
pub(super) struct Line {
    body: String,
    start: usize,
    pub hits: Option<Box<super::search::Hits>>,
    unicode: Option<Box<Unicode>>,
}

#[derive(Default)]
struct Unicode {
    columns: usize,
    scanned: usize,
    used: usize,
    // Unwrapped rows are fixed-size shaping chunks measured from the retained start.
    skipped: usize,
    // Absolute byte offsets in Line::body keep the surviving rows stable on eviction.
    breaks: VecDeque<usize>,
}
impl Unicode {
    fn trim(&mut self, start: usize, removed: &str) {
        let cut = removed.len();
        if self.columns == super::MAX_COLUMNS {
            self.skipped = (self.skipped + removed.chars().count()) % self.columns;
        }
        while self
            .breaks
            .front()
            .is_some_and(|&offset| offset <= start + cut)
        {
            self.breaks.pop_front();
        }
        if self.breaks.is_empty() {
            // Eviction reached the row being assembled. Recount that row only.
            self.scanned = 0;
            self.used = 0;
            self.skipped = 0;
        } else {
            self.scanned -= cut;
        }
    }

    fn index(&mut self, text: &str, start: usize, columns: usize) {
        if self.columns != columns || self.scanned > text.len() {
            self.columns = columns;
            self.scanned = 0;
            self.used = 0;
            self.skipped = 0;
            self.breaks.clear();
        }
        // Streaming often appends to the last row. Only scan the new bytes.
        for (byte, ch) in text[self.scanned..].char_indices() {
            let width = if columns == super::MAX_COLUMNS {
                // In unwrapped mode this is a shaping limit in characters.
                1
            } else {
                ch.width().unwrap_or(1).max(1)
            };
            if self.used != 0 && self.used + width > columns {
                self.breaks.push_back(start + self.scanned + byte);
                self.used = 0;
            }
            self.used += width;
        }
        self.scanned = text.len();
    }
}
impl Line {
    pub fn reset(&mut self, part: &str) {
        // Reuse ordinary line allocations without keeping outsize records alive.
        if self.body.capacity() > 256.max(part.len() * 2) {
            self.body = String::new()
        } else {
            self.body.clear()
        }
        self.start = 0;
        self.unicode = None;
        self.append(part);
    }
    pub fn raw(&self) -> &str {
        &self.body[self.start..]
    }
    pub fn visible(&self) -> &str {
        self.raw().trim_end_matches(['\n', '\r'])
    }
    pub fn extend(&mut self, part: &str, search: &super::search::Search) {
        let Some(mut hits) = self.hits.take() else {
            self.append(part);
            return;
        };
        let old = self.visible().len();
        self.append(part);
        if let Some(pattern) = &search.pattern {
            hits.extend(pattern, self.visible(), old, search.query.len());
            self.hits = Some(hits);
        }
    }
    pub fn append(&mut self, part: &str) {
        self.hits = None;
        if self.unicode.is_none() && !part.is_ascii() {
            self.unicode = Some(Box::default());
        }
        self.body.push_str(part)
    }
    pub fn trim(&mut self, excess: usize, search: &super::search::Search) -> usize {
        let cut = self.raw().ceil_char_boundary(excess);
        if let Some(mut hits) = self.hits.take()
            && let Some(pattern) = &search.pattern
            && hits.trim(pattern, self.visible(), cut)
        {
            self.hits = Some(hits);
        }
        if let Some(u) = self.unicode.as_mut() {
            u.trim(self.start, &self.body[self.start..self.start + cut]);
        }
        self.start += cut;
        // Move the surviving bytes only after a substantial fraction has expired.
        if self.start >= self.raw().len().max(16384) {
            let mut next = Line::default();
            next.append(self.raw());
            next.hits = self.hits.take();
            *self = next;
        }
        cut
    }
    pub fn row_count(&mut self, cols: usize) -> usize {
        let line = self.body[self.start..].trim_end_matches(['\n', '\r']);
        if let Some(u) = &mut self.unicode {
            u.index(line, self.start, cols);
            u.breaks.len() + 1 - usize::from(u.skipped > 0 && u.used <= u.skipped)
        } else {
            line.len().div_ceil(cols).max(1)
        }
    }
    pub fn row_for_byte(&self, byte: usize, cols: usize) -> usize {
        self.unicode.as_ref().map_or_else(
            || byte / cols,
            |u| {
                let pos = self.start + byte;
                let row = u.breaks.partition_point(|&start| start <= pos);
                if u.skipped > 0
                    && row > 0
                    && self.body[u.breaks[row - 1]..pos].chars().count() < u.skipped
                {
                    row - 1
                } else {
                    row
                }
            },
        )
    }
    pub fn span(&self, offset: usize, cols: usize) -> std::ops::Range<usize> {
        let end = self.visible().len();
        if let Some(u) = &self.unicode {
            let boundary = |index: usize| {
                let Some(&next) = u.breaks.get(index) else {
                    return end;
                };
                let byte = next - self.start;
                if u.skipped == 0 {
                    return byte;
                }
                // Resolve only the requested shaping chunk, never the entire retained line.
                self.visible()[byte..]
                    .char_indices()
                    .nth(u.skipped)
                    .map_or(end, |(extra, _)| byte + extra)
            };
            offset.checked_sub(1).map_or(0, boundary)..boundary(offset)
        } else {
            offset * cols..((offset + 1) * cols).min(end)
        }
    }
}

//! Byte offsets for logical lines. ASCII rows need no per-row allocation.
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
    // UTF-8 byte offsets of all rows after the first.
    breaks: Vec<usize>,
}
impl Unicode {
    fn index(&mut self, text: &str, columns: usize) {
        if self.columns != columns || self.scanned > text.len() {
            self.columns = columns;
            self.scanned = 0;
            self.used = 0;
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
                self.breaks.push(self.scanned + byte);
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
            // The retained prefix now starts at column zero.
            u.columns = 0;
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
            u.index(line, cols);
            u.breaks.len() + 1
        } else {
            line.len().div_ceil(cols).max(1)
        }
    }
    pub fn row_for_byte(&self, byte: usize, cols: usize) -> usize {
        self.unicode.as_ref().map_or_else(
            || byte / cols,
            |u| u.breaks.partition_point(|&start| start <= byte),
        )
    }
    pub fn span(&self, offset: usize, cols: usize) -> std::ops::Range<usize> {
        let end = self.visible().len();
        if let Some(u) = &self.unicode {
            let start = if offset == 0 { 0 } else { u.breaks[offset - 1] };
            start..u.breaks.get(offset).copied().unwrap_or(end)
        } else {
            offset * cols..((offset + 1) * cols).min(end)
        }
    }
}

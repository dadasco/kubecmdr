//! Byte offsets for long logical lines. Only non-ASCII text needs character checkpoints.
const STRIDE: usize = 128;

#[derive(Default)]
pub(super) struct Line {
    body: String,
    start: usize,
    pub hits: Option<Box<super::search::Hits>>,
    // ASCII offsets are already byte offsets. Store sparse offsets only for other text.
    unicode: Option<Box<Unicode>>,
}

#[derive(Default)]
struct Unicode {
    skipped: usize,
    chars: usize,
    offsets: Vec<usize>,
}
impl Unicode {
    fn append(&mut self, base: usize, s: &str) {
        for (byte, _) in s.char_indices() {
            if self.chars % STRIDE == 0 {
                self.offsets.push(base + byte)
            }
            self.chars += 1;
        }
    }
    fn byte(&self, body: &str, pos: usize) -> usize {
        let absolute = self.skipped + pos;
        if absolute >= self.chars {
            return body.len();
        }
        let byte = self.offsets[absolute / STRIDE];
        byte + body[byte..]
            .char_indices()
            .nth(absolute % STRIDE)
            .unwrap()
            .0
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
            let mut u = Unicode::default();
            u.append(0, &self.body);
            u.skipped = self.start;
            self.unicode = Some(Box::new(u));
        }
        if let Some(u) = self.unicode.as_mut() {
            u.append(self.body.len(), part)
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
            u.skipped += self.body[self.start..self.start + cut].chars().count();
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
    pub fn row_count(&self, cols: usize) -> usize {
        let visible = self.visible().len();
        let count = self.unicode.as_ref().map_or(visible, |u| {
            u.chars - u.skipped - (self.raw().len() - visible)
        });
        count.div_ceil(cols).max(1)
    }
    pub fn span(&self, offset: usize, cols: usize) -> std::ops::Range<usize> {
        let line = self.visible();
        if line.len() <= cols {
            return 0..line.len();
        }
        let at = |n: usize| {
            self.unicode
                .as_ref()
                .map_or(n, |u| u.byte(&self.body, n) - self.start)
        };
        at(offset * cols)..at((offset + 1) * cols).min(line.len())
    }
}

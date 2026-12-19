//! Byte offsets for long logical lines. Only non-ASCII text needs character checkpoints.
const STRIDE: usize = 128;

#[derive(Default)]
pub(super) struct Line {
    body: String,
    start: usize,
    pub matched: Option<bool>,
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
    pub fn append(&mut self, part: &str) {
        self.matched = None;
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
    pub fn trim(&mut self, excess: usize) -> usize {
        self.matched = None;
        let cut = self.raw().ceil_char_boundary(excess);
        if let Some(u) = self.unicode.as_mut() {
            u.skipped += self.body[self.start..self.start + cut].chars().count();
        }
        self.start += cut;
        // Move the surviving bytes only after a substantial fraction has expired.
        if self.start >= self.raw().len().max(16384) {
            let mut next = Line::default();
            next.append(self.raw());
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
    pub fn row(&self, offset: usize, cols: usize) -> &str {
        let line = self.visible();
        if line.len() <= cols {
            return line;
        }
        let at = |n: usize| {
            self.unicode
                .as_ref()
                .map_or(n, |u| u.byte(&self.body, n) - self.start)
        };
        &line[at(offset * cols)..at((offset + 1) * cols).min(line.len())]
    }
}

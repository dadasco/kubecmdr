//! Literal search with Unicode simple case folding. All offsets are original UTF-8 bytes.
use regex::{Regex, RegexBuilder};
use std::ops::Range;

// Keep one checkpoint per group of hits, even for a million identical bytes.
// Bound both the number of matches and the gap we rescan for a visible row.
struct Block {
    first: usize,
    span: Range<usize>,
}
#[derive(Default)]
pub(crate) struct Hits {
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
    pub fn intersections<'a>(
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

    pub fn locate(
        &self,
        pattern: &Regex,
        text: &str,
        index: Option<usize>,
        anchor: usize,
    ) -> Option<(usize, Range<usize>)> {
        let block = if let Some(n) = index {
            if n >= self.count {
                return None;
            }
            self.blocks.partition_point(|b| b.first <= n) - 1
        } else {
            self.blocks.partition_point(|b| b.span.end <= anchor)
        };
        self.ranges(pattern, text, block, usize::MAX)
            .find(|(n, m)| index.map_or(m.start >= anchor, |want| *n == want))
    }
}
pub(crate) fn pattern(query: &str, sensitive: bool) -> Option<Regex> {
    if query.is_empty() || query.len() > 4096 || query.contains(['\n', '\r']) {
        return None;
    }
    RegexBuilder::new(&regex::escape(query))
        .case_insensitive(!sensitive)
        .build()
        .ok()
}

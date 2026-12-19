//! Byte offsets for a virtual multiline input. Keep only the changed bytes in undo history.
use std::{collections::VecDeque, ops::Range};

struct Change {
    at: usize,
    before: String,
    after: String,
}
impl Change {
    fn size(&self) -> usize {
        self.before.len() + self.after.len()
    }
}

pub struct Buffer {
    starts: Vec<usize>,
    end: usize,
    history: VecDeque<Change>,
    cursor: usize,
    bytes: usize,
}
impl Buffer {
    pub fn new(text: &str) -> Self {
        Self {
            starts: std::iter::once(0)
                .chain(text.match_indices('\n').map(|(i, _)| i + 1))
                .collect(),
            end: text.len(),
            history: Default::default(),
            cursor: 0,
            bytes: 0,
        }
    }
    pub fn len(&self) -> usize {
        self.starts.len()
    }
    pub fn line(&self, at: usize) -> usize {
        self.starts.partition_point(|&i| i <= at) - 1
    }
    pub fn range(&self, row: usize) -> Range<usize> {
        self.starts[row]..self.starts.get(row + 1).map_or(self.end, |i| i - 1)
    }
    pub fn indent(&self, text: &str, at: usize) -> String {
        let prefix = &text[self.starts[self.line(at)]..at];
        format!(
            "\n{}",
            &prefix[..prefix.len() - prefix.trim_start_matches(' ').len()]
        )
    }
    pub fn vertical(&self, text: &str, at: usize, up: bool) -> usize {
        let row = self.line(at);
        let col = text[self.starts[row]..at].chars().count();
        let other = if up {
            row.saturating_sub(1)
        } else {
            (row + 1).min(self.len() - 1)
        };
        self.offset(text, other, col)
    }
    pub(super) fn offset(&self, text: &str, row: usize, col: usize) -> usize {
        let line = self.range(row);
        text[line.clone()]
            .char_indices()
            .nth(col)
            .map_or(line.end, |(i, _)| line.start + i)
    }
    fn edit(&mut self, text: &mut String, r: Range<usize>, s: &str) -> usize {
        let start = self.line(r.start) + 1;
        let end = self.line(r.end) + 1;
        for i in &mut self.starts[end..] {
            *i = *i - r.len() + s.len();
        }
        self.starts.splice(
            start..end,
            s.match_indices('\n').map(|(i, _)| r.start + i + 1),
        );
        let next = r.start + s.len();
        text.replace_range(r, s);
        self.end = text.len();
        next
    }
    pub fn replace(&mut self, text: &mut String, r: Range<usize>, s: &str) -> Option<usize> {
        if (text.len() - r.len()).saturating_add(s.len()) > super::MAX_BYTES {
            return None;
        }
        for old in self.history.drain(self.cursor..) {
            self.bytes -= old.size()
        }
        let change = Change {
            at: r.start,
            before: text[r.clone()].to_owned(),
            after: s.to_owned(),
        };
        self.bytes += change.size();
        self.history.push_back(change);
        while self.history.len() > 512 || self.bytes > 2 * super::MAX_BYTES {
            self.bytes -= self.history.pop_front().unwrap().size()
        }
        self.cursor = self.history.len();
        Some(self.edit(text, r, s))
    }
    pub fn undo(&mut self, text: &mut String, redo: bool) -> Option<usize> {
        let index = if redo {
            self.cursor
        } else {
            self.cursor.checked_sub(1)?
        };
        let change = self.history.get(index)?;
        let (old, new) = if redo {
            (&change.before, &change.after)
        } else {
            (&change.after, &change.before)
        };
        self.cursor = index + usize::from(redo);
        Some(self.edit(text, change.at..change.at + old.len(), &new.clone()))
    }
}

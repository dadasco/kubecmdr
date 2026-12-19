//! Selection endpoints are (display row, UTF-8 byte), independent of the viewport.
type Position = (usize, usize);

#[derive(Clone, Copy)]
pub struct Span {
    start: Position,
    end: Position,
}

impl Span {
    /// Pin the last byte even when the final line is still streaming.
    pub fn all<'a>(rows: usize, raw: impl FnOnce(usize) -> Option<&'a str>) -> Option<Self> {
        let last = rows.checked_sub(1)?;
        Some(Self::new((0, 0), (last, raw(last)?.len())))
    }

    pub fn new(anchor: Position, head: Position) -> Self {
        Self {
            start: anchor.min(head),
            end: anchor.max(head),
        }
    }

    pub fn range(self, row: usize, len: usize) -> Option<std::ops::Range<usize>> {
        if row < self.start.0 || row > self.end.0 {
            return None;
        }
        let start = if row == self.start.0 { self.start.1 } else { 0 };
        let end = if row == self.end.0 { self.end.1 } else { len };
        (start < end).then_some(start..end)
    }

    // Only the source knows whether a display row ends with a real newline.
    pub fn text<'a>(self, rows: usize, raw: impl Fn(usize) -> Option<&'a str>) -> Option<String> {
        if self.end.0 >= rows {
            return None;
        }
        let mut text = String::new();
        for row in self.start.0..=self.end.0 {
            let value = raw(row)?;
            if let Some(range) = self.range(row, value.len()) {
                text.push_str(value.get(range)?);
            }
        }
        (!text.is_empty()).then_some(text)
    }
}

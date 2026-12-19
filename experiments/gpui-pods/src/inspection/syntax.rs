//! Color the serialized host text like src/Yaml.tsx. Never deserialize or expand it.
use std::ops::Range;

const MAX_UNITS: usize = 256 * 1024;
const MAX_PARTS: usize = 8000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Token {
    Key,
    String,
    Literal,
    Number,
    Marker,
    Comment,
}

struct Span {
    start: u32,
    end: u32,
    token: Token,
}

#[derive(Default)]
pub(super) struct Syntax(Vec<Span>);

impl Syntax {
    pub fn new(doc: &str) -> Self {
        // React checks String.length. Each UTF-16 code unit needs at most
        // three UTF-8 bytes, so skip counting outside the ambiguous range.
        if doc.len() > 3 * MAX_UNITS
            || (doc.len() > MAX_UNITS && doc.encode_utf16().count() > MAX_UNITS)
        {
            return Self::default();
        }
        let mut spans = Vec::new();
        let mut parts = 0;
        let mut cursor = 0;
        let mut offset = 0;
        let mut state = Scanner::default();
        for line in doc.split_inclusive('\n') {
            let text = line.trim_end_matches(['\n', '\r']);
            let mut start = text.len() - text.trim_start().len();
            if start < text.len() {
                if state.block.is_some_and(|indent| start <= indent) {
                    state.block = None;
                }
                let in_block = state.block.is_some();
                let mut parent = start;
                while start < text.len() {
                    let (end, next, token) = state.scan(text, start, &mut parent, in_block);
                    if start < end {
                        parts += 1 + usize::from(cursor < offset + start);
                        if parts > MAX_PARTS {
                            return Self::default();
                        }
                        cursor = offset + end;
                        spans.push(Span {
                            start: (offset + start) as u32,
                            end: cursor as u32,
                            token,
                        });
                    }
                    start = skip_space(text, next);
                }
            }
            offset += line.len();
        }
        Self(spans)
    }

    pub fn row(&self, range: Range<usize>) -> impl Iterator<Item = (Range<usize>, Token)> + '_ {
        let start = range.start;
        let end = range.end;
        let first = self.0.partition_point(|s| s.end as usize <= start);
        self.0[first..]
            .iter()
            .take_while(move |s| (s.start as usize) < end)
            .map(move |s| {
                let left = (s.start as usize).saturating_sub(start);
                let right = (s.end as usize).min(end) - start;
                (left..right, s.token)
            })
    }
}

#[derive(Default)]
struct Scanner {
    flow: usize,
    block: Option<usize>,
}
impl Scanner {
    // All boundaries are UTF-8 byte indices. The next offset always advances,
    // including across punctuation and incomplete quoted values.
    fn scan(
        &mut self,
        text: &str,
        start: usize,
        parent: &mut usize,
        in_block: bool,
    ) -> (usize, usize, Token) {
        let tail = &text[start..];
        let first = tail.as_bytes()[0];
        if in_block || first == b'#' {
            let token = if in_block {
                Token::String
            } else {
                Token::Comment
            };
            return (text.len(), text.len(), token);
        }
        if first == b'-' && separated(&tail[1..], false) {
            *parent = start;
            return (start + 1, start + 1, Token::Marker);
        }
        if punctuation(first) {
            match first {
                b'[' | b'{' => self.flow += 1,
                b']' | b'}' => self.flow = self.flow.saturating_sub(1),
                _ => {}
            }
            return (start, start + 1, Token::Marker);
        }
        let len = if matches!(first, b'\'' | b'"') {
            quoted_end(tail, first)
        } else {
            plain_end(tail, self.flow > 0)
        };
        let value = tail[..len].trim_end();
        let next = skip_space(text, start + len);
        let end = start + value.len();
        if text.as_bytes().get(next) == Some(&b':') {
            *parent = start;
            return (end, next + 1, Token::Key);
        }
        if block_header(value.as_bytes()) {
            self.block = Some(*parent);
        }
        (end, next, scalar(value))
    }
}
fn skip_space(s: &str, start: usize) -> usize {
    s.len() - s[start..].trim_start().len()
}
fn punctuation(byte: u8) -> bool {
    matches!(byte, b'[' | b']' | b'{' | b'}' | b',')
}
fn separated(rest: &str, flow: bool) -> bool {
    rest.is_empty()
        || rest.starts_with(char::is_whitespace)
        || (flow && punctuation(rest.as_bytes()[0]))
}
fn plain_end(text: &str, flow: bool) -> usize {
    let mut space = false;
    for (i, ch) in text.char_indices() {
        if (flow && ch.is_ascii() && punctuation(ch as u8))
            || (ch == '#' && space)
            || (ch == ':' && separated(&text[i + 1..], flow))
        {
            return i;
        }
        space = ch.is_whitespace();
    }
    text.len()
}
fn quoted_end(s: &str, quote: u8) -> usize {
    let bytes = s.as_bytes();
    let mut i = 1;
    while i < bytes.len() {
        if quote == b'"' && bytes[i] == b'\\' {
            i += 2;
        } else if bytes[i] == quote {
            if quote == b'\'' && bytes.get(i + 1) == Some(&quote) {
                i += 2;
            } else {
                return i + 1;
            }
        } else {
            i += 1;
        }
    }
    s.len()
}
fn block_header(value: &[u8]) -> bool {
    matches!(
        value,
        [b'|' | b'>']
            | [b'|' | b'>', b'+' | b'-' | b'1'..=b'9']
            | [b'|' | b'>', b'+' | b'-', b'1'..=b'9']
            | [b'|' | b'>', b'1'..=b'9', b'+' | b'-']
    )
}
fn scalar(value: &str) -> Token {
    if ["true", "false", "null", "~"]
        .iter()
        .any(|v| value.eq_ignore_ascii_case(v))
    {
        Token::Literal
    } else if value
        .bytes()
        .all(|b| matches!(b, b'0'..=b'9' | b'+' | b'-' | b'.' | b'e' | b'E'))
        && value.parse::<f64>().is_ok()
    {
        Token::Number
    } else {
        Token::String
    }
}

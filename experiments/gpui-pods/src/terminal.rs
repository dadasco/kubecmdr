//! Local TTY protocol. Keep terminal data out of diagnostics and persistent state.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::fmt::Write as _;

mod modes;
mod mouse;
pub use mouse::{Button, Mouse};

const CHUNK: usize = 16 * 1024;
pub const MAX_INPUT: usize = 512 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Connecting,
    Active,
    Draining(Option<i32>),
    Exited(Option<i32>),
    Failed(&'static str),
    Closed,
}
use Phase::*;

#[derive(Default)]
struct Reports(String);
impl vt100::Callbacks for Reports {
    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        first: Option<u8>,
        second: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        if first.is_some() || second.is_some() || self.0.len() > CHUNK {
            return;
        }
        match (params, c) {
            ([[6]], 'n') => {
                let (r, c) = screen.cursor_position();
                let _ = write!(self.0, "\x1b[{};{}R", r + 1, (c + 1).min(screen.size().1));
            }
            ([[5]], 'n') => self.0.push_str("\x1b[0n"),
            _ => {}
        }
    }
}

// vte buffers an entire OSC string before dispatch. Preserve its delimiters but
// discard the body (titles, links and clipboard data) even across frame boundaries.
#[derive(Default)]
enum Filter {
    #[default]
    Text,
    Escape,
    Osc,
}

impl Filter {
    fn retain(&mut self, byte: u8) -> bool {
        use Filter::*;
        *self = match (&*self, byte) {
            (_, 0x1b) => Escape,
            (_, 0x18 | 0x1a) | (Osc, 0x07) => Text,
            (Osc, _) => return false,
            (Escape, b']') => Osc,
            // vte remains in Escape on other C0 controls, DEL and high bytes.
            (Escape, 0..=0x1f | 0x7f..=0xff) => Escape,
            _ => Text,
        };
        true
    }
}

pub fn clipboard_modifier(mac: bool, platform: bool, control: bool, alt: bool) -> bool {
    !alt && if mac { platform } else { control }
}

pub struct Terminal {
    pointer: mouse::Pointer,
    modes: modes::Modes,
    mode_parser: vte::Parser,
    focused: bool,
    filter: Filter,
    parser: vt100::Parser<Reports>,
    connection: String,
    generation: u64,
    sequence: u64,
    id: Option<String>,
    phase: Phase,
    pending: VecDeque<u8>,
    inflight: Option<usize>,
    resize: bool,
    overflow: bool,
    stopped: bool,
}
impl Terminal {
    pub fn new(connection: String, generation: u64) -> Self {
        Self {
            pointer: Default::default(),
            modes: Default::default(),
            mode_parser: vte::Parser::new(),
            focused: false,
            filter: Filter::default(),
            parser: vt100::Parser::new_with_callbacks(24, 80, 2000, Reports::default()),
            connection,
            generation,
            sequence: 1,
            id: None,
            phase: Connecting,
            pending: VecDeque::new(),
            inflight: None,
            resize: false,
            overflow: false,
            stopped: false,
        }
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn open(&self) -> bool {
        matches!(self.phase, Connecting | Active | Draining(_))
    }
    pub fn screen(&self) -> &vt100::Screen {
        self.parser.screen()
    }
    pub fn overflow(&self) -> bool {
        self.overflow
    }
    pub fn scroll(&mut self, rows: i32) {
        let n = self
            .screen()
            .scrollback()
            .saturating_add_signed(rows as isize);
        self.reset_pointer();
        self.parser.screen_mut().set_scrollback(n)
    }
    pub fn resize(&mut self, cols: u16, rows: u16) {
        let (cols, rows) = (cols.clamp(2, 400), rows.clamp(2, 160));
        if self.screen().size() != (rows, cols) {
            self.parser.screen_mut().set_size(rows, cols);
            self.resize = true
        }
    }
    pub fn accept(&mut self, frame: Value) {
        if self.open() && self.receive(frame).is_none() {
            self.fail("")
        }
    }
    fn receive(&mut self, frame: Value) -> Option<()> {
        let id = frame["subscription"].as_str()?;
        if id.is_empty()
            || id.len() > 128
            || frame["generation"] != self.generation
            || frame["sequence"] != self.sequence
            || self.id.as_deref().is_some_and(|s| s != id)
        {
            return None;
        }
        self.sequence = self.sequence.checked_add(1)?;
        let p = &frame["payload"];
        match (self.phase, p["type"].as_str()?) {
            (Connecting, "shellReady") => {
                self.id = Some(id.to_owned());
                self.phase = Active
            }
            (Active, "shellOutput") => {
                let data = p["data"].as_str()?;
                if data.len() > CHUNK.div_ceil(3) * 4 {
                    return None;
                }
                let mut bytes = STANDARD.decode(data).ok()?;
                if bytes.len() > CHUNK {
                    return None;
                }
                bytes.retain(|b| self.filter.retain(*b));
                let mode = self.screen().mouse_protocol_mode();
                let encoding = (self.modes.encoding, self.modes.pixels);
                self.process_output(&bytes);
                if mode != self.screen().mouse_protocol_mode()
                    || encoding != (self.modes.encoding, self.modes.pixels)
                {
                    self.reset_pointer();
                }
                let report = std::mem::take(&mut self.parser.callbacks_mut().0);
                if !report.is_empty() {
                    self.enqueue(report.as_bytes())
                }
            }
            (Active, "shellExit") => {
                let code = match p.get("code")? {
                    Value::Null => None,
                    v => Some(i32::try_from(v.as_i64()?).ok()?),
                };
                self.stop_writes();
                self.phase = Draining(code)
            }
            (Draining(code), "end") => {
                self.phase = Exited(code);
                self.id = None;
            }
            _ => return None,
        }
        Some(())
    }
    fn stop_writes(&mut self) {
        self.stopped = true;
        self.pending = VecDeque::new();
        self.inflight = None;
        self.overflow = false;
    }
    pub fn fail(&mut self, code: &str) {
        if !self.open() {
            return;
        }
        self.stop_writes();
        self.phase = Failed(match code {
            "unauthorized" => "Check cluster credentials or sign in again.",
            "forbidden" => "Kubernetes access denied.",
            "containerUnavailable" => "The container is no longer available or running.",
            "shellUnavailable" => "Container shell unavailable.",
            "shellBusy" => "Shell input is busy.",
            _ => "Container shell disconnected.",
        })
    }
    pub fn close(&mut self) -> Option<Value> {
        self.stop_writes();
        self.phase = Closed;
        Some(json!({"type":"shellClose","connection":self.connection,"shell":self.id.take()?}))
    }
    fn enqueue(&mut self, bytes: &[u8]) {
        if self.phase != Active || self.stopped || bytes.is_empty() {
            return;
        }
        self.overflow = bytes.len() > MAX_INPUT - self.pending.len() - self.inflight.unwrap_or(0);
        if !self.overflow {
            self.pending.extend(bytes)
        }
    }
    pub fn input(&mut self, bytes: &[u8]) {
        self.parser.screen_mut().set_scrollback(0);
        self.enqueue(bytes)
    }
    pub fn paste(&mut self, text: &str) {
        if text.len() > MAX_INPUT {
            self.overflow = true;
            return;
        }
        let mut text = text.replace("\r\n", "\r").replace('\n', "\r");
        if self.screen().bracketed_paste() {
            text = format!("\x1b[200~{}\x1b[201~", text.replace('\x1b', ""));
        }
        self.input(text.as_bytes())
    }
    pub fn next_control(&mut self) -> Option<Value> {
        if self.phase != Active || self.stopped || self.inflight.is_some() {
            return None;
        }
        let id = self.id.as_deref()?;
        if std::mem::take(&mut self.resize) {
            let (rows, cols) = self.screen().size();
            self.inflight = Some(0);
            return Some(
                json!({"type":"shellResize","shell":id,"connection":self.connection,"rows":rows,"cols":cols}),
            );
        }
        let count = self.pending.len().min(CHUNK);
        if count == 0 {
            return None;
        }
        let bytes: Vec<_> = self.pending.drain(..count).collect();
        self.inflight = Some(count);
        Some(
            json!({"type":"shellInput","shell":id,"connection":self.connection,"data":STANDARD.encode(bytes)}),
        )
    }
    pub fn ack(&mut self, r: Result<Value, String>) {
        if self.inflight.take().is_none() {
            return;
        }
        match r {
            Ok(v) if v["type"] == "shellAck" => {}
            Err(code) if code == "shellUnavailable" => self.stop_writes(),
            Err(code) => self.fail(&code),
            _ => self.fail(""),
        }
    }
}

pub fn key(key: &str, ctrl: bool, shift: bool, application: bool) -> Option<String> {
    if ctrl && key.len() == 1 {
        let c = key.as_bytes()[0].to_ascii_uppercase();
        if (b'@'..=b'_').contains(&c) {
            return Some(char::from(c & 31).to_string());
        }
    }
    if ctrl
        && !shift
        && let [c @ b'3'..=b'8'] = key.as_bytes()
    {
        return Some(char::from(if *c == b'8' { 127 } else { c - b'3' + 27 }).to_string());
    }
    // Xterm adds one to the Shift (1) and Control (4) modifier bits.
    let modifier = 1 + u8::from(shift) + 4 * u8::from(ctrl);
    let tilde = |number| {
        if modifier == 1 {
            format!("\x1b[{number}~")
        } else {
            format!("\x1b[{number};{modifier}~")
        }
    };
    Some(match key {
        "tab" if !shift => "\t".into(),
        "space" if ctrl => "\0".into(),
        "enter" => "\r".into(),
        "backspace" if ctrl => "\x08".into(),
        "backspace" => "\x7f".into(),
        "escape" => "\x1b".into(),
        "delete" => tilde(3),
        "insert" if !ctrl && !shift => tilde(2),
        "pageup" if !shift => tilde(5),
        "pagedown" if !shift => tilde(6),
        "f5" => tilde(15),
        "f6" => tilde(17),
        "f7" => tilde(18),
        "f8" => tilde(19),
        "f9" => tilde(20),
        "f10" => tilde(21),
        "f11" => tilde(23),
        "f12" => tilde(24),
        other => {
            let suffix = match other {
                "up" => "A",
                "down" => "B",
                "right" => "C",
                "left" => "D",
                "home" => "H",
                "end" => "F",
                "f1" => "P",
                "f2" => "Q",
                "f3" => "R",
                "f4" => "S",
                _ => return None,
            };
            if modifier != 1 {
                format!("\x1b[1;{modifier}{suffix}")
            } else if application || other.starts_with('f') {
                format!("\x1bO{suffix}")
            } else {
                format!("\x1b[{suffix}")
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::Filter;
    #[test]
    fn filter_discards_osc_body_before_parser_buffering() {
        let mut filter = Filter::default();
        let mut kept = |input: &[u8]| {
            input
                .iter()
                .copied()
                .filter(|b| filter.retain(*b))
                .collect::<Vec<_>>()
        };
        assert_eq!(kept(b"start\x1b"), b"start\x1b");
        assert_eq!(kept(b"]52;clipboard;"), b"]");
        for _ in 0..64 {
            assert!(kept(&[b'a'; 16384]).is_empty());
        }
        assert_eq!(kept(b"\x07ok\x1b]title\x1b"), b"\x07ok\x1b]\x1b");
        assert_eq!(kept(b"\\done"), b"\\done");
    }
}

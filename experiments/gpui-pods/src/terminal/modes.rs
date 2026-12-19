//! Track private modes that vt100 does not expose. Use the same streaming
//! parser as the screen so escaped strings and split frames stay in sync.
use super::{CHUNK, Terminal};

#[derive(Default)]
pub(super) struct Modes {
    focus_events: bool,
    report_focus: bool,
}

impl vte::Perform for Modes {
    fn esc_dispatch(&mut self, intermediates: &[u8], ignore: bool, byte: u8) {
        if !ignore && intermediates.is_empty() && byte == b'c' {
            *self = Self::default();
        }
    }

    fn csi_dispatch(
        &mut self,
        params: &vte::Params,
        intermediates: &[u8],
        ignore: bool,
        action: char,
    ) {
        if ignore || intermediates != b"?" || !matches!(action, 'h' | 'l') {
            return;
        }
        for param in params {
            if param == [1004] {
                self.focus_events = action == 'h';
                self.report_focus = self.focus_events;
            }
        }
    }

    fn terminated(&self) -> bool {
        self.report_focus
    }
}

fn focus_report(focused: bool) -> &'static str {
    if focused { "\x1b[I" } else { "\x1b[O" }
}

impl Terminal {
    pub fn set_focused(&mut self, focused: bool) {
        if !focused {
            self.reset_pointer();
        }
        if self.focused != focused && self.modes.focus_events {
            self.enqueue(focus_report(focused).as_bytes());
        }
        self.focused = focused;
    }

    pub(super) fn process_output(&mut self, mut bytes: &[u8]) {
        while !bytes.is_empty() {
            // Stop only for an immediate focus query. Preserve its order
            // relative to vt100's own cursor and device status replies.
            let n = self
                .mode_parser
                .advance_until_terminated(&mut self.modes, bytes);
            self.parser.process(&bytes[..n]);
            bytes = &bytes[n..];
            if std::mem::take(&mut self.modes.report_focus) {
                let report = &mut self.parser.callbacks_mut().0;
                if report.len() < CHUNK {
                    report.push_str(focus_report(self.focused));
                }
            }
        }
    }
}

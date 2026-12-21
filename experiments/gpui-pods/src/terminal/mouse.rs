//! Encode cell or pixel positions for the mouse modes negotiated by the remote TTY.
//! Each terminal owns its gestures. A drag from another pane must never become input.
use super::{Phase, Terminal};
use vt100::{MouseProtocolEncoding as Encoding, MouseProtocolMode as Mode};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left = 0,
    Middle = 1,
    Right = 2,
}

#[derive(Clone, Copy)]
pub enum Mouse {
    Down(Button),
    Up(Button),
    Move(Option<Button>),
    WheelUp,
    WheelDown,
}

#[derive(Default)]
pub(super) struct Pointer {
    held: u8,
    last_move: Option<(u8, u16, u16)>,
}

impl Terminal {
    pub fn tracking_mouse(&self) -> bool {
        self.phase == Phase::Active
            && !self.stopped
            && self.screen().scrollback() == 0
            && self.screen().mouse_protocol_mode() != Mode::None
    }

    pub fn reset_pointer(&mut self) {
        self.pointer = Pointer::default();
    }

    /// Cell-only input cannot represent a position within the cell.
    pub fn mouse(&mut self, action: Mouse, col: u16, row: u16, ctrl: bool, alt: bool) {
        if !self.modes.pixels {
            self.mouse_at(action, (col, row), (0, 0), ctrl, alt);
        }
    }

    /// The view supplies zero-based cells and logical pixels relative to the grid.
    pub fn mouse_at(
        &mut self,
        action: Mouse,
        cell: (u16, u16),
        pixel: (u16, u16),
        ctrl: bool,
        alt: bool,
    ) {
        let (col, row) = cell;
        let (rows, cols) = self.screen().size();
        if !self.tracking_mouse() || row >= rows || col >= cols {
            return;
        }
        let mode = self.screen().mouse_protocol_mode();
        let encoding = self.modes.encoding;
        if mode == Mode::Press && !matches!(action, Mouse::Down(_)) {
            return;
        }
        // The default protocol only has one byte per coordinate. Never wrap
        // a click on a wide terminal onto a different column.
        let (col, row) = if self.modes.pixels {
            pixel
        } else if encoding == Encoding::Default && (col >= 223 || row >= 223) {
            if !matches!(action, Mouse::Up(_)) {
                return;
            }
            // Finish a drag that crossed the legacy protocol's right edge.
            (col.min(222), row.min(222))
        } else {
            (col, row)
        };
        let mut code = match action {
            Mouse::Down(button) => {
                if mode != Mode::Press {
                    self.pointer.held |= 1 << (button as u8);
                }
                button as u8
            }
            Mouse::Up(button) => {
                let mask = 1 << (button as u8);
                if self.pointer.held & mask == 0 {
                    return;
                }
                self.pointer.held &= !mask;
                if encoding == Encoding::Sgr {
                    button as u8
                } else {
                    3
                }
            }
            Mouse::Move(Some(button))
                if matches!(mode, Mode::ButtonMotion | Mode::AnyMotion)
                    && self.pointer.held & (1 << (button as u8)) != 0 =>
            {
                32 | button as u8
            }
            Mouse::Move(None) if mode == Mode::AnyMotion => 35,
            Mouse::Move(_) => return,
            Mouse::WheelUp => 64,
            Mouse::WheelDown => 65,
        };
        if mode != Mode::Press {
            code |= (u8::from(ctrl) << 4) | (u8::from(alt) << 3);
        }
        let motion = matches!(action, Mouse::Move(_)).then_some((code, col, row));
        if motion.is_some() && self.pointer.last_move == motion {
            return;
        }
        self.pointer.last_move = motion;
        match encoding {
            Encoding::Sgr => {
                let suffix = if matches!(action, Mouse::Up(_)) {
                    'm'
                } else {
                    'M'
                };
                let base = u16::from(!self.modes.pixels);
                self.enqueue(
                    format!("\x1b[<{code};{};{}{suffix}", col + base, row + base).as_bytes(),
                )
            }
            Encoding::Default => {
                self.enqueue(&[27, b'[', b'M', 32 + code, 33 + col as u8, 33 + row as u8])
            }
            Encoding::Utf8 => {
                // Screen dimensions are clamped to 400 × 160 cells.
                let x = char::from_u32(u32::from(col) + 33).unwrap();
                let y = char::from_u32(u32::from(row) + 33).unwrap();
                self.enqueue(format!("\x1b[M{}{x}{y}", char::from(code + 32)).as_bytes())
            }
        }
    }
}

//! Fixed cell rendering and input for one terminal. The PTY owns local echo.
use super::*;
use gpui_pods::terminal::{Button, Mouse};
use std::ops::Range;
use vt100::Color;

use crate::style::console::{BACK, CELL, FONT, FOREGROUND, RADIUS, SIZE};
const ROW: f32 = 14.;
const PALETTE: [u32; 16] = [
    0x29252f, 0xe77875, 0x88cc98, 0xeac079, 0x85afff, 0xd18cda, 0x77c8ce, 0xe7dfe1, 0x877b8a,
    0xff9790, 0xacf2bc, 0xffdb94, 0xafcfff, 0xf3affc, 0x92eef6, 0xffffff,
];
fn color(c: Color, default: u32) -> u32 {
    match c {
        Color::Default => default,
        Color::Rgb(r, g, b) => u32::from_be_bytes([0, r, g, b]),
        Color::Idx(i @ 0..=15) => PALETTE[i as usize],
        Color::Idx(i @ 232..) => u32::from(i - 232) * 0x0a0a0a + 0x080808,
        Color::Idx(i) => {
            let v = i - 16;
            let channel = |n: u8| match n % 6 {
                0 => 0,
                c => 55 + 40 * c,
            };
            u32::from_be_bytes([0, channel(v / 36), channel(v / 6), channel(v)])
        }
    }
}

impl Tab {
    fn cursor(&self) -> Point<Pixels> {
        let (r, c) = self.term.screen().cursor_position();
        self.bounds.origin + point(px(f32::from(c) * CELL), px(f32::from(r) * ROW))
    }
    fn index(&self, p: Point<Pixels>) -> usize {
        let (rows, cols) = self.term.screen().size();
        let delta = p - self.bounds.origin;
        let x = (f32::from(delta.x) / CELL)
            .round()
            .clamp(0., f32::from(cols)) as usize;
        let y = (f32::from(delta.y) / ROW)
            .floor()
            .clamp(0., f32::from(rows - 1)) as usize;
        y * usize::from(cols) + x
    }
    fn selection(&self) -> Range<usize> {
        let (a, b) = self.selection.unwrap_or_default();
        a.min(b)..a.max(b)
    }
    fn copy(&self, cx: &mut Context<Self>) {
        let s = self.term.screen();
        let cols = usize::from(s.size().1);
        let mut text = String::new();
        let range = self.selection();
        for n in range.clone() {
            if n > range.start && n % cols == 0 && !s.row_wrapped((n / cols - 1) as u16) {
                text.truncate(text.trim_end_matches(' ').len());
                text.push('\n')
            }
            if let Some(cell) = s.cell((n / cols) as u16, (n % cols) as u16)
                && !cell.is_wide_continuation()
            {
                if cell.has_contents() {
                    text.push_str(cell.contents())
                } else {
                    text.push(' ')
                }
            }
        }
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text.trim_end_matches(' ').into()))
        }
    }
    fn keyboard(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let m = k.modifiers;
        let key = k.key.as_str();
        let clipboard = gpui_pods::terminal::clipboard_modifier(
            cx.platform_info().is_mac(),
            m.platform,
            m.control,
            m.alt,
        );
        if key == "tab" && (m.shift || self.term.phase() != Phase::Active) {
            if m.shift {
                w.focus_prev(cx)
            } else {
                w.focus_next(cx)
            }
        } else if key == "c" && clipboard && !self.selection().is_empty() {
            self.copy(cx)
        } else if self.term.phase() != Phase::Active {
            // Never retain keystrokes while connecting or after exit.
        } else if key == "v" && clipboard {
            #[cfg(target_family = "wasm")]
            return;
            #[cfg(not(target_family = "wasm"))]
            if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
                self.term.paste(&text)
            }
        } else if m.platform || m.alt || !self.marked.is_empty() {
            return;
        } else if m.shift && matches!(key, "pageup" | "pagedown") {
            let step = i32::from(self.term.screen().size().0) - 1;
            self.term.scroll(if key == "pageup" { step } else { -step });
            self.selection = None;
        } else if let Some(data) = gpui_pods::terminal::key(
            key,
            m.control,
            m.shift,
            self.term.screen().application_cursor(),
        ) {
            self.selection = None;
            self.term.input(data.as_bytes())
        } else {
            // Text arrives through EntityInputHandler, including non-US layouts.
            return;
        }
        cx.stop_propagation();
        self.flush(cx);
        cx.notify()
    }
    fn report(
        &mut self,
        action: Mouse,
        position: Point<Pixels>,
        modifiers: Modifiers,
        cx: &mut Context<Self>,
    ) {
        let delta = position - self.bounds.origin;
        let (rows, cols) = self.term.screen().size();
        let x = (f32::from(delta.x) as u16).min((f32::from(cols) * CELL) as u16 - 1);
        let y = (f32::from(delta.y) as u16).min((f32::from(rows) * ROW) as u16 - 1);
        let cell = ((f32::from(x) / CELL) as u16, (f32::from(y) / ROW) as u16);
        let overflow = self.term.overflow();
        self.term
            .mouse_at(action, cell, (x, y), modifiers.control, modifiers.alt);
        self.flush(cx);
        if overflow != self.term.overflow() {
            cx.notify();
        }
    }
    fn down(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(button) = button(e.button) else {
            return;
        };
        w.focus(&self.focus, cx);
        if self.term.tracking_mouse() && !e.modifiers.shift {
            self.selection = None;
            self.report(Mouse::Down(button), e.position, e.modifiers, cx);
        } else if e.button == MouseButton::Left {
            let n = self.index(e.position);
            self.selection = Some((n, n));
        }
        cx.notify();
    }
    fn release(&mut self, e: &MouseUpEvent, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(button) = button(e.button)
            && self.focus.is_focused(w)
            && self.term.tracking_mouse()
        {
            self.report(Mouse::Up(button), e.position, e.modifiers, cx);
        }
    }
    fn motion(&mut self, e: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        if !self.focus.is_focused(w) {
            return;
        }
        if e.dragging()
            && let Some((a, _)) = self.selection
        {
            self.selection = Some((a, self.index(e.position)));
            cx.notify();
        } else if self.term.tracking_mouse() && !e.modifiers.shift {
            let pressed = e.pressed_button.and_then(button);
            self.report(Mouse::Move(pressed), e.position, e.modifiers, cx);
        }
    }
    fn wheel(&mut self, e: &ScrollEvent, w: &mut Window, cx: &mut Context<Self>) {
        let dy = f32::from(e.delta.pixel_delta(px(ROW)).y);
        if dy == 0. {
            return;
        }
        if self.term.tracking_mouse() && !e.modifiers.shift {
            if self.focus.is_focused(w) {
                self.report(
                    if dy > 0. {
                        Mouse::WheelUp
                    } else {
                        Mouse::WheelDown
                    },
                    e.position,
                    e.modifiers,
                    cx,
                );
            }
        } else {
            self.term.scroll((dy / ROW).round() as i32);
            self.selection = None;
            cx.notify();
        }
        cx.stop_propagation();
    }
    fn paint(&mut self, b: Bounds<Pixels>, w: &mut Window, cx: &mut Context<Self>) {
        self.bounds = b;
        let cols = (f32::from(b.size.width) / CELL) as u16;
        let rows = (f32::from(b.size.height) / ROW) as u16;
        if self.term.phase() == Phase::Active && cols >= 2 && rows >= 2 {
            self.term.resize(cols, rows);
            self.flush(cx);
        }
        let active = self.focus.is_focused(w);
        if active && self.term.phase() == Phase::Active {
            w.handle_input(&self.focus, ElementInputHandler::new(b, cx.entity()), cx)
        }
        let s = self.term.screen();
        let (rows, cols) = s.size();
        let selected = self.selection();
        let cursor = s.cursor_position();
        let style = w.text_style();
        for r in 0..rows {
            for c in 0..cols {
                let Some(cell) = s.cell(r, c) else { continue };
                let index = usize::from(r) * usize::from(cols) + usize::from(c);
                let caret = cursor == (r, c)
                    && active
                    && !s.hide_cursor()
                    && s.scrollback() == 0
                    && self.term.phase() == Phase::Active;
                let highlight = selected.contains(&index);
                if !caret
                    && !highlight
                    && !cell.has_contents()
                    && !cell.inverse()
                    && cell.bgcolor() == Color::Default
                {
                    continue;
                }
                let pos = b.origin + point(px(f32::from(c) * CELL), px(f32::from(r) * ROW));
                let mut fg = color(cell.fgcolor(), FOREGROUND);
                let mut bg = color(cell.bgcolor(), BACK);
                if cell.inverse() {
                    std::mem::swap(&mut fg, &mut bg)
                }
                if highlight {
                    bg = 0x655076
                }
                if caret {
                    bg = PEACH;
                    fg = CHROME
                }
                if bg != BACK {
                    w.paint_quad(fill(Bounds::new(pos, size(px(CELL), px(ROW))), rgb(bg)))
                }
                if cell.is_wide_continuation() {
                    continue;
                }
                let content = if caret && !self.marked.is_empty() {
                    &self.marked
                } else {
                    cell.contents()
                };
                if content.is_empty() {
                    continue;
                }
                let mut run = style.to_run(content.len());
                run.color = rgb(fg).into();
                if cell.bold() {
                    run.font.weight = FontWeight::BOLD
                }
                if cell.italic() {
                    run.font.style = FontStyle::Italic
                }
                let line =
                    w.text_system()
                        .shape_line(content.to_owned().into(), px(SIZE), &[run], None);
                let _ = line.paint(pos, px(ROW), TextAlign::Left, None, w, cx);
                if cell.underline() {
                    w.paint_quad(fill(
                        Bounds::new(pos + point(px(0.), px(ROW - 2.)), size(px(CELL), px(1.))),
                        rgb(fg),
                    ))
                }
            }
        }
    }
}
fn button(button: MouseButton) -> Option<Button> {
    match button {
        MouseButton::Left => Some(Button::Left),
        MouseButton::Middle => Some(Button::Middle),
        MouseButton::Right => Some(Button::Right),
        MouseButton::Navigate(_) => None,
    }
}

impl Render for Tab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let status = match self.term.phase() {
            Phase::Connecting => "Connecting to the container…".into(),
            Phase::Active if self.term.overflow() => "Input discarded · 512 KiB queue limit".into(),
            Phase::Active if self.term.screen().scrollback() != 0 => "Scrollback".into(),
            Phase::Active => String::new(),
            Phase::Failed(msg) => msg.into(),
            Phase::Exited(Some(code)) => format!("Shell exited with code {code}."),
            Phase::Exited(None) | Phase::Closed => "Shell exited.".into(),
            Phase::Draining(_) => "Closing…".into(),
        };
        let target = &self.target;
        let mut summary = div()
            .flex()
            .flex_wrap()
            .gap_x(px(16.))
            .gap_y(px(3.))
            .text_size(px(12.))
            .id("shell-target")
            .max_h(relative(0.5))
            .overflow_y_scroll();
        for (label, value) in [
            ("Cluster", &target.cluster),
            ("Namespace", &target.namespace),
            ("Pod", &target.pod),
            ("Container", &target.container),
        ] {
            summary = summary.child(
                line()
                    .flex_wrap()
                    .gap_2()
                    .max_w_full()
                    .child(div().text_color(rgb(MUTED)).child(label))
                    .child(div().min_w_0().child(value.clone())),
            );
        }
        summary = summary.child(
            line()
                .gap_2()
                .flex_wrap()
                .max_w_full()
                .child(div().text_color(rgb(MUTED)).child("Shell"))
                .child(div().font_family(FONT).child("bash -i"))
                .child("when available, otherwise")
                .child(div().font_family(FONT).child("/bin/sh -i")),
        );
        let mut surface = div()
            .id("shell-terminal")
            .role(accesskit::Role::Terminal)
            .focus_label("Pod shell", "terminal")
            .size_full()
            .track_focus(&self.focus)
            .font_family(FONT)
            .text_size(px(SIZE))
            .when(!self.term.tracking_mouse(), |el| el.cursor_text())
            .overflow_hidden()
            .on_key_down(cx.listener(Self::keyboard))
            .map(|el| {
                #[cfg(all(feature = "live", target_os = "macos"))]
                let el = crate::mac_menu::edit_target(
                    el,
                    crate::mac_menu::Target::Terminal,
                    Self::keyboard,
                    cx,
                );
                el
            })
            .on_any_mouse_down(cx.listener(Self::down))
            .on_mouse_move(cx.listener(Self::motion))
            .on_scroll(cx.listener(Self::wheel));
        for b in [MouseButton::Left, MouseButton::Middle, MouseButton::Right] {
            surface = surface
                .on_mouse_up(b, cx.listener(Self::release))
                .on_mouse_up_out(b, cx.listener(Self::release));
        }
        let transient = self.term.phase() == Phase::Active;
        column()
            .relative()
            .flex_1()
            .px_3()
            .pt_1()
            .pb_2()
            .gap_1()
            .child(summary)
            .child(
                column()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .bg(rgb(BACK))
                    .rounded(px(RADIUS))
                    .px(px(9.))
                    .py(px(6.))
                    .child(
                        surface.child(
                            canvas(
                                |_, _, _| (),
                                move |b, _, w, cx| {
                                    entity.update(cx, |this, cx| this.paint(b, w, cx))
                                },
                            )
                            .size_full(),
                        ),
                    )
                    // Keep the grid stable, including the final line after exit.
                    .when(!status.is_empty(), |el| {
                        el.child(
                            div()
                                .absolute()
                                .right(px(4.))
                                .when(transient, |el| el.bottom(px(3.)))
                                .when(!transient, |el| el.top(px(3.)))
                                .max_w_full()
                                .bg(rgb(RAISED))
                                .text_color(rgb(PEACH))
                                .when(matches!(self.term.phase(), Phase::Failed(_)), |el| {
                                    el.text_color(rgb(0xff9790))
                                })
                                .text_size(px(12.))
                                .px_2()
                                .rounded_md()
                                .hover(|el| el.opacity(0.15))
                                .child(status),
                        )
                    }),
            )
    }
}

impl EntityInputHandler for Tab {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        *actual = Some(0..self.marked.encode_utf16().count());
        Some(self.marked.clone())
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let n = self.marked.encode_utf16().count();
        Some(UTF16Selection {
            range: n..n,
            reversed: false,
        })
    }
    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.marked.encode_utf16().count())
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        (!self.marked.is_empty()).then(|| 0..self.marked.encode_utf16().count())
    }
    fn unmark_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.marked.clear();
        w.notify_text_input_changed(&self.focus);
        cx.notify()
    }
    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        s: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.focus.is_focused(w) {
            return;
        }
        self.selection = None;
        self.term.input(s.as_bytes());
        self.flush(cx);
        self.unmark_text(w, cx)
    }
    fn paste(&mut self, item: ClipboardItem, w: &mut Window, cx: &mut Context<Self>) {
        if self.focus.is_focused(w)
            && let Some(text) = item.text()
        {
            self.term.paste(&text);
            self.flush(cx);
            cx.notify()
        }
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        s: &str,
        _: Option<Range<usize>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if s.len() < 4096 {
            self.marked = s.to_owned()
        }
        w.notify_text_input_changed(&self.focus);
        cx.notify()
    }
    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(Bounds::new(self.cursor(), size(px(CELL), px(ROW))))
    }
    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

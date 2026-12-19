//! Fixed cell rendering and input for one terminal. The PTY owns local echo.
use super::*;
use std::ops::Range;
use vt100::Color;

const CELL: f32 = 7.;
const ROW: f32 = 16.;
const FONT: &str = if cfg!(target_family = "wasm") {
    "Fira Mono"
} else if cfg!(target_os = "macos") {
    "Menlo"
} else if cfg!(target_os = "windows") {
    "Consolas"
} else {
    "monospace"
};
const BACK: u32 = 0x1e1b23;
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
    fn paint(&mut self, b: Bounds<Pixels>, w: &mut Window, cx: &mut Context<Self>) {
        self.bounds = b;
        let cols = (f32::from(b.size.width) / CELL) as u16;
        let rows = (f32::from(b.size.height) / ROW) as u16;
        if cols >= 2 && rows >= 2 {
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
                let mut fg = color(cell.fgcolor(), LIGHT);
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
                        .shape_line(content.to_owned().into(), px(12.), &[run], None);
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
impl Render for Tab {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let status = match self.term.phase() {
            Phase::Connecting => "Connecting…".to_string(),
            Phase::Active if self.term.overflow() => "Input discarded · 512 KiB queue limit".into(),
            Phase::Active if self.term.screen().scrollback() != 0 => "Scrollback".into(),
            Phase::Active => "Connected".into(),
            Phase::Failed(msg) => msg.into(),
            Phase::Exited(Some(code)) => format!("Exited · {code}"),
            Phase::Exited(None) | Phase::Closed => "Closed".into(),
            Phase::Draining(_) => "Closing…".into(),
        };
        column()
            .flex_1()
            .min_h_0()
            .bg(rgb(BACK))
            .child(
                line()
                    .px_2()
                    .py_1()
                    .text_size(px(12.))
                    .bg(rgb(RAISED))
                    .child(div().flex_1().min_w_0().child(self.location.clone()))
                    .child(div().text_color(rgb(PEACH)).child(status)),
            )
            .child(
                column().flex_1().px_2().py_1().child(
                    div()
                        .id("shell-terminal")
                        .role(accesskit::Role::Terminal)
                        .aria_label("Pod shell")
                        .size_full()
                        .track_focus(&self.focus)
                        .font_family(FONT)
                        .text_size(px(12.))
                        .cursor_text()
                        .overflow_hidden()
                        .when(self.focus.is_focused(w), |el| el.border_color(rgb(PEACH)))
                        .on_key_down(cx.listener(Self::keyboard))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, e: &MouseDownEvent, w, cx| {
                                w.focus(&this.focus, cx);
                                let n = this.index(e.position);
                                this.selection = Some((n, n));
                                cx.notify()
                            }),
                        )
                        .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                            if e.dragging()
                                && let Some((a, _)) = this.selection
                            {
                                this.selection = Some((a, this.index(e.position)));
                                cx.notify()
                            }
                        }))
                        .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
                            let dy = f32::from(e.delta.pixel_delta(px(ROW)).y);
                            this.term.scroll((dy / ROW).round() as i32);
                            this.selection = None;
                            cx.stop_propagation();
                            cx.notify()
                        }))
                        .child(
                            canvas(
                                |_, _, _| (),
                                move |b, _, w, cx| {
                                    entity.update(cx, |this, cx| this.paint(b, w, cx))
                                },
                            )
                            .size_full(),
                        ),
                ),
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

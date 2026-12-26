use crate::style::*;
use gpui::{prelude::*, *};
use std::ops::Range;

#[cfg(feature = "live")]
mod document;

fn clipboard_selection(text: &str, range: Range<usize>) -> Option<&str> {
    (!range.is_empty()).then(|| &text[range])
}

pub struct Field {
    pub focus: FocusHandle,
    pub text: String,
    pub(crate) placeholder: &'static str,
    dark: bool,
    search_icon: bool,
    clear_on_escape: bool,
    #[cfg(feature = "live")]
    document: Option<document::Document>,
    anchor: usize,
    head: usize,
    marked: Option<Range<usize>>,
    geometry: Option<(Bounds<Pixels>, ShapedLine)>,
}
impl Field {
    pub fn new(placeholder: &'static str, dark: bool, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
            text: String::new(),
            placeholder,
            dark,
            search_icon: true,
            clear_on_escape: true,
            #[cfg(feature = "live")]
            document: None,
            anchor: 0,
            head: 0,
            marked: None,
            geometry: None,
        }
    }
    #[cfg(feature = "live")]
    pub fn dialog_search(placeholder: &'static str, cx: &mut Context<Self>) -> Self {
        let mut f = Self::new(placeholder, false, cx);
        f.clear_on_escape = false;
        f
    }
    #[cfg(feature = "live")]
    pub fn value(cx: &mut Context<Self>) -> Self {
        let mut f = Self::new("Enter value", false, cx);
        f.search_icon = false;
        f
    }
    #[cfg(feature = "live")]
    pub fn display_name(cx: &mut Context<Self>) -> Self {
        Self::form_input("Display name", cx)
    }
    #[cfg(feature = "live")]
    pub fn form_input(placeholder: &'static str, cx: &mut Context<Self>) -> Self {
        let mut f = Self::value(cx);
        f.placeholder = placeholder;
        f.clear_on_escape = false;
        f
    }
    pub fn set(&mut self, s: &str, cx: &mut Context<Self>) {
        self.clear(cx);
        self.replace(None, s);
    }
    #[cfg(feature = "live")]
    pub fn focus_search(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.focus, cx);
        self.anchor = 0;
        self.head = self.text.len();
        self.marked = None;
        w.notify_text_selection_changed(&self.focus);
        cx.notify();
    }
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.text.clear();
        self.anchor = 0;
        self.head = 0;
        self.marked = None;
        cx.notify()
    }
    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }
    fn units(&self, byte: usize) -> usize {
        self.text[..byte].encode_utf16().count()
    }
    fn bytes(&self, units: usize) -> usize {
        let mut u = 0;
        for (i, c) in self.text.char_indices() {
            u += c.len_utf16();
            if u > units {
                return i;
            }
        }
        self.text.len()
    }
    fn range(&self, r: Range<usize>) -> Range<usize> {
        self.bytes(r.start)..self.bytes(r.end)
    }
    fn utf(&self, r: Range<usize>) -> Range<usize> {
        self.units(r.start)..self.units(r.end)
    }
    fn replace(&mut self, r: Option<Range<usize>>, s: &str) -> bool {
        let range = r
            .map(|r| self.range(r))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selection());
        #[cfg(feature = "live")]
        if let Some(doc) = self.document.as_mut() {
            if doc.locked {
                return false;
            }
            // Deleting past either end or retyping a selection must preserve
            // validation and redo history when the draft bytes haven't changed.
            let head = if &self.text[range.clone()] == s {
                range.end
            } else if let Some(head) = doc.buffer.replace(&mut self.text, range, s) {
                doc.view.changed(&self.text);
                doc.geometry.clear();
                head
            } else {
                doc.oversized = true;
                return false;
            };
            doc.oversized = false;
            self.marked = None;
            self.head = head;
            self.anchor = self.head;
            doc.reveal(self.head);
            return true;
        }
        let s = s.replace(['\n', '\r'], " ");
        self.head = range.start + s.len();
        self.anchor = self.head;
        self.marked = None;
        self.text.replace_range(range, &s);
        true
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        #[cfg(feature = "live")]
        if self.document.is_some() && self.document_key(e, w, cx) {
            return;
        }
        let key = &e.keystroke;
        let m = key.modifiers;
        let cmd = m.control || m.platform;
        let prev = self.text[..self.head]
            .char_indices()
            .next_back()
            .map(|(i, _)| i)
            .unwrap_or(0);
        let next = self.text[self.head..]
            .chars()
            .next()
            .map(|c| self.head + c.len_utf8())
            .unwrap_or(self.head);
        let range = self.selection();
        match key.key.as_str() {
            "a" if cmd => {
                self.anchor = 0;
                self.head = self.text.len()
            }
            "c" | "x" if cmd => {
                let Some(selected) = clipboard_selection(&self.text, range) else {
                    cx.stop_propagation();
                    return;
                };
                cx.write_to_clipboard(ClipboardItem::new_string(selected.to_string()));
                if key.key == "x" {
                    self.replace(None, "");
                }
            }
            "v" if cmd => {
                if let Some(s) = cx.read_from_clipboard().and_then(|i| i.text()) {
                    if !self.replace(None, &s) {
                        cx.stop_propagation();
                        cx.notify();
                        return;
                    }
                }
            }
            "left" | "right" | "home" | "end" => {
                self.head = match key.key.as_str() {
                    "home" => 0,
                    "end" => self.text.len(),
                    "left" if cmd => 0,
                    "right" if cmd => self.text.len(),
                    "left" if m.shift || range.is_empty() => prev,
                    "right" if m.shift || range.is_empty() => next,
                    "left" => range.start,
                    _ => range.end,
                };
                if !m.shift {
                    self.anchor = self.head;
                }
            }
            "backspace" | "delete" => {
                if range.is_empty() {
                    self.anchor = if key.key == "backspace" { prev } else { next }
                }
                self.replace(None, "");
            }
            "escape" if self.clear_on_escape && !self.text.is_empty() => self.clear(cx),
            _ => return,
        }
        self.marked = None;
        #[cfg(feature = "live")]
        if let Some(doc) = &mut self.document {
            doc.reveal(self.head)
        }
        w.notify_text_input_changed(&self.focus);
        cx.stop_propagation();
        cx.notify()
    }
}
impl EntityInputHandler for Field {
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let r = self.range(r);
        *actual = Some(self.utf(r.clone()));
        Some(self.text[r].into())
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.utf(self.selection()),
            reversed: self.head < self.anchor,
        })
    }
    fn set_selected_text_range(&mut self, r: Range<usize>, w: &mut Window, cx: &mut Context<Self>) {
        let r = self.range(r);
        self.anchor = r.start;
        self.head = r.end;
        w.notify_text_selection_changed(&self.focus);
        cx.notify()
    }
    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.units(self.text.len()))
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.clone().map(|r| self.utf(r))
    }
    fn unmark_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        w.notify_text_input_changed(&self.focus);
        cx.notify()
    }
    fn replace_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        s: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.replace(r, s) {
            self.unmark_text(w, cx)
        } else {
            cx.notify()
        }
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        s: &str,
        sel: Option<Range<usize>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.replace(r, s) {
            cx.notify();
            return;
        }
        let start = self.head - s.len();
        self.marked = (!s.is_empty()).then_some(start..self.head);
        if let Some(sel) = sel {
            let u = self.units(start);
            self.anchor = self.bytes(u + sel.start).min(self.head);
            self.head = self.bytes(u + sel.end).min(self.head)
        }
        w.notify_text_input_changed(&self.focus);
        cx.notify()
    }
    fn bounds_for_range(
        &mut self,
        r: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        #[cfg(feature = "live")]
        if let Some(doc) = self.document.as_ref() {
            return doc.bounds(self.range(r));
        }
        let (b, line) = self.geometry.as_ref()?;
        let r = self.range(r);
        Some(Bounds::from_corners(
            point(b.left() + line.x_for_index(r.start), b.top()),
            point(b.left() + line.x_for_index(r.end), b.bottom()),
        ))
    }
    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        #[cfg(feature = "live")]
        if let Some(doc) = self.document.as_ref() {
            return doc.index(p).map(|pos| self.units(pos));
        }
        let (b, l) = self.geometry.as_ref()?;
        Some(self.units(l.closest_index_for_x(p.x - b.left()).min(self.text.len())))
    }
}
impl Render for Field {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(feature = "live")]
        if self.document.is_some() {
            return self.document_view(w, cx).into_any_element();
        }
        let focus = self.focus.clone();
        let active = focus.is_focused(w);
        let entity = cx.entity();
        let hint = self.text.is_empty();
        let compact = w.viewport_size().width <= px(460.) && self.placeholder == "Search by name";
        let content: SharedString = if hint && compact {
            "".into()
        } else if hint {
            self.placeholder.into()
        } else {
            self.text.clone().into()
        };
        let color = if self.dark {
            if hint { 0xcebfb8 } else { LIGHT }
        } else if hint {
            MUTED
        } else {
            INK
        };
        let selection = self.selection();
        let head = self.head;
        let text = canvas(
            |_, _, _| (),
            move |bounds, _, w, cx| {
                w.handle_input(&focus, ElementInputHandler::new(bounds, entity.clone()), cx);
                let mut run = w.text_style().to_run(content.len());
                run.color = rgb(color).into();
                let line = w.text_system().shape_line(content, px(13.), &[run], None);
                let mut b = bounds;
                b.origin.x -= (line.x_for_index(head) - b.size.width + px(3.)).max(px(0.));
                if active {
                    let x = b.left() + line.x_for_index(selection.start);
                    let width = line.x_for_index(selection.end) - line.x_for_index(selection.start);
                    w.paint_quad(fill(
                        Bounds::new(point(x, b.top()), size(width.max(px(1.)), b.size.height)),
                        rgb(if selection.is_empty() {
                            color
                        } else if color == LIGHT {
                            0x795338
                        } else {
                            0xffcf9a
                        }),
                    ));
                }
                let _ = line.paint(b.origin, b.size.height, TextAlign::Left, None, w, cx);
                entity.update(cx, |field, _| field.geometry = Some((b, line)));
            },
        )
        .h(px(18.))
        .flex_1();
        line()
            .id("edit")
            .role(accesskit::Role::TextInput)
            .focus_label(self.placeholder, "text field")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .map(|el| {
                #[cfg(all(feature = "live", target_os = "macos"))]
                let el =
                    crate::mac_menu::edit_target(el, crate::mac_menu::Target::Field, Self::key, cx);
                el
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, w, cx| {
                    w.focus(&this.focus, cx);
                    if let Some((b, l)) = &this.geometry {
                        this.head = l
                            .closest_index_for_x(e.position.x - b.left())
                            .min(this.text.len());
                        if !e.modifiers.shift {
                            this.anchor = this.head
                        }
                        if e.click_count > 1 {
                            this.anchor = 0;
                            this.head = this.text.len()
                        }
                    }
                    cx.notify()
                }),
            )
            .cursor_text()
            .w_full()
            .h(px(28.))
            .overflow_hidden()
            .px(px(8.))
            .border_1()
            .rounded(px(6.))
            .bg(rgb(if self.dark { RAISED } else { WHITE }))
            .border_color(rgb(if active {
                if self.dark { PEACH } else { ACCENT }
            } else if self.dark {
                0x514853
            } else {
                BORDER
            }))
            .when(
                self.search_icon && !self.dark && (!compact || (hint && !active)),
                |el| el.child(icon("Search").text_color(rgb(MUTED))),
            )
            .child(div().overflow_hidden().flex_1().flex().child(text))
            .into_any_element()
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn empty_copy_preserves_clipboard() {
        assert!(super::clipboard_selection("api", 2..2).is_none());
        assert_eq!(super::clipboard_selection("api", 1..3), Some("pi"));
    }
}

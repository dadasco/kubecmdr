//! Multiline GPUI input for the transient YAML draft.
use super::*;
use gpui_pods::yaml_edit::Buffer;

pub(super) struct Document {
    pub buffer: Buffer,
    scroll: UniformListScrollHandle,
    pub geometry: Vec<(usize, Bounds<Pixels>, ShapedLine)>,
    pub locked: bool,
    pub oversized: bool,
    left: Pixels,
    follow: bool,
}
impl Document {
    pub fn reveal(&mut self, head: usize) {
        self.scroll
            .scroll_to_item(self.buffer.line(head), ScrollStrategy::Nearest);
        self.follow = true;
    }
    pub fn index(&self, p: Point<Pixels>) -> Option<usize> {
        let (start, b, line) = self
            .geometry
            .iter()
            .find(|(_, b, _)| p.y >= b.top() && p.y < b.bottom())?;
        Some(*start + line.closest_index_for_x(p.x - b.left()).min(line.len()))
    }
    pub fn bounds(&self, r: Range<usize>) -> Option<Bounds<Pixels>> {
        let (start, b, line) = self
            .geometry
            .iter()
            .find(|(start, _, line)| *start <= r.start && r.start <= start + line.len())?;
        Some(Bounds::from_corners(
            point(b.left() + line.x_for_index(r.start - start), b.top()),
            point(
                b.left() + line.x_for_index((r.end - start).min(line.len())),
                b.bottom(),
            ),
        ))
    }
}
impl Field {
    pub fn draft(text: String, cx: &mut Context<Self>) -> Self {
        let mut field = Self::new("YAML draft", false, cx);
        field.document = Some(Document {
            buffer: Buffer::new(&text),
            scroll: UniformListScrollHandle::new(),
            geometry: vec![],
            locked: false,
            oversized: false,
            left: px(0.),
            follow: true,
        });
        field.text = text;
        field
    }
    pub fn oversized(&self) -> bool {
        self.document.as_ref().is_some_and(|doc| doc.oversized)
    }
    pub fn lock(&mut self, locked: bool) {
        if let Some(doc) = &mut self.document {
            doc.locked = locked;
        }
    }
    pub fn find_draft(&mut self, query: &str, backward: bool, cx: &mut Context<Self>) -> bool {
        if query.is_empty() || query.len() > 4096 {
            return false;
        }
        let Ok(pattern) = regex::RegexBuilder::new(&regex::escape(query))
            .case_insensitive(true)
            .build()
        else {
            return false;
        };
        let r = self.selection();
        let hit = if backward {
            pattern
                .find_iter(&self.text[..r.start])
                .last()
                .or_else(|| pattern.find_iter(&self.text).last())
        } else {
            pattern
                .find_at(&self.text, r.end)
                .or_else(|| pattern.find(&self.text))
        };
        let Some(hit) = hit else { return false };
        self.marked = None;
        self.anchor = hit.start();
        self.head = hit.end();
        self.document.as_mut().unwrap().reveal(self.head);
        cx.notify();
        true
    }
    pub(super) fn document_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let k = &e.keystroke;
        let m = k.modifiers;
        let cmd = m.control || m.platform;
        let caret = self.selection().start;
        let doc = self.document.as_mut().unwrap();
        if doc.locked {
            return true;
        }
        if self.marked.is_some() && matches!(k.key.as_str(), "enter" | "escape") {
            cx.stop_propagation();
            return true;
        }
        match k.key.as_str() {
            "escape" => return true,
            "z" | "y" if cmd => {
                if let Some(head) = doc.buffer.undo(&mut self.text, k.key == "y" || m.shift) {
                    self.head = head;
                    self.anchor = head;
                    doc.oversized = false;
                    doc.geometry.clear();
                }
            }
            "enter" | "tab" if !cmd && !m.alt && !m.shift => {
                let insert = if k.key == "tab" {
                    "  ".into()
                } else {
                    doc.buffer.indent(&self.text, caret)
                };
                if !self.replace(None, &insert) {
                    cx.stop_propagation();
                    cx.notify();
                    return true;
                }
            }
            "up" | "down" | "home" | "end" => {
                let row = doc.buffer.range(doc.buffer.line(self.head));
                self.head = match k.key.as_str() {
                    "home" if !cmd => row.start,
                    "end" if !cmd => row.end,
                    "home" | "up" if cmd => 0,
                    "end" | "down" if cmd => self.text.len(),
                    _ => doc.buffer.vertical(&self.text, self.head, k.key == "up"),
                };
                if !m.shift {
                    self.anchor = self.head
                }
            }
            _ => return false,
        }
        self.marked = None;
        self.document.as_mut().unwrap().reveal(self.head);
        w.notify_text_input_changed(&self.focus);
        cx.stop_propagation();
        cx.notify();
        true
    }
    fn point_draft(
        &mut self,
        p: Point<Pixels>,
        extend: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pos) = self.document.as_ref().and_then(|d| d.index(p)) else {
            return;
        };
        if !self.text.is_char_boundary(pos) {
            return;
        }
        self.head = pos;
        if !extend {
            self.anchor = pos
        }
        self.marked = None;
        w.notify_text_selection_changed(&self.focus);
        cx.notify()
    }
    pub(super) fn document_view(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = self.focus.is_focused(w);
        let doc = self.document.as_mut().unwrap();
        let row = doc.buffer.line(self.head);
        if doc.follow {
            let r = doc.buffer.range(row);
            let text: SharedString = self.text[r.clone()].to_owned().into();
            let run = w.text_style().to_run(text.len());
            let line = w.text_system().shape_line(text, px(13.), &[run], None);
            let x = line.x_for_index(self.head - r.start);
            let width =
                (doc.scroll.0.borrow().base_handle.bounds().size.width - px(76.)).max(px(40.));
            doc.left = doc.left.min(x).max(x - width);
            doc.follow = false;
        }
        let left = doc.left;
        let scroll = doc.scroll.clone();
        let list = uniform_list(
            "draft-lines",
            doc.buffer.len(),
            cx.processor(move |this, range: Range<usize>, _, cx| {
                let selection = this.selection();
                let head = this.head;
                let entity = cx.entity();
                let doc = this.document.as_mut().unwrap();
                doc.geometry.clear();
                range
                    .map(|i| {
                        let r = doc.buffer.range(i);
                        let text: SharedString = this.text[r.clone()].to_owned().into();
                        let focus = this.focus.clone();
                        let entity = entity.clone();
                        let selection = selection.clone();
                        let paint = canvas(
                            |_, _, _| (),
                            move |bounds, _, w, cx| {
                                if active {
                                    w.handle_input(
                                        &focus,
                                        ElementInputHandler::new(bounds, entity.clone()),
                                        cx,
                                    );
                                }
                                let mut run = w.text_style().to_run(text.len());
                                run.color = rgb(INK).into();
                                let line = w.text_system().shape_line(text, px(13.), &[run], None);
                                let mut b = bounds;
                                b.origin.x -= left;
                                let x = |at: usize| {
                                    b.left() + line.x_for_index(at.clamp(r.start, r.end) - r.start)
                                };
                                if !selection.is_empty()
                                    && selection.start <= r.end
                                    && selection.end > r.start
                                {
                                    w.paint_quad(fill(
                                        Bounds::new(
                                            point(x(selection.start), b.top()),
                                            size(
                                                (x(selection.end) - x(selection.start)).max(px(3.)),
                                                b.size.height,
                                            ),
                                        ),
                                        rgb(0xffcf9a),
                                    ));
                                }
                                if active && i == row {
                                    w.paint_quad(fill(
                                        Bounds::new(
                                            point(x(head), b.top()),
                                            size(px(1.), b.size.height),
                                        ),
                                        rgb(ACCENT),
                                    ));
                                }
                                let _ = line.paint(
                                    b.origin,
                                    b.size.height,
                                    TextAlign::Left,
                                    None,
                                    w,
                                    cx,
                                );
                                entity.update(cx, |field, _| {
                                    if let Some(doc) = &mut field.document {
                                        doc.geometry.push((r.start, b, line))
                                    }
                                });
                            },
                        )
                        .size_full();
                        line()
                            .w_full()
                            .h(px(23.))
                            .when(i == row, |d| d.bg(rgb(0xfff7f1)))
                            .child(
                                div()
                                    .w(px(56.))
                                    .pr_2()
                                    .text_right()
                                    .text_color(rgb(MUTED))
                                    .child((i + 1).to_string()),
                            )
                            .child(div().flex_1().h_full().overflow_hidden().child(paint))
                    })
                    .collect()
            }),
        )
        .track_scroll(&scroll)
        .size_full();
        column()
            .id("draft-editor")
            .size_full()
            .overflow_hidden()
            .cursor_text()
            .role(accesskit::Role::MultilineTextInput)
            .aria_label("YAML draft")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, w, cx| {
                    w.focus(&this.focus, cx);
                    this.point_draft(e.position, e.modifiers.shift, w, cx);
                }),
            )
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, w, cx| {
                if e.dragging() && this.focus.is_focused(w) {
                    this.point_draft(e.position, true, w, cx)
                }
            }))
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
                let dx = e.delta.pixel_delta(px(23.)).x;
                if dx != px(0.) {
                    let d = this.document.as_mut().unwrap();
                    d.left = (d.left - dx).max(px(0.));
                    cx.notify()
                }
            }))
            .child(list)
    }
}

//! Multiline GPUI input for the transient YAML draft.
use super::*;
use gpui_pods::{
    inspection::{YamlStyle, paint_yaml},
    yaml_edit::{Buffer, Diagnostic, DraftView},
};
use std::sync::Arc;

pub(super) struct Document {
    pub buffer: Buffer,
    pub view: DraftView,
    scroll: UniformListScrollHandle,
    pub geometry: Vec<(usize, Bounds<Pixels>, ShapedLine)>,
    pub locked: bool,
    pub oversized: bool,
    left: Pixels,
    follow: Option<Range<usize>>,
    restore_caret: bool,
}
impl Document {
    pub fn reveal(&mut self, head: usize) {
        self.scroll
            .scroll_to_item(self.buffer.line(head), ScrollStrategy::Nearest);
        self.follow = Some(head..head);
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
    pub fn draft(text: String, baseline: Arc<str>, cx: &mut Context<Self>) -> Self {
        let mut field = Self::new("YAML draft", false, cx);
        field.document = Some(Document {
            buffer: Buffer::new(&text),
            view: DraftView::new(&text, baseline),
            scroll: UniformListScrollHandle::new(),
            geometry: vec![],
            locked: false,
            oversized: false,
            left: px(0.),
            follow: None,
            restore_caret: false,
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
    pub fn draft_error(&self) -> Option<Diagnostic> {
        self.document.as_ref()?.view.error()
    }
    pub fn clear_draft_error(&mut self, cx: &mut Context<Self>) {
        if let Some(doc) = &mut self.document
            && doc.view.error().is_some()
        {
            doc.view.clear_error();
            cx.notify();
        }
    }
    pub fn report_draft_error(&mut self, error: Diagnostic, cx: &mut Context<Self>) {
        let doc = self.document.as_mut().unwrap();
        if let Some(head) = doc.view.report(error, &doc.buffer, &self.text) {
            self.anchor = head;
            self.head = head;
            self.marked = None;
            doc.restore_caret = false;
            doc.scroll.scroll_to_item_strict(
                doc.buffer.line(head).saturating_sub(1),
                ScrollStrategy::Top,
            );
            doc.follow = Some(head..head);
        }
        cx.notify();
    }
    pub fn draft_status(&self) -> (String, bool) {
        let view = &self.document.as_ref().unwrap().view;
        (view.status(), view.active().is_some())
    }
    pub fn search_draft(
        &mut self,
        query: &str,
        sensitive: bool,
        previous: Option<bool>,
        cx: &mut Context<Self>,
    ) {
        let doc = self.document.as_mut().unwrap();
        let changed = doc.view.search(&self.text, query, sensitive);
        if let Some(back) = previous {
            doc.view.advance(&self.text, back);
        } else if !changed {
            return;
        }
        if let Some(hit) = doc.view.active() {
            doc.reveal(hit.start);
            doc.follow = Some(hit);
            doc.restore_caret = true;
        }
        cx.notify();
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
                    doc.view.changed(&self.text);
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
        self.document.as_mut().unwrap().restore_caret = false;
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
        let gutter = console::gutter_width(doc.buffer.len());
        if active && std::mem::take(&mut doc.restore_caret) {
            doc.reveal(self.head);
        }
        if let Some(target) = doc.follow.take() {
            let r = doc.buffer.range(doc.buffer.line(target.start));
            let text: SharedString = self.text[r.clone()].to_owned().into();
            let mut run = w.text_style().to_run(text.len());
            run.font.family = console::FONT.into();
            let line = w
                .text_system()
                .shape_line(text, px(console::SIZE), &[run], None);
            let x = line.x_for_index(target.start - r.start);
            let end = line.x_for_index(target.end - r.start);
            let width = (doc.scroll.0.borrow().base_handle.bounds().size.width
                - px(gutter + console::GAP + console::PAD))
            .max(px(40.));
            doc.left = x.min(doc.left.max(end - width));
        }
        let left = doc.left;
        let scroll = doc.scroll.clone();
        let list = uniform_list(
            "draft-lines",
            doc.buffer.len(),
            cx.processor(move |this, range: Range<usize>, w, cx| {
                let selection = this.selection();
                let head = this.head;
                let entity = cx.entity();
                let doc = this.document.as_mut().unwrap();
                doc.geometry.clear();
                range
                    .map(|i| {
                        let r = doc.buffer.range(i);
                        let text: SharedString = this.text[r.clone()].to_owned().into();
                        let invalid = doc.view.error().and_then(Diagnostic::row) == Some(i);
                        let dirty = doc.view.dirty(i);
                        // Locate the visible columns once on wide lines. Keep match
                        // decoration proportional to the viewport even for a 1 MiB scalar.
                        let visible = if text.len() > 4096 && doc.view.active().is_some() {
                            let mut run = w.text_style().to_run(text.len());
                            run.font.family = console::FONT.into();
                            let shaped = w.text_system().shape_line(
                                text.clone(),
                                px(console::SIZE),
                                &[run],
                                None,
                            );
                            let start = shaped.closest_index_for_x(left - px(32.));
                            let end = shaped
                                .closest_index_for_x(left + w.viewport_size().width + px(32.));
                            r.start + start..r.start + end
                        } else {
                            r.clone()
                        };
                        let offset = visible.start - r.start;
                        let mut marks = doc.view.marks(&this.text, visible);
                        for (span, _) in &mut marks {
                            span.start += offset;
                            span.end += offset;
                        }
                        // Selection replaces the match background. Keep dark search ink
                        // only on the unselected parts that still have a yellow background.
                        if active
                            && !selection.is_empty()
                            && selection.start < r.end
                            && selection.end > r.start
                        {
                            let from = selection.start.saturating_sub(r.start);
                            let to = selection.end.saturating_sub(r.start);
                            marks = marks
                                .into_iter()
                                .flat_map(|(hit, current)| {
                                    [
                                        (hit.start..hit.end.min(from), current),
                                        (hit.start.max(to)..hit.end, current),
                                    ]
                                })
                                .filter(|(span, _)| !span.is_empty())
                                .collect();
                        }
                        let styles = paint_yaml(doc.view.syntax.row(r.clone()), marks);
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
                                let mut base = w.text_style();
                                base.font_family = console::FONT.into();
                                base.color = rgb(console::FOREGROUND).into();
                                let mut runs = Vec::with_capacity(styles.len() * 2 + 1);
                                let mut offset = 0;
                                for (span, style) in &styles {
                                    if span.start > offset {
                                        runs.push(base.to_run(span.start - offset));
                                    }
                                    let run = match style {
                                        YamlStyle::Syntax(token) => base
                                            .clone()
                                            .highlight(yaml_token(*token))
                                            .to_run(span.len()),
                                        YamlStyle::Match(current) => {
                                            let mut run = base.to_run(span.len());
                                            run.color = rgb(INK).into();
                                            run.background_color = Some(
                                                rgb(if *current { 0xff953c } else { 0xffe486 })
                                                    .into(),
                                            );
                                            run
                                        }
                                    };
                                    runs.push(run);
                                    offset = span.end;
                                }
                                if offset < text.len() || runs.is_empty() {
                                    runs.push(base.to_run(text.len() - offset));
                                }
                                let line = w.text_system().shape_line(
                                    text,
                                    px(console::SIZE),
                                    &runs,
                                    None,
                                );
                                let mut b = bounds;
                                b.origin.x -= left;
                                let x = |at: usize| {
                                    b.left() + line.x_for_index(at.clamp(r.start, r.end) - r.start)
                                };
                                // GPUI paints all marked runs in a single glyph pass.
                                let _ = line.paint_background(
                                    b.origin,
                                    b.size.height,
                                    TextAlign::Left,
                                    None,
                                    w,
                                    cx,
                                );
                                if active
                                    && !selection.is_empty()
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
                                        rgb(console::SELECTED),
                                    ));
                                }
                                if active && i == row {
                                    w.paint_quad(fill(
                                        Bounds::new(
                                            point(x(head), b.top()),
                                            size(px(1.), b.size.height),
                                        ),
                                        rgb(PEACH),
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
                            .h(px(console::ROW))
                            .gap_0()
                            .child(
                                div()
                                    .w(px(gutter - 1.))
                                    .flex_shrink_0()
                                    .h_full()
                                    .font_family(console::FONT)
                                    .text_size(px(console::SIZE))
                                    .line_height(px(console::ROW))
                                    .pr(px(console::PAD - 1.))
                                    .text_right()
                                    .mr(px(1.))
                                    .text_color(rgb(console::GUTTER))
                                    .when(invalid, |el| {
                                        el.border_l(px(3.))
                                            .border_color(rgb(0xc94855))
                                            .bg(rgb(console::REMOVED))
                                            .text_color(rgb(0xffadc0))
                                    })
                                    .when(dirty && !invalid, |el| {
                                        el.border_l(px(3.))
                                            .border_color(rgb(0x2eab76))
                                            .bg(rgb(console::ADDED))
                                            .text_color(rgb(0x84e3c2))
                                    })
                                    .child((i + 1).to_string()),
                            )
                            .child(
                                div()
                                    .ml(px(console::GAP))
                                    .min_w_0()
                                    .flex_1()
                                    .h_full()
                                    .overflow_hidden()
                                    .child(paint),
                            )
                    })
                    .collect()
            }),
        )
        .track_scroll(&scroll)
        .size_full();
        console::surface()
            .id("draft-editor")
            .relative()
            .border_2()
            .border_color(rgb(if active { 0xbf4b11 } else { console::BACK }))
            .size_full()
            .cursor_text()
            .role(accesskit::Role::MultilineTextInput)
            .focus_label("YAML draft", "text editor")
            .when_some(doc.view.error(), |el, error| {
                el.aria_description(error.to_string())
            })
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .map(|el| {
                #[cfg(all(feature = "live", target_os = "macos"))]
                let el = crate::mac_menu::edit_target(
                    el,
                    crate::mac_menu::Target::Document,
                    Self::key,
                    cx,
                );
                el
            })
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
                let dx = e.delta.pixel_delta(px(console::ROW)).x;
                if dx != px(0.) {
                    let d = this.document.as_mut().unwrap();
                    d.left = (d.left - dx).max(px(0.));
                    cx.notify()
                }
            }))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(gutter))
                    .rounded_tl(px(console::RADIUS - 2.))
                    .rounded_bl(px(console::RADIUS - 2.))
                    .border_r_1()
                    .border_color(rgb(0x4c4554))
                    .bg(rgb(CHROME)),
            )
            .child(list)
    }
}

//! Read-only selection for virtual consoles. Keep shaped layouts only for painted rows.
use gpui::{prelude::*, *};
use gpui_pods::selection::Span;
use std::{cell::RefCell, rc::Rc};

type Position = (usize, usize);
type Rows = Rc<RefCell<Vec<(usize, TextLayout)>>>;

pub struct Selection {
    focus: FocusHandle,
    rows: Rows,
    anchor: Option<Position>,
    span: Option<Span>,
    all: Option<Span>,
}

impl Selection {
    pub fn new(cx: &App) -> Self {
        Self {
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
            all: None,
            rows: Default::default(),
            anchor: None,
            span: None,
        }
    }

    pub fn clear(&mut self) {
        self.anchor = None;
        self.span = None;
        self.rows.borrow_mut().clear();
    }

    pub fn selected(&self, w: &Window) -> Option<Span> {
        self.span
            .filter(|_| self.focus.is_focused(w) && self.focus.is_rendered(w))
    }

    pub fn begin(&mut self, w: &Window, all: Option<Span>) {
        self.all = all;
        self.rows.borrow_mut().clear();
        if !self.focus.is_focused(w) {
            self.clear();
        }
    }

    pub fn row(&self, pos: usize, text: StyledText) -> Div {
        let layout = text.layout().clone();
        let rows = self.rows.clone();
        let span = self.span;
        div().relative().flex_shrink_0().child(text).child(
            canvas(
                |_, _, _| (),
                move |_, _, w, _| {
                    if let Some(range) = span.and_then(|s| s.range(pos, layout.len()))
                        && let Some(start) = layout.position_for_index(range.start)
                        && let Some(end) = layout.position_for_index(range.end.min(layout.len()))
                    {
                        w.paint_quad(fill(
                            Bounds::new(
                                start,
                                size((end.x - start.x).max(px(2.)), layout.line_height()),
                            ),
                            rgba(0x609cff66),
                        ));
                    }
                    rows.borrow_mut().push((pos, layout));
                },
            )
            .absolute()
            .inset_0(),
        )
    }

    fn hit(&self, point: Point<Pixels>) -> Option<Position> {
        let rows = self.rows.borrow();
        let (row, layout) = rows
            .iter()
            .min_by_key(|(_, layout)| (layout.bounds().center().y - point.y).abs())?;
        let x = point.x - layout.bounds().left();
        let byte = layout
            .line_layout_for_index(0)
            .map_or(0, |line| line.unwrapped_layout.closest_index_for_x(x));
        Some((*row, byte))
    }

    pub fn bind<V: 'static>(
        &self,
        el: Stateful<Div>,
        cx: &Context<V>,
        access: fn(&mut V) -> Option<&mut Self>,
        copy: fn(&V, &Window) -> Option<String>,
    ) -> Stateful<Div> {
        let key = move |view: &mut V, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<V>| {
            let Some(selection) = access(view) else {
                return;
            };
            let m = e.keystroke.modifiers;
            let command = (m.platform || m.control) && !m.alt && !m.shift;
            match e.keystroke.key.as_str() {
                "a" if command => {
                    selection.anchor = Some((0, 0));
                    selection.span = selection.all;
                }
                "escape" if selection.span.is_some() => selection.clear(),
                "c" if command => {
                    // Browsers deliver the trusted copy event after keydown.
                    #[cfg(target_family = "wasm")]
                    {
                        let _ = (copy, w);
                        return;
                    }
                    #[cfg(not(target_family = "wasm"))]
                    if let Some(text) = copy(view, w) {
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                    }
                }
                _ => return,
            }
            cx.stop_propagation();
            cx.notify();
        };
        #[cfg(target_os = "macos")]
        let el = crate::mac_menu::edit_target(el, crate::mac_menu::Target::ReadOnly, key, cx);
        el.track_focus(&self.focus)
            .focus_visible(|el| el.border_1().border_color(rgb(crate::style::PEACH)))
            .cursor_text()
            .on_key_down(cx.listener(key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, e: &MouseDownEvent, w, cx| {
                    let Some(selection) = access(view) else {
                        return;
                    };
                    let Some(head) = selection.hit(e.position) else {
                        return;
                    };
                    if !e.modifiers.shift || !selection.focus.is_focused(w) {
                        selection.anchor = Some(head);
                    }
                    w.focus(&selection.focus, cx);
                    selection.span = Some(Span::new(*selection.anchor.get_or_insert(head), head));
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(move |view, e: &MouseMoveEvent, w, cx| {
                if e.dragging()
                    && let Some(selection) = access(view)
                    && selection.focus.is_focused(w)
                    && let Some(anchor) = selection.anchor
                    && let Some(head) = selection.hit(e.position)
                {
                    selection.span = Some(Span::new(anchor, head));
                    cx.notify();
                }
            }))
    }
}

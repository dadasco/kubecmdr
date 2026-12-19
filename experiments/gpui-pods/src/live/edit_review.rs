//! Render the visible review fields only. Display order is independent of the host index.
use super::*;
use gpui_pods::yaml_edit::{Preview, field_label};

fn value(width: Pixels, sign: &'static str, label: &'static str, text: &Option<String>) -> Div {
    let (fg, bg) = match sign {
        "−" => (0xffadc0, console::REMOVED),
        "+" => (0x84e3c2, console::ADDED),
        _ => (console::FOREGROUND, console::BACK),
    };
    line()
        .items_start()
        .min_w_full()
        .w(width)
        .px(px(14.))
        .pt(px(6.))
        .pb(px(8.))
        .gap(px(9.))
        .text_color(rgb(fg))
        .bg(rgb(bg))
        .when(sign == "−", |el| {
            el.rounded_tl(px(console::RADIUS))
                .rounded_tr(px(console::RADIUS))
        })
        .when(sign == "+", |el| {
            el.rounded_bl(px(console::RADIUS))
                .rounded_br(px(console::RADIUS))
        })
        .child(
            div()
                .w(px(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(sign),
        )
        .child(
            column()
                .flex_shrink_0()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(11.))
                        .line_height(px(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(label),
                )
                .child(
                    div()
                        .font_family(console::FONT)
                        .text_size(px(console::SIZE))
                        .line_height(px(console::ROW))
                        .whitespace_nowrap()
                        .when(text.is_none(), |el| el.italic())
                        .child(text.clone().unwrap_or_else(|| "Absent".into())),
                ),
        )
}

impl Editor {
    pub(super) fn scope(&self) -> String {
        self.namespace
            .as_ref()
            .map_or_else(|| "Cluster-wide".into(), |ns| format!("Namespace  {ns}"))
    }

    fn review_heading(&self, preview: &Preview) -> Div {
        let scope = self
            .namespace
            .as_ref()
            .map_or_else(|| " · Cluster-wide".into(), |ns| format!(" in {ns}"));
        let title = format!("Review changes to {}", self.name);
        let mut heading = column()
            .pt(px(22.))
            .gap(px(5.))
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                div()
                    .text_color(rgb(MUTED))
                    .child(format!("{}{scope} on {}", self.kind, self.cluster)),
            )
            .when_some(preview.timestamp_notice(), |el, message| {
                el.child(
                    div()
                        .mt(px(15.))
                        .text_size(px(13.))
                        .text_color(rgb(MUTED))
                        .child(message),
                )
            });
        if preview.local_only || preview.conflict {
            let mut messages = vec![];
            let label = if preview.local_only {
                messages.push("kubecmdr could not verify which server handles this API. Applying sends a live change without a server preview. The server may reject or modify it.");
                "Local review only."
            } else {
                if preview.user_count() > 0 {
                    messages.push("Use the current value for a conflicting field to retain live changes, or revise your draft.");
                }
                if preview.user_count() < preview.rows.len() {
                    messages.push("Kubernetes returned different values for some requested edits. Revise those edits to continue.");
                }
                "These edits need attention"
            };
            heading = heading.child(
                column()
                    .id("review-warning")
                    .role(if preview.local_only {
                        accesskit::Role::Alert
                    } else {
                        accesskit::Role::Status
                    })
                    .mt(px(15.))
                    .gap(px(5.))
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(0xecd7ba))
                    .bg(rgb(0xfff8ed))
                    .text_color(rgb(0x794610))
                    .py(px(14.))
                    .px_4()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(label))
                    .child(messages.join(" ")),
            );
        }
        heading
    }

    fn review_item(
        &self,
        item: usize,
        narrow: bool,
        w: &mut Window,
        cx: &mut Context<Explorer>,
    ) -> Div {
        let block = column().w_full().items_center();
        let body = column()
            .w_full()
            .max_w(px(980.))
            .px(px(if narrow { 14. } else { 24. }));
        let Some(p) = &self.session.preview else {
            return block;
        };
        if item == 0 {
            return block.child(body.child(self.review_heading(p)));
        }
        let position = item - 1;
        let Some((index, row)) = p.display_row(position) else {
            return block;
        };
        let conflict = p.conflict;
        // GPUI measures the scroll extent from the immediate children.
        // Keep all three backgrounds aligned, including on long unbroken lines.
        let width = [
            row.before.as_deref(),
            row.current.as_deref(),
            row.after.as_deref(),
        ]
        .into_iter()
        .flatten()
        .flat_map(str::lines)
        .map(|line| {
            if line.is_ascii() && !line.contains('\t') {
                line.len() as f32 * console::CELL
            } else {
                line.chars()
                    .map(|c| match c {
                        '\t' => console::CELL * 8.,
                        c if c.is_ascii() => console::CELL,
                        _ => console::CELL * 2.,
                    })
                    .sum()
            }
        })
        .fold(0., f32::max);
        let width = px(56. + width);
        let horizontal = w
            .use_keyed_state(("review-scroll", index), cx, |_, _| ScrollHandle::new())
            .read(cx)
            .clone();
        let card = column()
            .rounded_lg()
            .border_1()
            .border_color(rgb(LINE))
            .overflow_hidden()
            .child(
                div()
                    .px(px(14.))
                    .py_2()
                    .bg(rgb(BG))
                    .border_b_1()
                    .border_color(rgb(LINE))
                    .font_family(console::FONT)
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(field_label(&row.path)),
            )
            .child(
                column()
                    .id(("review-values", index))
                    .overflow_x_scroll()
                    .restrict_scroll_to_axis()
                    .track_scroll(&horizontal)
                    .focusable()
                    .tab_index(0)
                    .focus_visible(|el| el.border_1().border_color(rgb(ACCENT)))
                    .on_key_down(cx.listener(move |_, e: &KeyDownEvent, _, cx| {
                        let shift = match e.keystroke.key.as_str() {
                            "left" => 80.,
                            "right" => -80.,
                            _ => return,
                        };
                        let mut offset = horizontal.offset();
                        offset.x = (offset.x + px(shift)).clamp(-horizontal.max_offset().x, px(0.));
                        horizontal.set_offset(offset);
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .child(value(
                        width,
                        "−",
                        if conflict { "Original" } else { "Before" },
                        &row.before,
                    ))
                    .when(conflict, |el| {
                        el.child(value(
                            width,
                            "·",
                            if row.server {
                                "Kubernetes preview"
                            } else {
                                "Current"
                            },
                            &row.current,
                        ))
                    })
                    .child(value(
                        width,
                        "+",
                        if conflict { "Draft" } else { "After" },
                        &row.after,
                    )),
            )
            .when(conflict && !row.server, |el| {
                let state = w.use_keyed_state(("review-accept", index), cx, |_, cx| {
                    (
                        cx.focus_handle().tab_index(0).tab_stop(true),
                        std::cell::Cell::new(false),
                    )
                });
                let focus = state.read(cx).0.clone();
                el.child(
                    line()
                        .on_children_prepainted(move |bounds, w, cx| {
                            let (handle, was_focused) = state.read(cx);
                            let focused = handle.is_focused(w);
                            if !was_focused.replace(focused)
                                && focused
                                && let Some(bounds) = bounds.first()
                            {
                                w.request_autoscroll(*bounds);
                            }
                        })
                        .px(px(14.))
                        .py_2()
                        .border_t_1()
                        .border_color(rgb(LINE))
                        .child(
                            self.action(
                                "Use current value",
                                Accept(index),
                                self.session.pending.is_none(),
                                cx,
                            )
                            .track_focus(&focus),
                        ),
                )
            });
        block.child(
            body.pt(px(14.))
                .pb(px(4.))
                .when(position == p.user_count(), |el| {
                    el.child(div().pt_2().pb_3().font_weight(FontWeight::SEMIBOLD).child(
                        if conflict {
                            "Edits changed by Kubernetes"
                        } else {
                            "Additional server changes"
                        },
                    ))
                })
                .child(card),
        )
    }

    pub(super) fn review(&self, cx: &mut Context<Explorer>) -> impl IntoElement {
        list(
            self.changes.clone(),
            cx.processor(|this, item, w, cx| {
                this.state
                    .editor
                    .as_ref()
                    .map_or_else(div, |e| e.review_item(item, this.width < 700., w, cx))
                    .into_any_element()
            }),
        )
        .flex_1()
        .min_h_0()
        .w_full()
    }
}

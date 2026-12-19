use crate::{style::*, workspace::Explorer};
use gpui::{prelude::*, *};
use gpui_pods::inventory::{COLUMNS, Column, Entry};
fn widths(total: f32) -> [f32; 10] {
    let mut w = [110., 99., 97., 145., 78., 62., 81., 94., 152., 62.];
    let extra = (total - w.iter().sum::<f32>()).max(0.) / 10.;
    for v in &mut w {
        *v += extra
    }
    w
}
fn cell(w: f32) -> Div {
    line()
        .w(px(w))
        .px(px(10.))
        .overflow_hidden()
        .whitespace_nowrap()
        .h_full()
}
fn usage(v: Option<u32>, max: u32, suffix: &str) -> Div {
    let Some(n) = v else {
        return div().text_color(rgb(MUTED)).child("—");
    };
    column().w_full().child(format!("{n}{suffix}")).child(
        div()
            .w_full()
            .rounded_full()
            .h(px(3.))
            .bg(rgb(0xebe6e1))
            .child(
                div()
                    .h_full()
                    .rounded_full()
                    .bg(rgb(0x169879))
                    .w(relative(n as f32 / max as f32)),
            ),
    )
}
fn age(seconds: u64) -> String {
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m", seconds / 60),
        3600..86400 => format!("{}h", seconds / 3600),
        _ => format!("{}d", seconds / 86400),
    }
}
fn indicators(e: &Entry) -> Div {
    let mut out = line().gap(px(3.));
    if let Some(pod) = &e.row.pod {
        for (i, c) in pod.containers.iter().enumerate() {
            let (glyph, fg, bg) = match c.state.as_str() {
                "ready" => ("Check", 0x086441, 0xd3f4e3),
                "failed" => ("X", 0xb31b32, 0xffdde1),
                "waiting" => ("Clock", 0x8a4c02, 0xffedc3),
                "completed" => ("CheckCheck", 0x614387, 0xf1eafb),
                _ => ("Circle", MUTED, LINE),
            };
            let tip = format!(
                "{} ({}) · {} · {} · {} restarts",
                c.name,
                c.role,
                c.state,
                c.reason.as_deref().unwrap_or("Running"),
                c.restarts.unwrap_or(0)
            );
            out = out.child(
                line()
                    .id(i)
                    .role(accesskit::Role::Image)
                    .aria_label(tip.clone())
                    .flex_shrink_0()
                    .size(px(17.))
                    .bg(rgb(bg))
                    .rounded(px(4.))
                    .justify_center()
                    .text_color(rgb(fg))
                    .child(icon(glyph).text_color(rgb(fg)).size(px(13.)))
                    .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()),
            );
        }
    }
    out
}
impl Explorer {
    pub fn table(&self, width: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let w = widths(width);
        let table_width = w.iter().sum::<f32>();
        let mut header = line()
            .gap_0()
            .h(px(27.))
            .bg(rgb(BG))
            .text_color(rgb(MUTED))
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px(12.))
            .border_b_1()
            .border_color(rgb(LINE));
        for (index, (key, title)) in COLUMNS.into_iter().enumerate() {
            header = header.child(
                cell(w[index])
                    .id(("heading", index))
                    .role(accesskit::Role::Button)
                    .aria_label(title)
                    .focusable()
                    .tab_index(0)
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(TINT)))
                    .focus_visible(|s| s.bg(rgb(TINT)))
                    .child(title)
                    .when(self.inv.column == key, |el| {
                        el.child(
                            icon(if self.inv.descending {
                                "ArrowDown"
                            } else {
                                "ArrowUp"
                            })
                            .size(px(13.))
                            .text_color(rgb(ACCENT)),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.inv.sort(key);
                        this.top();
                        cx.notify()
                    })),
            );
        }
        let list = uniform_list(
            "pods",
            self.inv.visible.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                this.first = range.start;
                this.trial.rendered = range.len();
                if this.feed.sequence == 121 && range.contains(&181) {
                    let row = &this.inv.entry(this.inv.visible[181]).row;
                    this.trial.visible_change =
                        row.uid == "fixture-181" && row.status == "ContainerCreating";
                }
                let selected = this.inv.selected();
                let max = this.inv.maxima;
                range
                    .map(|pos| {
                        let id = this.inv.visible[pos];
                        let e = this.inv.entry(id);
                        let r = &e.row;
                        let uid = r.uid.clone();
                        let mut item = line()
                            .gap_0()
                            .w_full()
                            .id(SharedString::from(uid.clone()))
                            .role(accesskit::Role::Row)
                            .aria_label(format!(
                                "{} {} {}",
                                r.name,
                                r.namespace.as_deref().unwrap_or_default(),
                                r.status
                            ))
                            .cursor_pointer()
                            .h(px(27.))
                            .border_b_1()
                            .border_color(rgb(0xf3efed))
                            .hover(|el| el.bg(rgb(0xfff6ef)))
                            .when(selected == Some(id), |el| {
                                el.bg(rgb(TINT)).hover(|s| s.bg(rgb(TINT)))
                            })
                            .on_click(cx.listener(move |this, _, w, cx| {
                                if this.inv.visible.contains(&id)
                                    && this.inv.entry(id).row.uid == uid
                                {
                                    this.select(id);
                                    w.focus(&this.focus, cx);
                                    cx.notify()
                                }
                            }));
                        for (index, (key, _)) in COLUMNS.iter().enumerate() {
                            let base = cell(w[index]);
                            item = item.child(match key {
                                Column::Name => base
                                    .when(selected == Some(id), |el| {
                                        el.border_l_3().border_color(rgb(ACCENT)).pl(px(7.))
                                    })
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(r.name.clone()),
                                Column::Namespace => {
                                    base.child(r.namespace.clone().unwrap_or_default())
                                }
                                Column::Containers => base.child(indicators(e)),
                                Column::Status => base.child(badge(&r.status)),
                                Column::Restarts => base.child(r.restarts.unwrap_or(0).to_string()),
                                Column::Cpu => base.child(usage(e.cpu, max[0], "m")),
                                Column::Memory => base.child(usage(e.memory, max[1], " Mi")),
                                Column::Ports => base.child(
                                    div()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .child(e.ports.clone()),
                                ),
                                Column::Owner => base.child(
                                    div()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .child(e.owner.clone()),
                                ),
                                Column::Age => {
                                    base.child(age(r.age_seconds.unwrap_or(0) + this.tick / 10))
                                }
                            });
                        }
                        item
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.scroll)
        .flex_1()
        .min_h_0()
        .w_full();
        let empty = if !self.inv.query.is_empty() || self.inv.pending {
            "No matching resources."
        } else {
            "No resources in this scope."
        };
        column()
            .flex_1()
            .id("table-scroll")
            .overflow_x_scroll()
            .child(
                column()
                    .w(px(table_width))
                    .h_full()
                    .flex_shrink_0()
                    .child(header)
                    .when(self.inv.visible.is_empty(), |el| {
                        el.child(div().p_3().text_color(rgb(MUTED)).child(empty))
                    })
                    .child(list),
            )
    }
}

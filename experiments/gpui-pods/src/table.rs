use crate::{style::*, workspace::Explorer};
pub(crate) mod nodes;
#[cfg(all(feature = "live", target_family = "wasm"))]
pub(crate) mod web;
use gpui::{prelude::*, *};
use gpui_pods::inventory::{Column, Entry};
const ROW_HEIGHT: f32 = 27.;
fn widths(total: f32, containers: usize) -> [f32; 10] {
    let mut w = [110., 99., 97., 135., 78., 88., 100., 78., 133., 62.];
    // 17 px per icon, 3 px gaps, two possible role breaks and 20 px cell padding.
    w[2] = 97f32.max(20. * containers as f32 + 27.);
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
fn usage(v: Option<f64>, max: f64, suffix: &str) -> Div {
    let Some(n) = v else {
        return div().text_color(rgb(MUTED)).child("—");
    };
    column()
        .w_full()
        .child(format!(
            "{}{suffix}",
            gpui_pods::inventory::usage::amount(n)
        ))
        .child(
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
                        .w(relative(if max > 0. { (n / max) as f32 } else { 0. })),
                ),
        )
}
pub(crate) fn table_focus(
    key: ElementId,
    window: &mut Window,
    cx: &mut Context<Explorer>,
) -> FocusHandle {
    window.with_global_id(key, |id, window| {
        window.with_element_state(id, |prev: Option<FocusHandle>, _| {
            let handle = prev.unwrap_or_else(|| cx.focus_handle().tab_index(0).tab_stop(true));
            (handle.clone(), handle)
        })
    })
}
pub(crate) fn reveal_child(row: Div, name: &'static str, i: usize, scroll: &ScrollHandle) -> Div {
    // Reveal on keyboard entry only, so subsequent wheel gestures stay in control.
    let scroll = scroll.clone();
    row.on_children_prepainted(move |bounds, w, _| {
        let Some(item) = bounds.get(i) else { return };
        // UniformList also renders its measurement row without painting
        // it. Record focus entry only once we know the actual bounds.
        let entered = w.with_global_id((name, i).into(), |id, w| {
            w.with_element_state(id, |prev: Option<()>, _| (prev.is_none(), ()))
        });
        if !entered {
            return;
        }
        let viewport = scroll.bounds();
        let left = viewport.left() + px(8.) - item.left();
        let right = viewport.right() - px(8.) - item.right();
        if left > px(0.) || right < px(0.) {
            let mut offset = scroll.offset();
            offset.x += if left > px(0.) { left } else { right };
            scroll.set_offset(offset);
            w.request_animation_frame();
        }
    })
}

// Keep rows a fixed height for the virtual list. The label is shared by
// the visible cell and its hover card, with no tooltip state per inventory row.
fn value_cell(base: Div, index: usize, width: f32, text: &str) -> Div {
    let label = SharedString::from(text.to_owned());
    let content = div()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis();
    if text.len() as f32 * 14. <= width - 20. {
        return base.child(content.child(label));
    }
    // Ask the layout that actually painted this label. Checking on hover
    // avoids a second text measurement for every visible cell on each frame.
    let styled = StyledText::new(label.clone());
    let layout = styled.layout().clone();
    let value = InteractiveText::new(label.clone(), styled).tooltip(move |_, _, cx| {
        (layout.text() != label.as_str()).then(|| cx.new(|_| Tip(label.to_string())).into())
    });
    base.child(content.id(("column", index)).child(value))
}
fn indicators(
    e: &Entry,
    scroll: &ScrollHandle,
    window: &mut Window,
    cx: &mut Context<Explorer>,
) -> Div {
    let mut out = line().gap(px(3.));
    let Some(pod) = e.row.pod.as_ref().filter(|p| !p.containers.is_empty()) else {
        return out.child("—");
    };
    for (i, c) in pod.containers.iter().enumerate() {
        let (glyph, fg, bg) = match c.state.as_str() {
            "ready" => ("Check", 0x086441, 0xd3f4e3),
            "failed" => ("X", 0xb31b32, 0xffdde1),
            "waiting" => ("Clock", 0x8a4c02, 0xffedc3),
            "unready" => ("Circle", 0x8a4c02, 0xffedc3),
            "completed" => ("CheckCheck", 0x614387, 0xf1eafb),
            _ => ("CircleHelp", INK, LINE),
        };
        let group = i > 0 && pod.containers[i - 1].role != c.role;
        let tip = SharedString::from(gpui_pods::pod_containers::indicator_label(c));
        // Keep focus local to the visible Pod and container across watch updates
        // and usage sorts, without a handle per container in the inventory.
        let key = SharedString::from(format!("indicator:{}:{}:{}", e.row.uid, c.role, c.name));
        let focus = table_focus(key.into(), window, cx);
        let focused = focus.is_focused(window);
        if focused {
            out = reveal_child(out, "reveal-indicator", i, scroll);
        }
        let mut indicator = line()
            // Refresh the hover card when a watch changes this label.
            // The row already scopes this ID by UID.
            .id(tip.clone())
            .role(accesskit::Role::Image)
            .focus_label(tip.clone(), "image")
            .track_focus(&focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, w, cx| {
                if event.keystroke.key == "escape" {
                    w.focus(&this.focus, cx);
                    cx.stop_propagation();
                    cx.notify()
                }
            }))
            .relative()
            .when(group, |el| el.ml(px(5.)))
            .flex_shrink_0()
            .size(px(17.))
            .bg(rgb(bg))
            .rounded(px(4.))
            .justify_center()
            .focus_visible(|s| s.border_2().border_color(rgb(ACCENT)))
            .text_color(rgb(fg))
            .child(icon(glyph).text_color(rgb(fg)).size(px(13.)));
        if focused {
            indicator = indicator.child(deferred(
                anchored()
                    .offset(point(px(0.), px(22.)))
                    .snap_to_window_with_margin(px(6.))
                    .child(tip_label(tip)),
            ));
        } else {
            indicator = indicator.tooltip(move |_, cx| cx.new(|_| Tip(tip.to_string())).into());
        }
        out = out.child(indicator);
    }
    out
}
impl Explorer {
    pub fn table(
        &mut self,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        #[cfg(feature = "live")]
        {
            let list = self.scroll.0.borrow();
            if list.deferred_scroll_to_item.is_none() {
                let mut offset = list.base_handle.offset();
                let top = (f32::from(-offset.y) / ROW_HEIGHT).floor() as usize;
                let next = self.viewport.restore(&self.inv, top);
                if top != next {
                    // Apply only the row delta to keep sub-row scroll precision.
                    offset.y += px(ROW_HEIGHT * (top as f32 - next as f32));
                    list.base_handle.set_offset(offset);
                }
            }
        }
        #[cfg(feature = "volume-browser")]
        let actions = self.volume_kind();
        #[cfg(not(feature = "volume-browser"))]
        let actions = false;
        #[cfg(feature = "live")]
        let workload_actions = self.workload_column();
        #[cfg(not(feature = "live"))]
        let workload_actions = false;
        let action_width = if actions { 44. } else { 0. };
        let trailing = if workload_actions { 70. } else { 0. };
        let columns = self.inv.columns();
        let w = if self.inv.kind.as_ref().is_none_or(|k| k.pods()) {
            widths(width, self.inv.max_containers).to_vec()
        } else {
            let workload = self
                .inv
                .kind
                .as_ref()
                .and_then(gpui_pods::inventory::related::target)
                .is_some();
            let mut widths: Vec<f32> = columns
                .iter()
                .map(|(key, title)| match key {
                    Column::Name if workload => 182.,
                    Column::Namespace if workload => 116.,
                    Column::Status if workload => 103.,
                    Column::Cpu | Column::Memory if workload_actions => 158.,
                    Column::Cpu | Column::Memory if workload => 193.,
                    Column::Conditions => 252.,
                    Column::Cpu | Column::Memory => 204.,
                    Column::Schedule => 128.,
                    Column::Address | Column::Version => 138.,
                    Column::Name => 212.,
                    Column::Age => 72.,
                    Column::Ready => 116.,
                    _ => 150f32.max(title.len() as f32 * 8. + 40.),
                })
                .collect();
            let extra = (width - action_width - trailing - widths.iter().sum::<f32>()).max(0.)
                / widths.len() as f32;
            for w in &mut widths {
                *w += extra;
            }
            widths
        };
        let table_width = action_width + trailing + w.iter().sum::<f32>();
        #[cfg(feature = "live")]
        let age_span = columns
            .iter()
            .position(|(key, _)| *key == Column::Age)
            .map(|i| {
                let start = action_width + w[..i].iter().sum::<f32>();
                start..start + w[i]
            });
        let mut header = line()
            .gap_0()
            .h(px(ROW_HEIGHT))
            .bg(rgb(BG))
            .text_color(rgb(MUTED))
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px(12.))
            .border_b_1()
            .border_color(rgb(LINE));
        if actions {
            header = header.child(cell(action_width))
        }
        for (index, (key, title)) in columns.iter().cloned().enumerate() {
            // The live Status heading can come and go. Preserve focus by
            // schema position, and use the visible index for layout only.
            let stable = self
                .inv
                .overview_columns()
                .iter()
                .position(|(id, _)| *id == key)
                .unwrap();
            let focus = table_focus(("column-focus", stable).into(), window, cx);
            if focus.is_focused(window) {
                header = reveal_child(
                    header,
                    "reveal-heading",
                    index + usize::from(actions),
                    &self.table_horizontal,
                );
            }
            header = header.child(
                cell(w[index])
                    .id(("heading", stable))
                    .role(accesskit::Role::Button)
                    .focus_label(
                        if self.inv.column == key {
                            format!(
                                "{title}, {}",
                                if self.inv.descending {
                                    "descending"
                                } else {
                                    "ascending"
                                }
                            )
                        } else {
                            title.clone()
                        },
                        "sort button",
                    )
                    .track_focus(&focus)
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
        if workload_actions {
            header = header.child(cell(trailing).px_0().justify_center().child("Actions"));
        }
        #[cfg(all(feature = "live", target_family = "wasm"))]
        {
            // Empty lists have no row processor invocation.
            self.web_table = Some(web::Table::default());
        }
        let list = uniform_list(
            "pods",
            self.inv.visible.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, window, cx| {
                #[cfg(not(feature = "live"))]
                {
                    this.first = range.start;
                    this.trial.rendered = range.len();
                    if this.feed.sequence == 121 && range.contains(&181) {
                        let row = &this.inv.entry(this.inv.visible[181]).row;
                        this.trial.visible_change =
                            row.uid == "fixture-181" && row.status == "ContainerCreating";
                    }
                }
                #[cfg(feature = "live")]
                let now = web_time::SystemTime::now()
                    .duration_since(web_time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs() as i64;
                #[cfg(feature = "live")]
                let age_visible = {
                    // GPUI measures row zero separately before rendering the viewport.
                    if range.start != 0 || range.len() > 1 || this.inv.visible.len() <= 1 {
                        this.viewport.capture(&this.inv, range.start);
                    }
                    // Save the final layout range, even if only row zero fits.
                    #[cfg(target_family = "wasm")]
                    if let Some(table) = &mut this.web_table {
                        table.range = range.clone();
                    }
                    this.ages = gpui_pods::inventory::AgeClock::new(now);
                    let left: f32 = (-this.table_horizontal.offset().x).into();
                    age_span
                        .as_ref()
                        .is_some_and(|span| span.start < left + width && span.end > left)
                };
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
                            .aria_label(e.row_label())
                            .cursor_pointer()
                            .h(px(ROW_HEIGHT))
                            .border_b_1()
                            .border_color(rgb(0xf3efed))
                            .hover(|el| el.bg(rgb(0xfff6ef)))
                            .when(selected == Some(id), |el| {
                                el.bg(rgb(TINT)).hover(|s| s.bg(rgb(TINT)))
                            })
                            .on_click(cx.listener(move |this, _, w, cx| {
                                if this.inv.visible_uid(id, &uid) {
                                    this.select(id, cx);
                                    w.focus(&this.focus, cx);
                                    cx.notify()
                                }
                            }));
                        #[cfg(feature = "volume-browser")]
                        if actions {
                            item = item
                                .child(cell(action_width).px_1().child(this.volume_button(id, cx)))
                        }
                        for (index, (key, _)) in columns.iter().enumerate() {
                            let base = cell(w[index]);
                            item = item.child(match key {
                                #[cfg(feature = "port-forwards")]
                                Column::Ports if this.can_forward_ports(e) => {
                                    this.port_cell(base, id, e, cx)
                                }
                                Column::Name => value_cell(
                                    base.when(selected == Some(id), |el| {
                                        el.border_l_3()
                                            .border_color(rgb(ACCENT))
                                            .text_color(rgb(ACCENT))
                                            .pl(px(7.))
                                    })
                                    .font_weight(FontWeight::MEDIUM),
                                    index,
                                    w[index],
                                    &r.name,
                                ),
                                Column::Namespace => value_cell(
                                    base,
                                    index,
                                    w[index],
                                    r.namespace.as_deref().unwrap_or_default(),
                                ),
                                Column::Containers => {
                                    base.child(indicators(e, &this.table_horizontal, window, cx))
                                }
                                Column::Status if !e.value(*key).is_empty() => {
                                    base.child(badge(e.list_status()))
                                }
                                Column::Status => base.child("—"),
                                Column::Restarts => base.child(r.restarts.unwrap_or(0).to_string()),
                                Column::Conditions => base.child(nodes::conditions(e)),
                                Column::Schedule => base.child(nodes::schedule(e)),
                                Column::Cpu | Column::Memory if r.node.is_some() => {
                                    base.child(nodes::usage(e, *key))
                                }
                                Column::Cpu | Column::Memory if r.pod.is_none() => {
                                    if let Some(cell) = this.inv.workload_cell(e, *key) {
                                        base.child(nodes::allocation(cell, *key))
                                    } else {
                                        base.text_color(rgb(MUTED)).child("—")
                                    }
                                }
                                Column::Cpu => base.child(usage(e.cpu, max[0], "m")),
                                Column::Memory => base.child(usage(e.memory, max[1], " Mi")),
                                #[cfg(feature = "live")]
                                Column::Age => {
                                    if age_visible {
                                        base.child(this.ages.label(e).unwrap_or_else(|| "—".into()))
                                    } else {
                                        base
                                    }
                                }
                                #[cfg(not(feature = "live"))]
                                Column::Age => base.child(
                                    r.age_seconds
                                        .map(|n| {
                                            gpui_pods::inventory::age_label(n + this.tick / 10)
                                        })
                                        .unwrap_or_else(|| "—".into()),
                                ),
                                _ => value_cell(base, index, w[index], e.value(*key)),
                            });
                        }
                        #[cfg(feature = "live")]
                        if workload_actions {
                            let (button, focused) = this.workload_button(id, window, cx);
                            let cell = cell(trailing).px_0().justify_center().child(button);
                            item = item.child(if focused {
                                reveal_child(cell, "reveal-workload", 0, &this.table_horizontal)
                            } else {
                                cell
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
        let empty = if self.inv.kind.is_some() && !self.inv.has_snapshot() {
            ""
        } else if !self.inv.query().is_empty() || self.inv.status_filter.is_some() {
            "No matching resources."
        } else {
            "No resources in this scope."
        };
        column()
            .flex_1()
            .id("table-scroll")
            .track_scroll(&self.table_horizontal)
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

//! Snapshot-backed Pod inspector pages, shared by desktop and the browser.
use super::metadata::Scroll;
use super::*;
use gpui_pods::inspection::{
    metadata::Document,
    pod::{Page, Section, Warning},
};
use std::collections::HashMap;
pub(super) struct View {
    page: Page,
    scroll: ScrollHandle,
    groups: HashMap<(usize, bool), ListState>,
    columns: usize,
    grid: Option<ListState>,
    long: HashMap<(usize, usize), LongField>,
}
struct LongField {
    scroll: ListState,
    chunks: Rc<Vec<SharedString>>,
}
impl View {
    fn new(mut page: Page) -> Self {
        let mut long = HashMap::new();
        let mut groups = HashMap::new();
        for (i, group) in page.sections.iter_mut().enumerate() {
            for (mounts, count) in [
                (false, group.fields.len()),
                (true, group.mounts.as_ref().map_or(0, Vec::len)),
            ] {
                if count > 12 {
                    groups.insert(
                        (i, mounts),
                        ListState::new(count, ListAlignment::Top, px(50.)),
                    );
                }
            }
            for (j, (_, value)) in group
                .fields
                .iter_mut()
                .chain(group.mounts.iter_mut().flatten())
                .enumerate()
            {
                if value.len() <= 512 && value.lines().nth(10).is_none() {
                    continue;
                }
                let doc = Document::plain(value);
                let chunks = (0..doc.len())
                    .map(|n| {
                        SharedString::from(
                            doc.display_chunk(value, n).unwrap_or_default().to_owned(),
                        )
                    })
                    .collect();
                // Only retain the list chunks for large fields.
                *value = String::new();
                long.insert(
                    (i, j),
                    LongField {
                        scroll: ListState::new(doc.len(), ListAlignment::Top, px(30.)),
                        chunks: Rc::new(chunks),
                    },
                );
            }
        }
        Self {
            page,
            long,
            columns: 0,
            grid: None,
            groups,
            scroll: ScrollHandle::new(),
        }
    }
    pub(super) fn resize(&mut self, width: f32) {
        let size = self.page.sections.len();
        let columns = (((width - 8.) / 306.).floor() as usize)
            .max(1)
            .min(size.max(1));
        if columns == self.columns {
            return;
        }
        if size > 12 {
            let next = ListState::new(size.div_ceil(columns), ListAlignment::Top, px(80.));
            if let Some(old) = &self.grid {
                let first = old
                    .logical_scroll_top()
                    .item_ix
                    .saturating_mul(self.columns)
                    .min(size - 1);
                next.scroll_to(ListOffset {
                    item_ix: first / columns,
                    ..Default::default()
                });
            }
            self.grid = Some(next);
        }
        self.columns = columns;
    }
    fn row(&self, row: usize, cx: &mut Context<Explorer>) -> Div {
        let first = row * self.columns;
        let sections =
            &self.page.sections[first..(first + self.columns).min(self.page.sections.len())];
        let mut line = line().w_full().items_start().gap(px(16.)).pb(px(8.));
        for (i, s) in sections.iter().enumerate() {
            line = line.child(group(self, s, first + i, cx));
        }
        for _ in sections.len()..self.columns {
            line = line.child(div().flex_1());
        }
        line
    }
}
impl LongField {
    fn render(&self, j: usize, key: &str, cx: &mut Context<Explorer>) -> Stateful<Div> {
        let chunks = self.chunks.clone();
        let scroll = self.scroll.clone();
        let area = column()
            .id(("long-field", j))
            .aria_label(key.to_owned())
            .flex_1()
            .border_1()
            .border_color(rgb(WHITE))
            .focus_visible(|el| el.border_color(rgb(ACCENT)));
        Scroll::List(scroll.clone()).with_keys(area, cx).child(
            list(scroll, move |n, _, _| {
                div()
                    .w_full()
                    .whitespace_normal()
                    .text_size(px(12.))
                    .min_h(px(18.))
                    .child(chunks[n].clone())
                    .into_any_element()
            })
            .w_full()
            .h(px(230.))
            .flex_shrink_0(),
        )
    }
}

pub(super) fn page(tab: &str, object: &Value) -> Option<View> {
    Some(View::new(match tab {
        "Overview" => Page::overview(object, format_timestamp),
        "Networking" => Page::networking(object),
        "Storage" => Page::storage(object),
        "Scheduling" => Page::scheduling(object),
        _ => return None,
    }))
}
impl Explorer {
    pub(super) fn pod_page(
        &self,
        mut body: Stateful<Div>,
        view: &View,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let page = &view.page;
        for (i, warn) in page.warnings.iter().enumerate() {
            let (message, label, tab, target) = match warn {
                Warning::Scheduling(reason) => (
                    if reason.is_empty() {
                        "Pod not scheduled".into()
                    } else {
                        format!("Pod not scheduled · {reason}")
                    },
                    "View events".to_string(),
                    "Events",
                    None,
                ),
                Warning::Container { name, detail } => (
                    format!("{name}  {detail}"),
                    format!("Inspect {name}"),
                    "Containers",
                    Some((name.clone(), false)),
                ),
            };
            body = body.child(
                line()
                    .flex_wrap()
                    .bg(rgb(0xfff5ee))
                    .text_color(rgb(0x8f361b))
                    .border_l(px(3.))
                    .border_color(rgb(0xdb6f38))
                    .py(px(5.))
                    .px(px(10.))
                    .mb(px(4.))
                    .child(
                        div()
                            .min_w_0()
                            .max_w_full()
                            .whitespace_normal()
                            .child(message),
                    )
                    .child(div().flex_1())
                    .child(
                        control(("inspect-warning", i), label.clone())
                            .max_w_full()
                            .border_0()
                            .bg(rgb(0xfff5ee))
                            .text_color(rgb(ACCENT))
                            .child(div().min_w_0().truncate().child(label))
                            .on_click(cx.listener(move |this, _, w, cx| {
                                this.open_tab(tab, target.clone(), w, cx)
                            })),
                    ),
            );
        }
        if page.sections.is_empty() {
            return body.child("No volumes declared.");
        }
        if let Some(state) = &view.grid {
            let body = body
                .overflow_hidden()
                .aria_label("Pod volumes")
                .border_1()
                .border_color(rgb(WHITE))
                .focus_visible(|el| el.border_color(rgb(ACCENT)));
            return Scroll::List(state.clone()).with_keys(body, cx).child(
                list(
                    state.clone(),
                    cx.processor(|this, index, _, cx| {
                        let Some(view) = this.state.panel.as_ref().and_then(|p| p.page.as_ref())
                        else {
                            return div().into_any_element();
                        };
                        view.row(index, cx).into_any_element()
                    }),
                )
                .flex_1()
                .min_h_0()
                .w_full(),
            );
        }
        body = Scroll::Block(view.scroll.clone()).with_keys(
            body.track_scroll(&view.scroll)
                .aria_label("Pod details")
                .border_1()
                .border_color(rgb(WHITE))
                .focus_visible(|el| el.border_color(rgb(ACCENT))),
            cx,
        );
        for i in 0..page.sections.len().div_ceil(view.columns) {
            body = body.child(view.row(i, cx));
        }
        body
    }
}
fn group(view: &View, group: &Section, i: usize, cx: &mut Context<Explorer>) -> Stateful<Div> {
    let mut body = column()
        .id(("pod-group", i))
        .flex_1()
        .child(section(group.title.clone()));

    for mounts in [false, true] {
        let fields = if mounts {
            let Some(m) = &group.mounts else { continue };
            if m.is_empty() {
                continue;
            }
            body = body.child(section("Mounts and devices"));
            m
        } else {
            &group.fields
        };
        if let Some(state) = view.groups.get(&(i, mounts)) {
            let block = column()
                .id(("pod-fields", usize::from(mounts)))
                .w_full()
                .flex_shrink_0()
                .border_1()
                .border_color(rgb(WHITE))
                .focus_visible(|el| el.border_color(rgb(ACCENT)))
                .aria_label(if mounts {
                    "Mounts and devices".to_owned()
                } else {
                    group.title.clone()
                });
            body = body.child(
                Scroll::List(state.clone()).with_keys(block, cx).child(
                    list(
                        state.clone(),
                        cx.processor(move |this, n, _, cx| {
                            let Some(view) =
                                this.state.panel.as_ref().and_then(|p| p.page.as_ref())
                            else {
                                return div().into_any_element();
                            };
                            field(view, i, mounts, n, cx).into_any_element()
                        }),
                    )
                    .h(px(328.))
                    .w_full()
                    .flex_shrink_0(),
                ),
            );
        } else {
            for n in 0..fields.len() {
                body = body.child(field(view, i, mounts, n, cx));
            }
        }
    }
    for c in &group.conditions {
        body = body.child(
            row()
                .child(
                    line()
                        .items_start()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_weight(FontWeight::MEDIUM)
                                .child(c.label.clone()),
                        )
                        .child(c.status.clone()),
                )
                .when(!c.explanation.is_empty(), |el| {
                    el.child(div().child(c.explanation.clone()))
                })
                .when_some(c.time.as_ref(), |el, t| {
                    el.child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(MUTED))
                            .child(format!("Condition transition · {t}")),
                    )
                }),
        );
    }
    if group.mounts.as_ref().is_some_and(Vec::is_empty) {
        body = body.child(section("Mounts and devices")).child(
            div()
                .text_size(px(12.))
                .text_color(rgb(MUTED))
                .child("Not mounted"),
        );
    }
    if group.fields.is_empty() && group.conditions.is_empty() && group.mounts.is_none() {
        body = body.child(
            div()
                .text_color(rgb(MUTED))
                .text_size(px(12.))
                .child("None reported."),
        );
    }
    body
}

fn row() -> Div {
    div()
        .w_full()
        .flex_shrink_0()
        .border_t_1()
        .border_color(rgb(LINE))
        .py(px(5.))
}
fn field(view: &View, i: usize, mounts: bool, n: usize, cx: &mut Context<Explorer>) -> Div {
    let group = &view.page.sections[i];
    let (j, (key, value)) = if mounts {
        (n + group.fields.len(), &group.mounts.as_ref().unwrap()[n])
    } else {
        (n, &group.fields[n])
    };
    let cell = if let Some(long) = view.long.get(&(i, j)) {
        long.render(j, key, cx).into_any_element()
    } else {
        div()
            .flex_1()
            .min_w_0()
            .whitespace_normal()
            .when(value.contains('\n'), |el| el.text_size(px(12.)))
            .child(value.clone())
            .into_any_element()
    };
    row()
        .flex()
        .gap(px(8.))
        .child(
            div()
                .w(relative(0.36))
                .min_w(px(90.))
                .flex_shrink_0()
                .text_color(rgb(MUTED))
                .child(key.clone()),
        )
        .child(cell)
}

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
    long: HashMap<(usize, usize), LongField>,
}
struct LongField {
    scroll: ListState,
    chunks: Rc<Vec<SharedString>>,
}
impl View {
    fn new(mut page: Page) -> Self {
        let mut long = HashMap::new();
        for (i, group) in page.sections.iter_mut().enumerate() {
            for (j, (_, value)) in group.fields.iter_mut().enumerate() {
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
        Self { page, long }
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
    match tab {
        "Overview" => Some(View::new(Page::overview(object, format_timestamp))),
        _ => None,
    }
}
impl Explorer {
    pub(super) fn pod_page(
        &self,
        mut body: Stateful<Div>,
        view: &View,
        width: f32,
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
        let columns = (((width - 8.) / 306.).floor() as usize)
            .max(1)
            .min(page.sections.len().max(1));
        for (row, sections) in page.sections.chunks(columns).enumerate() {
            let mut line = line().items_start().gap(px(16.)).mb(px(8.));
            for (i, section) in sections.iter().enumerate() {
                line = line.child(group(view, section, row * columns + i, cx));
            }
            for _ in sections.len()..columns {
                line = line.child(div().flex_1());
            }
            body = body.child(line);
        }
        body
    }
}
fn group(view: &View, group: &Section, i: usize, cx: &mut Context<Explorer>) -> Stateful<Div> {
    let mut body = column()
        .id(("pod-group", i))
        .flex_1()
        .child(section(group.title.clone()));
    let row = || {
        div()
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(LINE))
            .py(px(5.))
    };
    for (j, (key, value)) in group.fields.iter().enumerate() {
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
        body = body.child(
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
                .child(cell),
        );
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
    if group.fields.is_empty() && group.conditions.is_empty() {
        body = body.child(
            div()
                .text_color(rgb(MUTED))
                .text_size(px(12.))
                .child("None reported."),
        );
    }
    body
}

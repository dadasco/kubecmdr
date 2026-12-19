//! Labels and annotations use independent disclosures. Large groups and
//! values are virtualized inside the existing scrollable Overview.
use super::*;
use gpui_pods::inspection::metadata::{Document, Group, PREVIEW, collapsed};
use std::collections::HashMap;

const MAPS: [(&str, &str); 2] = [("labels", "Labels"), ("annotations", "Annotations")];
struct OpenValue {
    doc: Document,
    scroll: Scroll,
}
struct Entries {
    group: Group,
    open: HashMap<usize, OpenValue>,
    all: Option<ListState>,
}
pub(super) struct Metadata([Entries; 2]);
impl Metadata {
    pub(super) fn new(snapshot: &Snapshot) -> Self {
        Self(MAPS.map(|(key, _)| Entries {
            group: Group::new(&snapshot.object["metadata"][key]),
            open: HashMap::new(),
            all: None,
        }))
    }
    pub(super) fn collapse(&mut self) {
        for group in &mut self.0 {
            group.open.clear();
            group.all = None;
        }
    }
}

impl Panel {
    fn meta_pair(&self, g: usize, i: usize) -> Option<(&str, &str)> {
        let map = &self.data.details.value.as_ref()?.object["metadata"][MAPS[g].0];
        self.metadata.as_ref()?.0[g].group.get(map, i)
    }
    fn toggle_meta(&mut self, g: usize, i: usize) {
        let Some(metadata) = &mut self.metadata else {
            return;
        };
        let group = &mut metadata.0[g];
        if group.open.remove(&i).is_none() {
            let Some(snapshot) = &self.data.details.value else {
                return;
            };
            let Some((_, raw)) = group.group.get(&snapshot.object["metadata"][MAPS[g].0], i) else {
                return;
            };
            let doc = Document::new(raw);
            let scroll = if doc.len() > 1 {
                Scroll::List(ListState::new(doc.len(), ListAlignment::Top, px(30.)))
            } else {
                Scroll::Block(ScrollHandle::new())
            };
            group.open.insert(i, OpenValue { doc, scroll });
        }
        if let Some(scroll) = &group.all {
            scroll.remeasure_items(i..i + 1);
        }
    }
}

#[derive(Clone)]
pub(super) enum Scroll {
    List(ListState),
    Block(ScrollHandle),
}
impl Scroll {
    pub(super) fn with_keys(
        &self,
        element: Stateful<Div>,
        cx: &mut Context<Explorer>,
    ) -> Stateful<Div> {
        let scroll = self.clone();
        element.focusable().tab_index(0).on_key_down(cx.listener(
            move |_, event: &KeyDownEvent, _, cx| {
                let key = event.keystroke.key.as_str();
                let step = match key {
                    "up" => -36.,
                    "down" => 36.,
                    "pageup" => -140.,
                    "pagedown" => 140.,
                    "home" | "end" => 0.,
                    _ => return,
                };
                match &scroll {
                    Scroll::List(state) => match key {
                        "home" => state.scroll_to(Default::default()),
                        "end" => state.scroll_to_end(),
                        _ => state.scroll_by(px(step)),
                    },
                    Scroll::Block(handle) => {
                        let mut pos = handle.offset();
                        pos.y = match key {
                            "home" => px(0.),
                            "end" => -handle.max_offset().y,
                            _ => pos.y - px(step),
                        };
                        handle.set_offset(pos);
                    }
                }
                cx.stop_propagation();
                cx.notify();
            },
        ))
    }
}

impl Explorer {
    pub(super) fn metadata_view(
        &self,
        metadata: &Metadata,
        width: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let wide = width >= 808.;
        let mut body = div()
            .flex()
            .flex_shrink_0()
            .items_start()
            .min_w_0()
            .when(wide, |el| el.gap(px(24.)))
            .when(!wide, |el| el.flex_col());
        let stacked = width < 364.;
        for (g, (key, title)) in MAPS.iter().copied().enumerate() {
            let state = &metadata.0[g];
            let count = state.group.len();
            let mut section = column()
                .id(key)
                .min_w_0()
                .when(wide, |el| el.flex_1())
                .when(!wide, |el| el.w_full())
                .child(
                    line()
                        .h(px(33.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title)
                        .child(
                            div()
                                .rounded(px(5.))
                                .bg(rgb(BG))
                                .px(px(6.))
                                .child(count.to_string()),
                        ),
                );
            if let Some(scroll) = &state.all {
                let region = div()
                    .id("pairs")
                    .aria_label(title)
                    .border_1()
                    .border_color(rgb(WHITE))
                    .focus_visible(|el| el.border_color(rgb(ACCENT)))
                    .w_full()
                    .flex_shrink_0();
                section = section.child(
                    Scroll::List(scroll.clone()).with_keys(region, cx).child(
                        list(
                            scroll.clone(),
                            cx.processor(move |this, i, _, cx| {
                                this.metadata_row(g, i, stacked, cx)
                            }),
                        )
                        .w_full()
                        .h(px(370.))
                        .flex_shrink_0(),
                    ),
                );
            } else {
                for i in 0..count.min(PREVIEW) {
                    section = section.child(self.metadata_row(g, i, stacked, cx));
                }
            }
            if count > PREVIEW {
                let label = if state.all.is_some() {
                    format!("Show fewer {key}")
                } else {
                    format!("Show {} more {key}", count - PREVIEW)
                };
                section = section.child(
                    control(("more-metadata", g), label.clone())
                        .border_0()
                        .px_0()
                        .text_color(rgb(ACCENT))
                        .child(label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(meta) =
                                this.state.panel.as_mut().and_then(|p| p.metadata.as_mut())
                            {
                                let state = &mut meta.0[g];
                                if state.all.take().is_none() {
                                    state.all = Some(ListState::new(
                                        state.group.len(),
                                        ListAlignment::Top,
                                        px(48.),
                                    ));
                                } else {
                                    state.open.retain(|i, _| *i < PREVIEW);
                                }
                                cx.notify();
                            }
                        })),
                );
            }
            body = body.child(section);
        }
        body
    }

    fn metadata_row(
        &self,
        g: usize,
        i: usize,
        stacked: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(p) = &self.state.panel else {
            return div().into_any_element();
        };
        let Some((name, raw)) = p.meta_pair(g, i) else {
            return div().into_any_element();
        };
        let expanded = p.metadata.as_ref().unwrap().0[g].open.get(&i);
        let vertical = stacked || expanded.is_some();
        let mut line = div()
            .flex()
            .min_w_0()
            .w_full()
            .items_start()
            .flex_shrink_0()
            .when(vertical, |el| el.flex_col().gap(px(2.)))
            .when(!vertical, |el| el.gap(px(12.)))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(MUTED))
                    .whitespace_normal()
                    .when(vertical, |el| el.w_full())
                    .when(!vertical, |el| el.w(relative(0.46)).flex_shrink_0())
                    .child(name.to_owned()),
            );
        if collapsed(name, raw) {
            let label = if expanded.is_some() {
                "Hide value"
            } else {
                "Show value"
            };
            line = line.child(
                control(("meta-toggle", i), format!("{label} for {name}"))
                    .border_0()
                    .px_0()
                    .h(px(21.))
                    .text_size(px(12.))
                    .text_color(rgb(ACCENT))
                    .child(
                        icon(if expanded.is_some() {
                            "ChevronDown"
                        } else {
                            "ChevronRight"
                        })
                        .size(px(13.)),
                    )
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(panel) = &mut this.state.panel {
                            panel.toggle_meta(g, i);
                            cx.notify();
                        }
                    })),
            );
        } else {
            line = line.child(
                div()
                    .min_w_0()
                    .whitespace_normal()
                    .when(vertical, |el| el.w_full())
                    .when(!vertical, |el| el.flex_1())
                    .when(raw.is_empty(), |el| el.text_color(rgb(MUTED)))
                    .child(if raw.is_empty() {
                        "Empty".to_owned()
                    } else {
                        raw.to_owned()
                    }),
            );
        }
        let mut row = column()
            .id(("metadata-entry", i))
            .w_full()
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(LINE))
            .py(px(4.))
            .child(line);
        if let Some(open) = expanded {
            let block = column()
                .id("value")
                .w_full()
                .flex_shrink_0()
                .aria_label(format!("Value for {name}"))
                .focus_visible(|el| el.border_color(rgb(ACCENT)))
                .border_1()
                .border_color(rgb(BG))
                .rounded(px(6.))
                .mt(px(4.))
                .bg(rgb(BG))
                .px(px(8.))
                .py(px(6.));
            let block = open.scroll.with_keys(block, cx);
            row = row.child(match &open.scroll {
                Scroll::List(scroll) => block.child(
                    list(
                        scroll.clone(),
                        cx.processor(move |this, index, _, _| {
                            let Some(p) = &this.state.panel else {
                                return div().into_any_element();
                            };
                            let Some((_, raw)) = p.meta_pair(g, i) else {
                                return div().into_any_element();
                            };
                            let text = p
                                .metadata
                                .as_ref()
                                .and_then(|m| m.0[g].open.get(&i))
                                .and_then(|v| v.doc.display_chunk(raw, index))
                                .unwrap_or_default();
                            chunk(text).into_any_element()
                        }),
                    )
                    .h(px(158.))
                    .w_full()
                    .flex_shrink_0(),
                ),
                Scroll::Block(handle) => block
                    .track_scroll(handle)
                    .max_h(px(180.))
                    .overflow_y_scroll()
                    .child(chunk(open.doc.text(raw))),
            });
        }
        row.into_any_element()
    }
}
fn chunk(text: &str) -> Div {
    div()
        .w_full()
        .flex_shrink_0()
        .min_h(px(18.))
        .text_size(px(12.))
        .whitespace_normal()
        .child(text.to_owned())
}

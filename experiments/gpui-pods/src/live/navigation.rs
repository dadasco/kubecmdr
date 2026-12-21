use super::*;

const HEIGHT: f32 = 28.;

#[derive(Default)]
pub(super) struct MenuList {
    pub(super) matches: Matches,
    scroll: UniformListScrollHandle,
}
impl MenuList {
    pub(super) fn filter(&mut self, catalog: &Catalog, text: &str) {
        if self.matches.update(catalog, text) {
            self.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
        }
    }
}

impl Explorer {
    fn open_resource(&mut self, item: Item, cx: &mut Context<Self>) {
        match item {
            Item::Info => self.open_info(cx),
            Item::Flux => self.open_flux(cx),
            Item::Routes => self.open_routes(cx),
            #[cfg(feature = "port-forwards")]
            Item::Forwards => self.manage_forwards(cx),
            Item::Kind(i) => self.open_kind(i, cx),
            _ => {}
        }
    }

    pub(in crate::workspace) fn reset_picker(&mut self) {
        self.state.quick.filter(&self.state.catalog, "");
        self.state.quick.matches.highlight = None;
        self.state
            .quick
            .scroll
            .scroll_to_item_strict(0, ScrollStrategy::Top);
    }

    pub(in crate::workspace) fn resource_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let list = if self.menu == Some(Menu::Resource) && self.picker.read(cx).focus.is_focused(w)
        {
            &mut self.state.quick
        } else if self.menu.is_none() && self.nav.read(cx).focus.is_focused(w) {
            &mut self.state.sidebar
        } else {
            return false;
        };
        let key = event.keystroke.key.as_str();
        match key {
            "up" | "down" => {
                if let Some(position) = list.matches.step(key == "down") {
                    list.scroll
                        .scroll_to_item(position, ScrollStrategy::Nearest);
                }
            }
            "enter" => {
                if let Some(index) = list.matches.chosen() {
                    self.open_resource(index, cx);
                    w.focus(&self.focus, cx);
                }
            }
            _ => return false,
        }
        true
    }

    fn resource_row(
        &self,
        item: Item,
        highlight: bool,
        popup: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let catalog = &self.state.catalog;
        let label = catalog.label(item).to_owned();
        let base = line().h(px(HEIGHT)).w_full().overflow_hidden();
        match item {
            Item::Section(i) => base
                .child(
                    line()
                        .rounded(px(5.))
                        .bg(rgb(if popup { BG } else { RAISED }))
                        .w_full()
                        .h(px(24.))
                        .px(px(7.))
                        .child(icon(SECTIONS[i].1).text_color(rgb(if popup {
                            ACCENT
                        } else {
                            PEACH
                        })))
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(11.))
                                .child(label),
                        ),
                )
                .into_any_element(),
            Item::Group(i) => base
                .id(("api-group", i))
                .px_2()
                .text_size(px(12.))
                .text_color(rgb(if popup { MUTED } else { 0xd7cac4 }))
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(label.clone()),
                )
                .tooltip(move |_, cx| cx.new(|_| Tip(label.clone())).into())
                .into_any_element(),
            Item::Kind(_) | Item::Info | Item::Routes | Item::Forwards | Item::Flux => {
                let (id, full, active, discovered) = if let Item::Kind(i) = item {
                    let k = &catalog.kinds[i];
                    (
                        ElementId::from(("kind", i)),
                        catalog.full(i),
                        self.state.routes.is_none()
                            && self.state.flux.is_none()
                            && self.inv.kind.as_ref().is_some_and(|s| s.id == k.id),
                        k.section == "Discovered",
                    )
                } else if item == Item::Flux {
                    (
                        ElementId::from("flux"),
                        "FluxCD",
                        self.state.flux.is_some(),
                        false,
                    )
                } else if item == Item::Forwards {
                    (
                        ElementId::from("port-forwards"),
                        "Port Forwards",
                        false,
                        false,
                    )
                } else if item == Item::Routes {
                    (
                        ElementId::from("routes"),
                        "Routes",
                        self.state.routes.is_some(),
                        false,
                    )
                } else {
                    (
                        ElementId::from("cluster-info"),
                        "Info",
                        self.state.info.is_some(),
                        false,
                    )
                };
                let full = SharedString::from(full.to_owned());
                let mut button = control(id, full.clone())
                    .w_full()
                    .h(px(26.))
                    .pl(px(if discovered { 20. } else { 15. }))
                    .border_color(rgb(if popup { WHITE } else { CHROME }))
                    .text_color(rgb(match (popup, active) {
                        (true, true) => ACCENT,
                        (false, true) => PEACH,
                        (true, false) => INK,
                        (false, false) => LIGHT,
                    }))
                    .bg(rgb(match (popup, active) {
                        (true, true) => TINT,
                        (false, true) => 0x533629,
                        (true, false) => WHITE,
                        (false, false) => CHROME,
                    }))
                    .hover(move |e| e.bg(rgb(if popup { TINT } else { RAISED })))
                    .when(highlight, |b| {
                        b.border_color(rgb(if popup { ACCENT } else { PEACH }))
                    })
                    .focus_visible(move |s| s.border_color(rgb(if popup { ACCENT } else { PEACH })))
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(label),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.open_resource(item, cx);
                        w.focus(&this.focus, cx)
                    }));
                if discovered || full.len() > 19 {
                    button = button.tooltip(move |_, cx| cx.new(|_| Tip(full.to_string())).into());
                }
                base.child(button).into_any_element()
            }
        }
    }
    pub(in crate::workspace) fn resource_options(
        &self,
        popup: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let list = if popup {
            &self.state.quick
        } else {
            &self.state.sidebar
        };
        let count = list.matches.rows.len();
        if count == 0 {
            return div()
                .px_2()
                .pt_2()
                .text_size(px(12.))
                .child(if self.state.catalog.kinds.is_empty() {
                    ""
                } else {
                    "No matching resources."
                })
                .into_any_element();
        }
        uniform_list(
            if popup {
                "resource-options"
            } else {
                "nav-list"
            },
            count,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                let list = if popup {
                    &this.state.quick
                } else {
                    &this.state.sidebar
                };
                range
                    .filter_map(|pos| {
                        list.matches.rows.get(pos).map(|&item| {
                            this.resource_row(item, list.matches.highlight == Some(pos), popup, cx)
                        })
                    })
                    .collect()
            }),
        )
        .track_scroll(&list.scroll)
        .w_full()
        .min_h_0()
        .mt(px(6.))
        .when(popup, |el| {
            el.h(px(
                (count as f32 * HEIGHT).min((self.height - 165.).clamp(28., 350.))
            ))
        })
        .when(!popup, |el| el.flex_1())
        .into_any_element()
    }
}

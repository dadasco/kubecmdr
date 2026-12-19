//! Keep keyboard focus on the list while its visible rows are recycled.
use super::*;

const ROW_HEIGHT: f32 = 55.;

pub(super) struct Options {
    pub(super) focus: FocusHandle,
    cursor: usize,
    scroll: UniformListScrollHandle,
}

impl Options {
    pub(super) fn new(cx: &App) -> Self {
        Self {
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
            cursor: 0,
            scroll: UniformListScrollHandle::new(),
        }
    }

    pub(super) fn reset(&mut self) {
        self.cursor = 0;
        self.scroll = UniformListScrollHandle::new();
    }

    pub(super) fn rows(
        &self,
        projects: bool,
        count: usize,
        busy: bool,
        cx: &mut Context<Explorer>,
    ) -> Stateful<Div> {
        let id = if projects {
            "gke-projects"
        } else {
            "gke-clusters"
        };
        let list = uniform_list(
            id,
            count,
            cx.processor(move |this, range: std::ops::Range<usize>, w, cx| {
                let Some(p) = &this.state.chooser.cloud else {
                    return Vec::new();
                };
                let options = if projects {
                    &p.projects_list
                } else {
                    &p.results_list
                };
                let focused = options.focus.is_focused(w);
                let cursor = visible_cursor(&options.scroll, options.cursor, count);
                range
                    .filter_map(|index| {
                        let (title, detail, symbol, selected) = p.option(projects, index, cx)?;
                        let description = format!("{title} · {detail}");
                        let button = row_button(
                            (id, index),
                            title,
                            &detail,
                            Some(symbol),
                            None,
                            Some(selected),
                        )
                        .role(accesskit::Role::ListBoxOption)
                        .aria_selected(selected)
                        .aria_position_in_set(index + 1)
                        .aria_size_of_set(count)
                        .tab_stop(false)
                        .h(px(ROW_HEIGHT - 1.))
                        .overflow_hidden()
                        .when(selected, |el| el.bg(rgb(TINT)))
                        .when(focused && cursor == index, |el| {
                            el.aria_active_descendant()
                                .border_l_2()
                                .border_color(rgb(ACCENT))
                        })
                        .tooltip(move |_, cx| cx.new(|_| Tip(description.clone())).into())
                        .on_click(cx.listener(move |this, _, w, cx| {
                            if !this.state.busy
                                && let Some(p) = this.state.chooser.cloud.as_mut()
                            {
                                p.choose_row(projects, index, w, cx);
                                cx.notify();
                            }
                        }));
                        Some(
                            divider(div().h(px(ROW_HEIGHT)).overflow_hidden(), index).child(button),
                        )
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .size_full()
        .track_scroll(&self.scroll);
        let group = group()
            .id(if projects {
                "project-options"
            } else {
                "cluster-results"
            })
            .role(accesskit::Role::ListBox);
        #[cfg(target_family = "wasm")]
        let group = group.on_action(cx.listener(
            move |this, query: &crate::web_focus::DescribeFocus, _, cx| {
                let Some(p) = &this.state.chooser.cloud else {
                    return;
                };
                if count == 0 {
                    return;
                }
                let options = if projects {
                    &p.projects_list
                } else {
                    &p.results_list
                };
                let index = visible_cursor(&options.scroll, options.cursor, count);
                if let Some((title, detail, _, selected)) = p.option(projects, index, cx) {
                    let state = if selected { "selected" } else { "option" };
                    query.label(
                        &format!("{title}, {detail}, {} of {count}", index + 1),
                        state,
                    );
                }
            },
        ));
        group
            .aria_label(if projects { "Projects" } else { "Clusters" })
            .when(!busy, |el| el.track_focus(&self.focus))
            .mt_2()
            .h(px(2. + count.min(4) as f32 * ROW_HEIGHT))
            .child(list)
    }
}

impl Picker {
    fn option(
        &self,
        projects: bool,
        index: usize,
        cx: &App,
    ) -> Option<(&String, String, &'static str, bool)> {
        Some(if projects {
            let item = self.projects.get(*self.suggestions.get(index)?)?;
            (
                &item.id,
                item.name.clone(),
                "Cloud",
                self.project.read(cx).text == item.id,
            )
        } else {
            let item = self.form.page.as_ref()?.clusters.get(index)?;
            (
                &item.name,
                format!("{} · {}", item.location, item.status),
                "Server",
                self.form.selected == Some(index),
            )
        })
    }

    fn choose_row(&mut self, projects: bool, index: usize, w: &mut Window, cx: &mut App) {
        if projects {
            let Some(item) = self
                .suggestions
                .get(index)
                .and_then(|i| self.projects.get(*i))
            else {
                return;
            };
            if self.form.project_changed(&item.id) {
                self.cluster_task = None;
            }
            self.project.update(cx, |f, cx| f.set(&item.id, cx));
            self.filter_projects(cx);
            self.show_projects = false;
            w.focus(&self.project.read(cx).focus.clone(), cx);
        } else {
            self.form.select(index);
            self.results_list.cursor = index;
            w.focus(&self.results_list.focus, cx);
        }
        self.set_fields(cx);
        self.show_endpoints = false;
    }

    pub(super) fn list_key(&mut self, key: &str, w: &mut Window, cx: &mut App) -> bool {
        let projects = self.show_projects && self.projects_list.focus.is_focused(w);
        let (list, count) = if projects {
            (&mut self.projects_list, self.suggestions.len())
        } else if self.results_list.focus.is_focused(w) {
            (
                &mut self.results_list,
                self.form.page.as_ref().map_or(0, |p| p.clusters.len()),
            )
        } else {
            return false;
        };
        if count == 0 {
            return false;
        }
        let index = visible_cursor(&list.scroll, list.cursor, count);
        list.cursor = match key {
            "home" => 0,
            "end" => count - 1,
            "up" => index.saturating_sub(1),
            "down" => (index + 1).min(count - 1),
            "enter" | "space" => {
                self.choose_row(projects, index, w, cx);
                return true;
            }
            _ => return false,
        };
        list.scroll
            .scroll_to_item(list.cursor, ScrollStrategy::Nearest);
        true
    }
}

// A wheel gesture can move the previous cursor outside the rendered rows.
// Paint, announce and activate the same fully visible option in that case.
fn visible_cursor(handle: &UniformListScrollHandle, cursor: usize, count: usize) -> usize {
    let scroll = handle.0.borrow();
    // Another key may arrive before GPUI paints the requested scroll.
    if scroll.deferred_scroll_to_item.is_some() {
        return cursor;
    }
    let Some(size) = scroll.last_item_size else {
        return cursor;
    };
    let top = f32::from(-scroll.base_handle.offset().y);
    let bottom = top + f32::from(size.item.height);
    let first = ((top - 0.5) / ROW_HEIGHT).ceil() as usize;
    let end = ((bottom + 0.5) / ROW_HEIGHT).floor() as usize;
    cursor
        .clamp(first, end.saturating_sub(1).max(first))
        .min(count - 1)
}

#[cfg(test)]
mod tests {
    use super::{ROW_HEIGHT, visible_cursor};
    use gpui::{ItemSize, ScrollStrategy, UniformListScrollHandle, px, size};

    #[test]
    fn end_then_enter_before_the_next_frame_uses_the_requested_row() {
        let handle = UniformListScrollHandle::new();
        handle.0.borrow_mut().last_item_size = Some(ItemSize {
            item: size(px(400.), px(4. * ROW_HEIGHT)),
            contents: size(px(400.), px(1000. * ROW_HEIGHT)),
        });
        assert_eq!(visible_cursor(&handle, 999, 1000), 3);
        handle.scroll_to_item(999, ScrollStrategy::Nearest);
        assert_eq!(visible_cursor(&handle, 999, 1000), 999);
    }
}

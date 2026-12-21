use super::*;
impl Session {
    pub(super) fn focus_item(&mut self, i: usize) {
        let item = &self.graph.items[i];
        self.cursor = Some(item.node.row.uid.clone());
        if let Some(group) = item.group
            && self.expanded.insert(self.graph.groups[group].id.clone())
        {
            self.diagram = self.graph.diagram(&self.expanded);
            self.update_filter();
        }
        self.center(i);
    }
    fn center(&mut self, i: usize) {
        self.fit = false;
        self.camera.center(
            &self.diagram.cards[self.diagram.positions[i]],
            self.size.0,
            self.size.1,
        );
    }
    pub(super) fn zoom(&mut self, factor: f32, x: f32, y: f32) {
        self.fit = false;
        self.camera.zoom(factor, x, y);
        self.camera
            .constrain(&self.diagram, self.size.0, self.size.1);
    }
    pub(super) fn switch_group(&mut self, group: usize) {
        let g = &self.graph.groups[group];
        let first = g.members[0];
        if !self.expanded.remove(&g.id) {
            self.expanded.insert(g.id.clone());
        }
        self.diagram = self.graph.diagram(&self.expanded);
        self.cursor = Some(self.graph.items[first].node.row.uid.clone());
        self.update_filter();
        self.center(first);
    }
}

impl Explorer {
    pub(in crate::workspace::connected) fn filter_graph(
        &mut self,
        q: String,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.graph_mut() else {
            return;
        };
        if s.filter.query != q {
            s.filter.query = q;
            s.cursor = None;
            s.update_filter();
            cx.notify();
        }
    }
    pub(super) fn graph_choice(&mut self, choice: Choice, w: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = &mut self.state.flux else {
            return;
        };
        let Some(s) = &mut view.graph else {
            return;
        };
        w.focus(&view.focus, cx);
        s.picker = if s.picker == Some(choice) {
            None
        } else {
            Some(choice)
        };
        let (options, selected) = match choice {
            Choice::Kind => (&s.graph.kinds, &s.filter.kind),
            Choice::Status => (&s.graph.statuses, &s.filter.status),
        };
        s.options = std::iter::once(String::new())
            .chain(options.iter().cloned())
            .collect();
        s.option = s
            .options
            .iter()
            .position(|v| v == selected)
            .unwrap_or_default();
        s.option_scroll
            .scroll_to_item_strict(s.option, ScrollStrategy::Top);
        cx.notify();
    }
    pub(super) fn choose_graph_option(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(s) = self.graph_mut() else {
            return;
        };
        let Some(value) = s.options.get(i).cloned() else {
            return;
        };
        match s.picker.take() {
            Some(Choice::Kind) => s.filter.kind = value,
            Some(Choice::Status) => s.filter.status = value,
            None => return,
        }
        s.cursor = None;
        s.update_filter();
        cx.notify();
    }
    pub(super) fn clear_graph_filters(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.graph_mut() else {
            return;
        };
        s.filter = Filter::default();
        s.picker = None;
        s.cursor = None;
        s.update_filter();
        self.search.update(cx, |field, cx| field.clear(cx));
        cx.notify();
    }
    pub(super) fn jump_graph(&mut self, back: bool, cx: &mut Context<Self>) {
        let Some(s) = self.graph_mut() else {
            return;
        };
        s.picker = None;
        let len = s.matches.len();
        if len == 0 {
            return;
        }
        let current = s
            .cursor
            .as_ref()
            .and_then(|uid| s.graph.index(uid))
            .and_then(|i| s.matches.iter().position(|&id| i == id));
        let next = if back {
            (current.unwrap_or(0) + len - 1) % len
        } else {
            current.map_or(0, |i| (i + 1) % len)
        };
        s.focus_item(s.matches[next]);
        cx.notify();
    }
    pub(super) fn graph_card(
        &mut self,
        uid: &str,
        disclose: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = &mut self.state.flux else {
            return;
        };
        let Some(s) = &mut view.graph else {
            return;
        };
        let Some(i) = s.graph.index(uid) else {
            return;
        };
        w.focus(&view.focus, cx);
        s.picker = None;
        s.cursor = Some(uid.into());
        let item = &s.graph.items[i];
        if let Some(group) = item
            .group
            .filter(|&g| disclose || !s.expanded.contains(&s.graph.groups[g].id))
        {
            let selected = self
                .inv
                .selected()
                .and_then(|slot| s.graph.get(&self.inv.entry(slot).row.uid))
                .and_then(|item| item.group);
            let collapsing = s.expanded.contains(&s.graph.groups[group].id);
            if !collapsing || selected != Some(group) {
                s.switch_group(group);
            }
        } else if disclose {
            self.toggle_release(uid, cx);
        } else if let Some(inv) = item
            .node
            .inspector(self.state.generation, &self.state.catalog.kinds)
        {
            s.selected = Some(item.node.clone());
            s.probe = None;
            self.inv = inv;
            self.sync_panel(cx);
        }
        cx.notify();
    }
    pub(in crate::workspace::connected::flux) fn graph_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = e.keystroke.key.as_str();
        let Some(view) = &mut self.state.flux else {
            return false;
        };
        let Some(s) = &mut view.graph else {
            return false;
        };
        if s.picker.is_some() {
            match key {
                "escape" => s.picker = None,
                "up" | "down" | "home" | "end" => {
                    let last = s.options.len().saturating_sub(1);
                    s.option = match key {
                        "home" => 0,
                        "end" => last,
                        "up" => s.option.saturating_sub(1),
                        _ => (s.option + 1).min(last),
                    };
                    s.option_scroll
                        .scroll_to_item(s.option, ScrollStrategy::Nearest);
                }
                "enter" => {
                    let i = s.option;
                    self.choose_graph_option(i, cx);
                }
                _ => {
                    s.picker = None;
                    return false;
                }
            }
            return true;
        }
        if key == "escape" && self.inv.selected().is_none() {
            self.back_tree(w, cx);
            return true;
        }
        if self.search.read(cx).focus.is_focused(w) {
            if key != "enter" {
                return false;
            }
            self.jump_graph(e.keystroke.modifiers.shift, cx);
            return true;
        }
        if !view.focus.is_focused(w) {
            return false;
        }
        match key {
            "left" | "up" | "right" | "down" => self.jump_graph(matches!(key, "left" | "up"), cx),
            "home" | "end" => {
                if let Some(&i) = if key == "home" {
                    s.matches.first()
                } else {
                    s.matches.last()
                } {
                    s.focus_item(i);
                }
            }
            "enter" | "space" => {
                let Some(uid) = s.cursor.clone().or_else(|| {
                    s.matches
                        .first()
                        .map(|&i| s.graph.items[i].node.row.uid.clone())
                }) else {
                    return false;
                };
                self.graph_card(&uid, key == "space", w, cx);
            }
            "+" | "=" | "-" => s.zoom(
                if key == "-" { 0.8 } else { 1.25 },
                s.size.0 / 2.,
                s.size.1 / 2.,
            ),
            "0" => s.fit = true,
            _ => return false,
        }
        true
    }
}

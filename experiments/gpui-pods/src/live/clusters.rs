//! Connected cluster controls. Only selecting another cluster tears down the
//! active inventory. Profile work owns separate tasks from the watch.
use super::*;
use gpui_pods::live_protocol::connections::Mutation;
use profile::{primary, warning};

#[path = "cluster_dialog.rs"]
mod dialog;

enum Panel {
    List,
    Save,
    Manage,
    Add,
    Edit(Entry),
    Remove(Entry),
}

impl Panel {
    fn modal(&self) -> bool {
        !matches!(self, Self::List | Self::Save)
    }
}

#[derive(Clone, Copy)]
enum Item {
    Current,
    Saved(usize),
    Context(usize),
    Save,
    Manage,
    Add,
    Disconnect,
}

#[derive(Clone, Copy)]
enum SaveStatus {
    Idle,
    Saving,
    Saved,
    Failed(&'static str),
}

pub(in crate::workspace::connected) struct Controls {
    active: Value,
    label: String,
    panel: Panel,
    pub(in crate::workspace::connected) prompt_save: bool,
    input: Entity<Field>,
    save_draft: Option<String>,
    trigger: FocusHandle,
    focus: FocusHandle,
    autofocus: bool,
    cursor: usize,
    scroll: ScrollHandle,
    contexts: Vec<Entry>,
    context: String,
    expanded: bool,
    pending: Option<Task<()>>,
    feedback: SaveStatus,
    error: &'static str,
}

impl Controls {
    pub(in crate::workspace::connected) fn new(cx: &mut Context<Explorer>) -> Self {
        Self {
            active: Value::Null,
            label: String::new(),
            panel: Panel::List,
            prompt_save: false,
            input: cx.new(Field::display_name),
            save_draft: None,
            trigger: cx.focus_handle().tab_index(0).tab_stop(true),
            focus: cx.focus_handle(),
            autofocus: false,
            cursor: 0,
            scroll: ScrollHandle::new(),
            contexts: Vec::new(),
            context: String::new(),
            expanded: false,
            pending: None,
            feedback: SaveStatus::Idle,
            error: "",
        }
    }
}

impl Explorer {
    pub(in crate::workspace::connected) fn adding_cluster(&self) -> bool {
        matches!(self.state.clusters.panel, Panel::Add)
    }
    pub(super) fn cluster_profile_allowed(&self, storage: bool) -> bool {
        self.state.clusters.pending.is_none()
            && (self.adding_cluster()
                || (storage && matches!(self.state.clusters.panel, Panel::Edit(_))))
    }

    pub(in crate::workspace::connected) fn browse_clusters(
        &mut self,
        choice: Choice,
        cx: &mut Context<Self>,
    ) {
        if self.state.busy {
            return;
        }
        let Some(host) = self.state.host.clone() else {
            return;
        };
        self.state.busy = true;
        self.state.notice = "Loading…";
        self.picker.update(cx, |f, cx| f.clear(cx));
        self.state.chooser.task = Some(cx.spawn(async move |weak, cx| {
            let result = resolve(host, &choice, false).await;
            let _ = weak.update(cx, |this, cx| {
                this.state.busy = false;
                this.state.notice = "";
                match result {
                    Ok(Destination::Home(mut page)) => {
                        page.restore_tab_saved(this.state.chooser.take_tab_saved());
                        this.state.chooser = page;
                        this.refresh_cluster_label();
                    }
                    Ok(Destination::Choices(choices)) => {
                        if choices.is_empty() {
                            this.state.notice = "No matches available for this account.";
                        }
                        this.state.chooser.cloud = Some(choices);
                    }
                    _ => {
                        this.state.notice =
                            "Unable to open this source. Check access and try again."
                    }
                }
                cx.notify()
            });
        }));
        cx.notify();
    }

    pub(in crate::workspace::connected) fn set_current_cluster(&mut self, selection: &Value) {
        self.state.clusters.active = selection.clone();
        self.refresh_cluster_label();
    }

    pub(super) fn refresh_cluster_label(&mut self) {
        let c = &mut self.state.clusters;
        if c.active.is_null() {
            return;
        }
        let current = self.state.chooser.directory.current(&c.active);
        c.label = current.title.clone();
        self.state.cluster = if current.detail.is_empty() {
            current.title
        } else {
            format!("{} · {}", current.title, current.detail)
        };
    }

    pub(in crate::workspace::connected) fn offer_cluster_save(&mut self, cx: &mut Context<Self>) {
        let c = &mut self.state.clusters;
        if std::mem::take(&mut c.prompt_save)
            && self
                .state
                .chooser
                .directory
                .saved_entry(&c.active)
                .is_none()
        {
            self.cluster_panel(Panel::Save, cx);
        }
    }

    pub(in crate::workspace) fn cluster_mode(&self) -> &'static str {
        match self.state.chooser.mode {
            Mode::Hosted => "Hosted",
            Mode::LocalWeb => "Local web",
            _ => "Desktop",
        }
    }

    pub(in crate::workspace) fn cluster_label(&self) -> String {
        self.state.clusters.label.clone()
    }

    pub(in crate::workspace) fn cluster_feedback(&self, button: Stateful<Div>) -> Stateful<Div> {
        let c = &self.state.clusters;
        let (feedback, symbol, color) = match c.feedback {
            SaveStatus::Idle => ("", "", 0),
            SaveStatus::Saving => ("Saving…", "Clock", 0x82e1be),
            SaveStatus::Saved => ("Saved", "Check", 0x82e1be),
            SaveStatus::Failed(_) => ("Save failed", "TriangleAlert", 0xffb6ab),
        };
        let mut label = format!("Cluster {}", c.label);
        if !feedback.is_empty() {
            label.push_str(&format!(" · {feedback}"));
        }
        let tip = match c.feedback {
            SaveStatus::Failed(error) => format!("{}\n{error}", self.state.cluster),
            _ => self.state.cluster.clone(),
        };
        button
            .track_focus(&c.trigger)
            .aria_label(label)
            .when(self.menu != Some(Menu::Cluster), |el| {
                el.tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
            })
            .hover(|el| el.border_color(rgb(PEACH)))
            .focus_visible(|el| el.border_color(rgb(PEACH)))
            .when(self.menu == Some(Menu::Cluster), |el| {
                el.border_color(rgb(PEACH))
            })
            .when(!feedback.is_empty(), |el| {
                el.child(
                    line()
                        .text_size(px(12.))
                        .text_color(rgb(color))
                        .child(icon(symbol).text_color(rgb(color)))
                        .when(self.width > 600., |el| el.child(feedback)),
                )
            })
    }

    pub(in crate::workspace) fn open_cluster_list(&mut self, cx: &mut Context<Self>) {
        self.cluster_panel(Panel::List, cx)
    }

    fn cluster_panel(&mut self, panel: Panel, cx: &mut Context<Self>) {
        self.state.chooser.reset_panels();
        self.overlay = false;
        self.state.notice = "";
        self.menu = (!panel.modal()).then_some(Menu::Cluster);
        let c = &mut self.state.clusters;
        c.cursor = 0;
        c.expanded = false;
        c.scroll = ScrollHandle::new();
        c.autofocus = true;
        c.error = "";
        c.contexts.clear();
        match &panel {
            Panel::List => c.contexts = self.state.chooser.directory.unsaved_contexts(&c.active),
            Panel::Save => {
                if let SaveStatus::Failed(error) = c.feedback {
                    c.error = error;
                }
                let draft = c.save_draft.as_ref().unwrap_or(&c.label);
                c.input.update(cx, |field, cx| field.set(draft, cx));
            }
            Panel::Edit(entry) => {
                c.context = entry.selection()["context"]
                    .as_str()
                    .unwrap_or_default()
                    .into();
                c.input.update(cx, |field, cx| field.set(&entry.title, cx));
            }
            _ => {}
        }
        c.panel = panel;
        if self.adding_cluster() {
            self.reload_chooser(cx);
        } else {
            self.check_edit_storage(cx);
        }
        cx.notify();
    }

    fn dismiss_clusters(&mut self, back: bool, cx: &mut Context<Self>) {
        let c = &mut self.state.clusters;
        if c.panel.modal() && (self.state.busy || c.pending.is_some()) {
            return;
        }
        if back && c.expanded {
            c.expanded = false;
            cx.notify();
            return;
        }
        if back && matches!(c.panel, Panel::Edit(_) | Panel::Remove(_)) {
            self.cluster_panel(Panel::Manage, cx);
            return;
        }
        c.panel = Panel::List;
        c.contexts.clear();
        c.autofocus = true;
        self.menu = None;
        self.state.notice = "";
        self.state.chooser.reset_panels();
        cx.notify()
    }

    pub(in crate::workspace) fn focus_cluster_panel(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let c = &mut self.state.clusters;
        if !std::mem::take(&mut c.autofocus) {
            return;
        }
        if !c.panel.modal() && self.menu != Some(Menu::Cluster) {
            w.focus(&c.trigger, cx);
        } else if matches!(c.panel, Panel::Save | Panel::Edit(_)) {
            c.input.update(cx, |f, cx| f.focus_search(w, cx));
        } else {
            w.focus(&c.focus, cx);
        }
    }

    fn submit_cluster(&mut self, cx: &mut Context<Self>) {
        let c = &mut self.state.clusters;
        if c.pending.is_some() || self.state.busy {
            return;
        }
        let Some(host) = self.state.host.clone() else {
            return;
        };
        let text = &c.input.read(cx).text;
        let (action, selection) = match &c.panel {
            Panel::Save => (Mutation::Save(text), &c.active),
            Panel::Edit(entry) => (Mutation::Edit(text, &c.context), entry.selection()),
            Panel::Remove(entry) => (Mutation::Remove, entry.selection()),
            _ => return,
        };
        let saving = matches!(action, Mutation::Save(_));
        if saving {
            c.save_draft = Some(text.clone());
        }
        let change = match self.state.chooser.directory.mutation(action, selection) {
            Ok(change) => change,
            Err(error) => {
                c.error = error;
                if saving {
                    c.feedback = SaveStatus::Failed(c.error);
                }
                cx.notify();
                return;
            }
        };
        let local = self.state.chooser.is_local();
        c.error = "";
        if saving {
            c.feedback = SaveStatus::Saving;
        }
        // The task belongs to this connection's controls. Switching owners
        // drops it, so late replies cannot update the replacement catalog.
        c.pending = Some(cx.spawn(async move |weak, cx| {
            let result = if local {
                host.operation(change.command.clone())
                    .await
                    .and_then(|reply| change.accepts(&reply).then_some(()).ok_or_else(String::new))
            } else {
                Ok(())
            };
            let _ = weak.update(cx, |this, cx| {
                let c = &mut this.state.clusters;
                c.pending = None;
                if let Err(code) = result {
                    c.error = match code.as_str() {
                        "duplicate" => "This context is already saved.",
                        "invalid_label" => {
                            "Use a display name up to 256 bytes without control characters."
                        }
                        _ if saving => {
                            "Could not save this connection. Check profile access and try again."
                        }
                        _ => "Could not update saved clusters. Check profile access and try again.",
                    };
                    if saving {
                        c.feedback = SaveStatus::Failed(c.error);
                    }
                } else {
                    this.state.chooser.directory.apply(change);
                    if saving {
                        c.save_draft = None;
                        c.feedback = SaveStatus::Saved;
                    } else if c.save_draft.is_none() {
                        c.feedback = SaveStatus::Idle;
                    }
                    this.refresh_cluster_label();
                    if !saving {
                        this.cluster_panel(Panel::Manage, cx);
                    } else if matches!(this.state.clusters.panel, Panel::Save)
                        && this.menu == Some(Menu::Cluster)
                    {
                        this.dismiss_clusters(false, cx);
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn cluster_items(&self) -> Vec<Item> {
        let c = &self.state.clusters;
        let directory = &self.state.chooser.directory;
        let mut items = vec![Item::Current];
        items.extend(
            directory
                .saved
                .iter()
                .enumerate()
                .filter(|(_, e)| e.selection() != &c.active)
                .map(|(i, _)| Item::Saved(i)),
        );
        items.extend((0..c.contexts.len()).map(Item::Context));
        if directory.saved_entry(&c.active).is_none() {
            items.push(Item::Save);
        }
        items.extend([Item::Manage, Item::Add, Item::Disconnect]);
        items
    }

    fn select_cluster_item(&mut self, item: Item, cx: &mut Context<Self>) {
        if !matches!(item, Item::Current) && self.state.clusters.pending.is_some() {
            return;
        }
        match item {
            Item::Current => self.dismiss_clusters(false, cx),
            Item::Saved(i) => self.choose(self.state.chooser.directory.saved[i].choice.clone(), cx),
            Item::Context(i) => self.choose(self.state.clusters.contexts[i].choice.clone(), cx),
            Item::Save => self.cluster_panel(Panel::Save, cx),
            Item::Manage => self.cluster_panel(Panel::Manage, cx),
            Item::Add => self.cluster_panel(Panel::Add, cx),
            Item::Disconnect => self.catalog(cx),
        }
    }

    pub(in crate::workspace) fn cluster_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = e.keystroke.key.as_str();
        let c = &mut self.state.clusters;
        if self.menu != Some(Menu::Cluster) && !c.panel.modal() {
            if matches!(key, "up" | "down") && c.trigger.is_focused(w) {
                self.open_cluster_list(cx);
            } else {
                return false;
            }
        } else if key == "escape" {
            self.dismiss_clusters(true, cx);
        } else if key == "tab" {
            let modal = c.panel.modal();
            let focus = c.focus.clone();
            self.tab_focus(e, w, cx);
            if !focus.contains_focused(w, cx) {
                if modal {
                    // The inventory remains mounted behind this dialog. Wrap
                    // around its tab stops, including when all are disabled.
                    let first = w.focused(cx);
                    loop {
                        self.tab_focus(e, w, cx);
                        if focus.contains_focused(w, cx) {
                            break;
                        }
                        if w.focused(cx) == first {
                            w.focus(&focus, cx);
                            break;
                        }
                    }
                } else {
                    self.dismiss_clusters(false, cx);
                    self.state.clusters.autofocus = false;
                }
            }
        } else if matches!(c.panel, Panel::List) {
            let items = self.cluster_items();
            let c = &mut self.state.clusters;
            let count = if c.pending.is_some() { 1 } else { items.len() };
            c.cursor = match key {
                "home" => 0,
                "end" => count - 1,
                "up" => (c.cursor + count - 1) % count,
                "down" => (c.cursor + 1) % count,
                "enter" | "space" => {
                    let item = items[c.cursor.min(count - 1)];
                    self.select_cluster_item(item, cx);
                    cx.stop_propagation();
                    return true;
                }
                _ => return true,
            };
            c.scroll.scroll_to_item(c.cursor);
        } else if key == "enter" && c.input.read(cx).focus.is_focused(w) {
            self.submit_cluster(cx);
        } else {
            return true;
        }
        cx.notify();
        cx.stop_propagation();
        true
    }
}

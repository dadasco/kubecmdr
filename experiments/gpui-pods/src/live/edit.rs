//! One transient, host-owned edit, bound to the exact selected object and watch.
use super::*;
use gpui_pods::yaml_edit::{Action, Effect, Exit, Session};
use web_time::Instant;

#[path = "edit_view.rs"]
mod view;

// Keep a page of measurements on each side so paging through an
// unvisited section never seeks across zero-height, unmeasured rows.
const REVIEW_OVERDRAW: f32 = 768.;

pub(crate) struct Editor {
    target: Inspection,
    started: Instant,
    token: Rc<()>,
    name: String,
    kind: String,
    namespace: Option<String>,
    cluster: String,
    changes: ListState,
    review_number: usize,
    session: Session,
    draft: Option<Entity<Field>>,
    search: Entity<Field>,
    focus_draft: bool,
    discard_number: usize,
    keep_focus: FocusHandle,
    discard_focus: FocusHandle,
    return_focus: Option<FocusHandle>,
    sensitive: bool,
}

impl Editor {
    fn find(&self, previous: Option<bool>, cx: &mut Context<Explorer>) {
        if let Some(field) = &self.draft {
            let query = self.search.read(cx).text.clone();
            field.update(cx, |f, cx| {
                f.search_draft(&query, self.sensitive, previous, cx)
            });
            cx.notify();
        }
    }
    fn now(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }
    fn dirty(&self, cx: &App) -> bool {
        self.draft
            .as_ref()
            .is_some_and(|f| self.session.dirty(&f.read(cx).text))
    }
    fn sync(&self, cx: &mut Context<Explorer>) {
        Host::protect_draft(self.dirty(cx) || self.session.applying());
        if let Some(f) = &self.draft {
            let locked = self.session.locked
                || self.session.confirming()
                || self.session.preview.is_some()
                || self.session.pending.is_some();
            f.update(cx, |field, cx| {
                field.lock(locked);
                if self.session.locked || self.session.pending.is_some() {
                    field.clear_draft_error(cx);
                }
            });
        }
        cx.notify()
    }
}

fn cancel(host: Host, command: Value, cx: &mut Context<Explorer>) {
    cx.spawn(async move |_, cx| {
        let _ = bounded(
            &host,
            command,
            cx.background_executor().timer(Duration::from_secs(30)),
        )
        .await;
    })
    .detach()
}

impl Explorer {
    pub(in crate::workspace::connected) fn protect_window(w: &Window, cx: &mut Context<Self>) {
        let weak = cx.weak_entity();
        w.on_window_should_close(cx, move |w, cx| {
            weak.update(cx, |this, cx| this.request_exit(Exit::Window, w, cx))
                .unwrap_or(true)
        })
    }
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn can_quit(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        self.request_exit(Exit::Quit, w, cx)
    }
    #[cfg(target_os = "macos")]
    pub(crate) fn close_from_menu(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.request_exit(Exit::Window, w, cx) {
            w.remove_window();
        }
    }

    fn dismiss_editor(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.request_exit(Exit::Editor, w, cx);
    }
    fn request_exit(&mut self, target: Exit, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.action_sending() {
            return false;
        }
        let Some(e) = self.state.editor.as_mut() else {
            return true;
        };
        let already_open = e.session.confirming();
        if e.session.request_exit(target, e.dirty(cx)) {
            self.drop_editor(cx);
            self.focus_edit_trigger(w, cx);
            return true;
        }
        if !already_open && e.session.confirming() {
            e.discard_number += 1;
            e.return_focus = w.focused(cx);
            w.focus(&e.keep_focus, cx);
            e.sync(cx);
        }
        false
    }
    pub(super) fn focus_edit_trigger(&self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = &self.state.panel
            && self.can_edit_yaml()
        {
            w.focus(&panel.edit_trigger, cx);
        } else {
            w.focus(&self.focus, cx);
        }
    }
    fn discard_changes(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.state.editor.as_mut() else {
            return;
        };
        if e.session.applying() {
            return;
        }
        let Some(target) = e.session.take_exit() else {
            return;
        };
        self.drop_editor(cx);
        match target {
            Exit::Editor => self.focus_edit_trigger(w, cx),
            Exit::Window => w.remove_window(),
            Exit::Quit => cx.quit(),
        }
    }
    pub(in crate::workspace::connected) fn drop_editor(&mut self, cx: &mut Context<Self>) {
        if let Some(e) = self.state.editor.take() {
            Host::protect_draft(false);
            if let (Some(host), Some(cmd)) = (self.state.host.clone(), e.session.cancel()) {
                cancel(host, cmd, cx);
            }
            cx.notify()
        }
    }
    pub(super) fn can_edit_yaml(&self) -> bool {
        self.state.editor.is_none()
            && self.state.panel.as_ref().is_some_and(|p| {
                p.tab == "YAML"
                    && p.data.details.value.is_some()
                    && !p.data.details.failed
                    && p.details.is_none()
                    && self.state.editable
                    && self.current_target(&p.data)
            })
    }
    pub(in crate::workspace::connected) fn guard_edit(&mut self, cx: &mut Context<Self>) {
        if let Some(e) = self.state.editor.as_ref()
            && !e.session.locked
            && !self.current_target(&e.target)
        {
            let e = self.state.editor.as_mut().unwrap();
            e.session.invalidate();
            e.sync(cx);
        }
    }
    pub(in crate::workspace::connected) fn expire_review(&mut self, cx: &mut Context<Self>) {
        if let Some(e) = self.state.editor.as_mut()
            && e.session.expire(e.now())
        {
            e.focus_draft = true;
            e.sync(cx)
        }
    }
    pub(super) fn open_editor(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.can_edit_yaml() {
            return;
        }
        let Some(target) = Inspection::selected(
            &self.inv,
            self.state.connection.as_deref().unwrap_or_default(),
            self.state.generation,
        ) else {
            return;
        };
        let mut cmd = target.command(Read::Details);
        cmd["type"] = json!("beginYaml");
        let object = &cmd["object"];
        self.menu = None;
        self.drag = None;
        w.focus(&self.focus, cx);
        let panel = self.state.panel.as_mut().unwrap();
        panel.edit_result = None;
        panel.yaml_selection.clear();
        panel.yaml_copy = CopyStatus::Idle;
        let search = cx.new(|cx| Field::new("Search…", false, cx));
        cx.observe(&search, |this, search, cx| {
            if let Some(editor) = &this.state.editor
                && editor.search == search
            {
                editor.find(None, cx);
            }
        })
        .detach();
        self.state.editor = Some(Box::new(Editor {
            target,
            started: Instant::now(),
            token: Rc::new(()),
            name: object["name"].as_str().unwrap_or_default().into(),
            kind: self.inv.kind.as_ref().unwrap().kind.clone(),
            namespace: object["namespace"].as_str().map(str::to_owned),
            cluster: self.write_cluster(),
            review_number: 0,
            changes: ListState::new(0, ListAlignment::Top, px(REVIEW_OVERDRAW)),
            session: Session::default(),
            draft: None,
            search,
            focus_draft: false,
            discard_number: 0,
            keep_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            discard_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            return_focus: None,
            sensitive: false,
        }));
        self.send_edit(cmd, cx)
    }
    fn edit_action(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        self.guard_edit(cx);
        let Some(e) = self.state.editor.as_mut() else {
            return;
        };
        if e.session.confirming() {
            return;
        }
        let Some(field) = &e.draft else { return };
        if action == Action::Review && field.read(cx).oversized() {
            return;
        }
        let command = e.session.request(action, &field.read(cx).text, e.now());
        e.sync(cx);
        if let Some(cmd) = command {
            w.focus(&self.focus, cx);
            self.send_edit(cmd, cx);
        }
    }
    fn send_edit(&mut self, cmd: Value, cx: &mut Context<Self>) {
        let Some(host) = self.state.host.clone() else {
            return;
        };
        let token = self.state.editor.as_ref().unwrap().token.clone();
        cx.spawn(async move |weak, cx| {
            let deadline = cx.background_executor().timer(Duration::from_secs(30));
            let reply = bounded(&host, cmd, deadline).await;
            let abandoned = reply
                .as_ref()
                .ok()
                .filter(|v| v["type"] == "yamlDraft")
                .and_then(|v| v["edit"].as_str())
                .map(str::to_owned);
            let kept = weak
                .update(cx, |this, cx| this.receive_edit(&token, reply, cx))
                .unwrap_or(false);
            if !kept && let Some(edit) = abandoned {
                let deadline = cx.background_executor().timer(Duration::from_secs(30));
                let _ = bounded(&host, json!({"type":"cancelYaml","edit":edit}), deadline).await;
            }
        })
        .detach();
        cx.notify()
    }

    fn receive_edit(
        &mut self,
        token: &Rc<()>,
        reply: Result<Value, String>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.guard_edit(cx);
        let Some(e) = self
            .state
            .editor
            .as_mut()
            .filter(|e| Rc::ptr_eq(&e.token, token))
        else {
            return false;
        };
        let effect = e.session.finish(reply, e.now());
        let retained = matches!(effect, Effect::Draft(_));
        match effect {
            Effect::Draft(yaml) => {
                let field = cx.new(|cx| Field::draft(yaml, e.session.baseline.clone(), cx));
                cx.observe(&field, |this, field, cx| {
                    if let Some(e) = this.state.editor.as_ref()
                        && e.draft.as_ref() == Some(&field)
                    {
                        Host::protect_draft(e.dirty(cx) || e.session.applying());
                        cx.notify()
                    }
                })
                .detach();
                e.draft = Some(field);
                e.find(None, cx);
            }
            Effect::Finished(mut value) => {
                let msg = if value["written"] == false {
                    "No changes needed."
                } else if value["adjusted"] == true {
                    "Applied with Kubernetes adjustments."
                } else {
                    "Changes applied."
                };
                value["type"] = json!("details");
                e.target.finish(Read::Details, Some(value));
                if !e.target.details.failed
                    && let Some(p) = self.state.panel.as_mut()
                    && p.data.matches(
                        &self.inv,
                        self.state.connection.as_deref().unwrap_or_default(),
                        self.state.generation,
                    )
                {
                    Host::protect_draft(false);
                    let e = self.state.editor.take().unwrap();
                    p.details = None;
                    p.data.details = e.target.details;
                    p.update_details(
                        &self.state.find.read(cx).text,
                        self.inv.kind.as_ref().is_some_and(Kind::pods),
                    );
                    p.edit_result = Some(msg);
                    p.restore_edit_focus = true;
                    self.refresh(cx);
                    return true;
                }
                e.session.invalidate();
                e.session.notice =
                    "Cannot verify the result. Check the current resource before editing again.";
            }
            Effect::Invalid(error) => {
                if let Some(field) = &e.draft {
                    field.update(cx, |f, cx| f.report_draft_error(error, cx));
                }
            }
            Effect::Stay => {}
        }
        // A rechecked preview is a new decision. Start at its heading again.
        if let Some(preview) = &e.session.preview {
            e.review_number += 1;
            e.changes.reset(preview.rows.len() + 1);
            e.changes.scroll_to(Default::default());
        }
        e.focus_draft = e.session.preview.is_none() && !e.session.confirming();
        e.sync(cx);
        retained
    }
}

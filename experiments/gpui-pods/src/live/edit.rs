//! One transient, host-owned edit, bound to the exact selected object and watch.
use super::*;
use gpui_pods::yaml_edit::{Action, Effect, Session};
use web_time::Instant;

#[path = "edit_view.rs"]
mod view;

pub(crate) struct Editor {
    target: Inspection,
    started: Instant,
    token: Rc<()>,
    title: String,
    location: String,
    session: Session,
    draft: Option<Entity<Field>>,
    search: Entity<Field>,
    focus_draft: bool,
    discard: bool,
    missed: bool,
}

impl Editor {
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
                || self.discard
                || self.session.preview.is_some()
                || self.session.pending.is_some();
            f.update(cx, |field, _| field.lock(locked));
        }
        cx.notify()
    }
}

// A transport timeout cannot establish whether a patch reached Kubernetes.
async fn bounded(host: &Host, command: Value, deadline: Task<()>) -> Result<Value, String> {
    let mut request = std::pin::pin!(host.yaml(command));
    let mut deadline = std::pin::pin!(deadline);
    std::future::poll_fn(|ctx| {
        if deadline.as_mut().poll(ctx).is_ready() {
            std::task::Poll::Ready(Err("timeout".into()))
        } else {
            request.as_mut().poll(ctx)
        }
    })
    .await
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
            weak.update(cx, |this, cx| {
                this.dismiss_editor(w, cx);
                this.state.editor.is_none()
            })
            .unwrap_or(true)
        })
    }
    fn dismiss_editor(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.state.editor.as_mut() else {
            return;
        };
        if e.session.applying() {
            return;
        }
        w.focus(&self.focus, cx);
        if e.dirty(cx) {
            e.discard = true;
            e.sync(cx)
        } else {
            self.drop_editor(cx);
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
    fn current_edit_target(&self, target: &Inspection) -> bool {
        self.state.editable
            && self.state.flux.is_none()
            && self.state.info.is_none()
            && self.state.routes.is_none()
            && matches!(
                self.state.watch.health,
                Health::Loaded | Health::Live | Health::Manual
            )
            && self
                .state
                .connection
                .as_ref()
                .is_some_and(|id| target.matches(&self.inv, id, self.state.generation))
    }
    pub(super) fn can_edit_yaml(&self) -> bool {
        self.state.editor.is_none()
            && self.state.panel.as_ref().is_some_and(|p| {
                p.tab == "YAML"
                    && p.data.details.value.is_some()
                    && !p.data.details.failed
                    && p.details.is_none()
                    && self.current_edit_target(&p.data)
            })
    }
    pub(in crate::workspace::connected) fn guard_edit(&mut self, cx: &mut Context<Self>) {
        if let Some(e) = self.state.editor.as_ref()
            && !e.session.locked
            && !self.current_edit_target(&e.target)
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
        let title = format!(
            "{}  ·  {}",
            object["name"].as_str().unwrap_or_default(),
            self.inv.kind.as_ref().unwrap().kind
        );
        let scope = object["namespace"].as_str().map_or_else(
            || "Cluster-wide".to_owned(),
            |ns| format!("Namespace  {ns}"),
        );
        let location = format!("Cluster  {}    ·    {scope}", self.state.cluster);
        self.menu = None;
        self.drag = None;
        w.focus(&self.focus, cx);
        self.state.panel.as_mut().unwrap().edit_result = None;
        self.state.editor = Some(Box::new(Editor {
            target,
            started: Instant::now(),
            token: Rc::new(()),
            title,
            location,
            session: Session::default(),
            draft: None,
            search: cx.new(|cx| Field::new("Find in draft", false, cx)),
            focus_draft: false,
            discard: false,
            missed: false,
        }));
        self.send_edit(cmd, cx)
    }
    fn edit_action(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        self.guard_edit(cx);
        let Some(e) = self.state.editor.as_mut() else {
            return;
        };
        if e.discard {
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
                let field = cx.new(|cx| Field::draft(yaml, cx));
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
                e.missed = false;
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
                    self.refresh(cx);
                    return true;
                }
                e.session.invalidate();
                e.session.notice =
                    "Cannot verify the result. Check the current resource before editing again.";
            }
            Effect::Stay => {}
        }
        e.focus_draft = e.session.preview.is_none() && !e.discard;
        e.sync(cx);
        retained
    }
}

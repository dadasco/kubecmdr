//! Deployment and StatefulSet operations use a fresh permission check for each dialog.
use super::*;
use gpui_pods::workload_actions::Action::{Delete, Restart, Scale};
use gpui_pods::workload_actions::{Access, Action, Session, Stage, replicas};

pub(crate) struct Dialog {
    token: Rc<()>,
    target: Inspection,
    cluster: String,
    session: Session,
    input: Entity<Field>,
    focus: bool,
}
#[derive(Clone, Copy)]
enum RequestKind {
    Access(Action),
    Scale,
    Submit,
}

impl Explorer {
    pub(super) fn actions_available(&self) -> bool {
        cfg!(feature = "workload-actions")
            && self.state.editor.is_none()
            && self.state.actions.is_none()
            && self.inv.kind.as_ref().is_some_and(Session::supported)
            && self
                .state
                .panel
                .as_ref()
                .is_some_and(|p| self.current_target(&p.data))
    }
    pub(super) fn open_actions(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.actions_available() {
            return;
        }
        let Some(target) = Inspection::selected(
            &self.inv,
            self.state.connection.as_deref().unwrap_or_default(),
            self.state.generation,
        ) else {
            return;
        };
        let Some(session) = Session::new(
            self.inv.kind.as_ref().unwrap(),
            target.command(Read::Details)["object"].take(),
        ) else {
            return;
        };
        let input = cx.new(Field::value);
        cx.observe(&input, |_, _, cx| cx.notify()).detach();
        self.menu = None;
        self.drag = None;
        w.focus(&self.focus, cx);
        self.state.actions = Some(Box::new(Dialog {
            target,
            token: Rc::new(()),
            session,
            cluster: self.write_cluster(),
            input,
            focus: false,
        }));
        for a in [Restart, Scale, Delete] {
            let command = self.state.actions.as_ref().unwrap().session.check(a);
            self.run_action(RequestKind::Access(a), command, cx);
        }
        cx.notify()
    }
    pub(in crate::workspace::connected) fn guard_actions(&mut self, cx: &mut Context<Self>) {
        if let Some(d) = self.state.actions.as_ref()
            && !self.current_target(&d.target)
        {
            self.state.actions.as_mut().unwrap().session.invalidate();
            cx.notify()
        }
    }
    pub(super) fn action_sending(&self) -> bool {
        self.state
            .actions
            .as_ref()
            .is_some_and(|d| matches!(d.session.stage, Stage::Sending(_)))
    }
    pub(in crate::workspace::connected) fn drop_actions(&mut self, cx: &mut Context<Self>) {
        if self.state.actions.take().is_some() {
            Host::protect_draft(false);
            cx.notify()
        }
    }
    fn close_actions(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.action_sending() {
            return;
        }
        let refresh = self.state.actions.as_ref().is_some_and(|d| {
            matches!(
                d.session.stage,
                Stage::Done(_) | Stage::Unknown | Stage::Denied | Stage::Rejected
            )
        });
        self.drop_actions(cx);
        w.focus(&self.focus, cx);
        if refresh {
            self.refresh(cx);
            self.fetch(Read::Details, cx);
        }
    }
    fn choose_action(&mut self, a: Action, w: &mut Window, cx: &mut Context<Self>) {
        self.guard_actions(cx);
        let Some(d) = self.state.actions.as_mut() else {
            return;
        };
        w.focus(&self.focus, cx);
        d.input.update(cx, |field, _| {
            field.placeholder = if a == Scale {
                "Replicas"
            } else {
                "Workload name"
            }
        });
        if let Some(cmd) = d.session.choose(a) {
            self.run_action(RequestKind::Scale, cmd, cx);
        } else {
            d.focus = d.session.stage == Stage::Confirm(Delete)
        }
        cx.notify()
    }
    fn submit_action(&mut self, a: Action, w: &mut Window, cx: &mut Context<Self>) {
        self.guard_actions(cx);
        let Some(d) = self.state.actions.as_mut() else {
            return;
        };
        if d.session.stage != Stage::Confirm(a) {
            return;
        }
        let Some(cmd) = d.session.submit(&d.input.read(cx).text) else {
            return;
        };
        w.focus(&self.focus, cx);
        Host::protect_draft(true);
        self.run_action(RequestKind::Submit, cmd, cx);
        cx.notify()
    }
    fn run_action(&self, kind: RequestKind, cmd: Value, cx: &mut Context<Self>) {
        let Some(host) = self.state.host.clone() else {
            return;
        };
        let token = self.state.actions.as_ref().unwrap().token.clone();
        cx.spawn(async move |weak, cx| {
            let deadline = cx.background_executor().timer(Duration::from_secs(30));
            let reply = bounded(&host, cmd, deadline).await;
            let _ = weak.update(cx, |this, cx| {
                this.guard_actions(cx);
                let Some(d) = this
                    .state
                    .actions
                    .as_mut()
                    .filter(|d| Rc::ptr_eq(&d.token, &token))
                else {
                    return;
                };
                match kind {
                    RequestKind::Access(a) => d.session.checked(a, reply.unwrap_or(Value::Null)),
                    RequestKind::Scale => {
                        d.session.read_scale(reply.unwrap_or(Value::Null));
                        if let Some(n) = d.session.current() {
                            d.input.update(cx, |f, cx| f.set(&n.to_string(), cx));
                            d.focus = true
                        }
                    }
                    RequestKind::Submit => {
                        Host::protect_draft(false);
                        match reply {
                            Ok(value) => d.session.finish(value),
                            Err(code) => d.session.failed(&code),
                        }
                    }
                }
                cx.notify()
            });
        })
        .detach()
    }

    pub(in crate::workspace) fn actions_area(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let d = self.state.actions.as_mut().unwrap();
        let s = &d.session;
        if std::mem::take(&mut d.focus) && matches!(s.stage, Stage::Confirm(Scale | Delete)) {
            d.input.update(cx, |f, cx| f.focus_search(w, cx))
        }
        let title = match s.stage {
            Stage::Confirm(a) => format!("{} {}?", a.label(), s.kind()),
            Stage::Sending(a) => format!("{} requested…", a.label()),
            _ => format!("{} actions", s.kind()),
        };
        let mut panel = column()
            .p_4()
            .gap_3()
            .w(px(460.))
            .max_w_full()
            .max_h_full()
            .bg(rgb(WHITE))
            .rounded_lg()
            .child(div().text_size(px(17.)).child(title))
            .child(
                column()
                    .flex_shrink_0()
                    .gap_1()
                    .bg(rgb(BG))
                    .p_2()
                    .child(format!("{}    {}", s.kind(), s.name()))
                    .child(format!("Namespace    {}", s.namespace()))
                    .child(format!("Cluster    {}", d.cluster)),
            );
        let mut buttons = line().justify_end();
        if !matches!(s.stage, Stage::Sending(_)) {
            let label = if matches!(s.stage, Stage::Menu | Stage::Reading | Stage::Confirm(_)) {
                "Cancel"
            } else {
                "Close"
            };
            buttons = buttons.child(
                control("cancel-action", label)
                    .child(label)
                    .on_click(cx.listener(|this, _, w, cx| this.close_actions(w, cx))),
            )
        }
        match s.stage {
            Stage::Menu => {
                for action in [Restart, Scale, Delete] {
                    panel = panel.child(d.menu_item(action,cx));
                }
            }
            Stage::Reading => panel = panel.child("Loading replicas…"),
            Stage::Stale => panel = panel.child(
                "The selected resource is no longer available. Refresh before trying again.",
            ),
            Stage::ReadFailed => panel = panel.child("Could not read replicas. Refresh and try again."),
            Stage::Denied => panel=panel.child("Kubernetes denied access to this workload."),
            Stage::Rejected => panel=panel.child("Request rejected. Refresh and check the workload before trying again."),
            Stage::Unknown => panel = panel.child(
                "Could not confirm the result. Check the workload before requesting another change.",
            ),
            Stage::Sending(_) => panel = panel.child("Waiting for Kubernetes…"),
            Stage::Done(action) => {
                let message = match action {
                    Restart => "Restart requested.",
                    Scale => "Scale request accepted.",
                    Delete => "Deletion requested.",
                };
                panel = panel.child(message);
            }
            Stage::Confirm(action) => {
                let enabled = s.allowed(&d.input.read(cx).text);
                let submit = control("submit-action",action.label())
                    .child(action.label())
                    .bg(rgb(TINT))
                    .text_color(rgb(ACCENT))
                    .when(!enabled, inactive)
                    .when(enabled, |el| el.on_click(cx.listener(move |this,event:&ClickEvent,w,cx| {
                        if event.click_count() <= 1 {
                            this.submit_action(action,w,cx)
                        }
                    })));
                buttons = buttons.child(submit);
                panel = d.confirmation(panel,action,cx);
            }
        }
        column()
            .size_full()
            .p_3()
            .bg(rgb(CHROME))
            .items_center()
            .justify_center()
            .text_color(rgb(INK))
            .text_size(px(13.))
            .line_height(px(19.))
            .when(cfg!(target_family = "wasm"), |el| el.font_family("Inter"))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, w, cx| {
                match e.keystroke.key.as_str() {
                    "escape" => this.close_actions(w, cx),
                    "tab" => {
                        if e.keystroke.modifiers.shift {
                            w.focus_prev(cx)
                        } else {
                            w.focus_next(cx)
                        }
                    }
                    _ => return,
                }
                cx.stop_propagation()
            }))
            .child(
                panel
                    .child(buttons)
                    .id("workload-dialog")
                    .overflow_y_scroll(),
            )
    }
}

impl Dialog {
    fn menu_item(&self, action: Action, cx: &mut Context<Explorer>) -> Div {
        let access = self.session.access(action);
        let message = match access {
            Access::Checking => "Checking permissions…",
            Access::Allowed => "",
            Access::Denied => "Permission denied",
            Access::Unknown => "Could not verify access. Reopen to retry.",
        };
        let trigger = control(action.label(), action.label())
            .w(px(96.))
            .child(action.label())
            .when(action == Delete, |el| el.text_color(rgb(ACCENT)))
            .when(access != Access::Allowed, inactive)
            .when(access == Access::Allowed, |el| {
                el.on_click(cx.listener(move |this, _, w, cx| this.choose_action(action, w, cx)))
            });
        line()
            .flex_wrap()
            .child(trigger)
            .child(div().text_color(rgb(MUTED)).child(message))
    }

    fn confirmation(&self, panel: Div, action: Action, cx: &mut Context<Explorer>) -> Div {
        let stateful = self.session.kind() == "StatefulSet";
        match action {
            Restart=>panel.child(if stateful {
                "Restart updates the Pod template. OnDelete leaves existing Pods running. A rolling update partition can limit which Pods restart."
            } else {
                "Kubernetes replaces Pods using the deployment’s rollout strategy. A paused deployment waits until resumed."
            }),
            Delete=>{
                let warning=if stateful {
                    "Deleting this StatefulSet deletes its Pods. The retention policy may also delete their persistent volume claims."
                }else{
                    "Deleting this deployment also deletes its managed ReplicaSets and Pods."
                };
                panel.child(div().text_color(rgb(ACCENT)).child(warning))
                    .child(format!("Type {} to confirm deletion",self.session.name()))
                    .child(self.input.clone())
            }
            Scale=>self.scale_controls(panel,stateful,cx)
        }
    }

    fn scale_controls(&self, panel: Div, stateful: bool, cx: &mut Context<Explorer>) -> Div {
        let input = &self.input.read(cx).text;

        let current = self.session.current().unwrap();
        let count = replicas(input);
        let mut controls = line();
        for (label, symbol, increment) in [
            ("Decrease replicas", "−", -1),
            ("Increase replicas", "+", 1),
        ] {
            if increment > 0 {
                controls = controls.child(div().flex_1().child(self.input.clone()))
            }
            let next = count
                .and_then(|n| n.checked_add(increment))
                .filter(|n| *n >= 0);
            let field = self.input.clone();
            controls = controls.child(
                control(label, label)
                    .child(symbol)
                    .when(next.is_none(), inactive)
                    .when_some(next, |el, n| {
                        el.on_click(cx.listener(move |_, _, _, cx| {
                            field.update(cx, |f, cx| f.set(&n.to_string(), cx))
                        }))
                    }),
            )
        }
        panel.child(format!("Replicas (currently {current})")).child(controls)
                            .when(count.is_none(),|el|el.child("Enter a whole number from 0 to 2147483647."))
                            .when(count==Some(0),|el|el.child(div().text_color(rgb(ACCENT)).child("Scaling to zero will stop all replicas.")))
                            .when(stateful && count.is_some_and(|n|n<current),|el|el.child(div().text_color(rgb(ACCENT)).child("Scaling down may delete persistent volume claims under this StatefulSet’s retention policy.")))
    }
}

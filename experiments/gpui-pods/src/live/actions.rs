//! Deployment and StatefulSet operations use a fresh permission check for each dialog.
use super::*;
use gpui_pods::workload_actions::Action::{Delete, Restart, Scale};
use gpui_pods::workload_actions::{Access, Action, Session, Stage, replicas};

#[path = "row_actions.rs"]
mod row_actions;
use row_actions::RowMenu;

pub(crate) struct Dialog {
    row: Option<RowMenu>,
    token: Rc<()>,
    target: Inspection,
    cluster: String,
    session: Session,
    input: Entity<Field>,
    cancel: FocusHandle,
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
        self.start_actions(target, None, w, cx)
    }

    fn start_actions(
        &mut self,
        target: Inspection,
        row: Option<RowMenu>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = Session::new(
            self.inv.kind.as_ref().unwrap(),
            target.command(Read::Details)["object"].take(),
        ) else {
            return;
        };
        let input = cx.new(|cx| Field::form_input("Workload name", cx));
        cx.observe(&input, |_, _, cx| cx.notify()).detach();
        self.menu = None;
        self.drag = None;
        w.focus(row.as_ref().map_or(&self.focus, |r| &r.focus), cx);
        self.state.actions = Some(Box::new(Dialog {
            row,
            target,
            token: Rc::new(()),
            session,
            cluster: self.write_cluster(),
            input,
            cancel: cx.focus_handle().tab_index(0).tab_stop(true),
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
            && !self.action_is_current(d)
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
        let row = self
            .state
            .actions
            .as_deref()
            .filter(|d| d.row.is_some())
            .map(|d| self.action_is_current(d));
        self.drop_actions(cx);
        if let Some(current) = row {
            if current && let Some((_, trigger)) = &self.state.action_trigger {
                w.focus(trigger, cx);
            } else {
                w.focus(&self.focus, cx);
            }
        } else if let Some(panel) = &self.state.panel
            && self.actions_available()
        {
            w.focus(&panel.action_trigger, cx);
        } else {
            w.focus(&self.focus, cx);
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
            d.focus = d.session.stage == Stage::Confirm(Delete);
            if d.session.stage == Stage::Confirm(Restart) {
                w.focus(&d.cancel, cx);
            }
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
            let _ = weak.update_in(cx, |this, w, cx| {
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
                    RequestKind::Submit => match reply {
                        Ok(value) => d.session.finish(value),
                        Err(code) => d.session.failed(&code),
                    },
                }
                if let Some(notice) = d.session.notification() {
                    this.close_actions(w, cx);
                    this.state.action_notice = Some(notice);
                    if matches!(kind, RequestKind::Submit) {
                        this.refresh(cx);
                        if this.inv.selected().is_some() {
                            this.fetch(Read::Details, cx);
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
        let context = match s.stage {
            Stage::Confirm(action) => d.confirmation_label(action, cx),
            _ => format!(
                "{} {} in namespace {}, cluster {}",
                s.kind(),
                s.name(),
                s.namespace(),
                d.cluster
            ),
        };
        let mut buttons = line().justify_end();
        if !matches!(s.stage, Stage::Sending(_)) {
            let label = if matches!(s.stage, Stage::Menu | Stage::Reading | Stage::Confirm(_)) {
                "Cancel"
            } else {
                "Close"
            };
            buttons = buttons.child(
                control("cancel-action", format!("{label}. {context}"))
                    .track_focus(&d.cancel)
                    .child(label)
                    .on_click(cx.listener(|this, _, w, cx| this.close_actions(w, cx))),
            )
        }
        match s.stage {
            Stage::Menu => {
                for action in [Restart, Scale, Delete] {
                    panel = panel.child(d.menu_item(action, cx));
                }
            }
            Stage::Reading => panel = panel.child("Loading replicas…"),
            Stage::Stale => {
                panel = panel.child(
                    "The selected resource is no longer available. Refresh before trying again.",
                )
            }
            Stage::Sending(_) => panel = panel.child("Waiting for Kubernetes…"),
            Stage::Done(_)
            | Stage::ReadFailed
            | Stage::Denied
            | Stage::Rejected(_)
            | Stage::Unknown(_) => {
                // Completed requests are shown in the resource view.
                return div();
            }
            Stage::Confirm(action) => {
                let enabled = s.allowed(&d.input.read(cx).text);
                let submit = control("submit-action", context.clone())
                    .child(action.label())
                    .bg(rgb(TINT))
                    .text_color(rgb(ACCENT))
                    .when(!enabled, inactive)
                    .when(enabled, |el| {
                        el.on_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
                            if event.click_count() <= 1 {
                                this.submit_action(action, w, cx)
                            }
                        }))
                    });
                buttons = buttons.child(submit);
                panel = d.confirmation(panel, action, cx);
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
                    .role(accesskit::Role::Dialog)
                    .aria_label(context)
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

    const ZERO: &str = "Scaling to zero will stop all replicas.";
    const SCALE_DOWN: &str = "Scaling down may delete persistent volume claims under this StatefulSet’s retention policy.";

    fn warning(&self, action: Action) -> &'static str {
        match (action, self.session.kind()) {
            (Restart, "StatefulSet") => {
                "Restart updates the Pod template. OnDelete leaves existing Pods running. A rolling update partition can limit which Pods restart."
            }
            (Restart, _) => {
                "Kubernetes replaces Pods using the deployment’s rollout strategy. A paused deployment waits until resumed."
            }
            (Delete, "StatefulSet") => {
                "Deleting this StatefulSet deletes its Pods. The retention policy may also delete their persistent volume claims."
            }
            (Delete, _) => {
                "Deleting this deployment also deletes its managed ReplicaSets and Pods."
            }
            (Scale, _) => "",
        }
    }

    fn confirmation_label(&self, action: Action, cx: &App) -> String {
        let s = &self.session;
        let mut text = format!(
            "{} {} {} in namespace {}, cluster {}. {}",
            action.label(),
            s.kind(),
            s.name(),
            s.namespace(),
            self.cluster,
            self.warning(action)
        );
        if action == Scale
            && let (Some(from), Some(to)) = (s.current(), replicas(&self.input.read(cx).text))
        {
            text.push_str(&format!("From {from} to {to} replicas. "));
            if to == 0 {
                text.push_str(Self::ZERO);
            }
            if s.kind() == "StatefulSet" && to < from {
                text.push(' ');
                text.push_str(Self::SCALE_DOWN);
            }
        }
        text
    }

    fn confirmation(&self, panel: Div, action: Action, cx: &mut Context<Explorer>) -> Div {
        match action {
            Restart => panel.child(self.warning(action)),
            Delete => panel
                .child(div().text_color(rgb(ACCENT)).child(self.warning(action)))
                .child(format!("Type {} to confirm deletion", self.session.name()))
                .child(self.input.clone()),
            Scale => self.scale_controls(panel, self.session.kind() == "StatefulSet", cx),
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
        panel
            .child(format!("Replicas (currently {current})"))
            .child(controls)
            .when(count.is_none(), |el| {
                el.child("Enter a whole number from 0 to 2147483647.")
            })
            .when(count == Some(0), |el| {
                el.child(div().text_color(rgb(ACCENT)).child(Self::ZERO))
            })
            .when(stateful && count.is_some_and(|n| n < current), |el| {
                el.child(div().text_color(rgb(ACCENT)).child(Self::SCALE_DOWN))
            })
    }
}

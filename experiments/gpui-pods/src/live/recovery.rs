//! The local host owns browser launch and token storage. The view handles only
//! the displayed binding, attempt ID and progress of the selected context.
use super::*;
use profile::{primary, warning};

pub(super) struct Page {
    flow: Recovery,
    attempt: Option<String>,
    task: Option<Task<()>>,
    working: bool,
}

impl Page {
    pub(super) fn new(flow: Recovery) -> Self {
        Self {
            flow,
            attempt: None,
            task: None,
            working: false,
        }
    }
}

async fn cancel(host: &Host, attempt: &str) {
    let _ = host
        .call(json!({"type":"oidcCancel","attempt":attempt}))
        .await;
}

async fn poll(host: &Host, attempt: &str, cx: &mut AsyncApp) -> Result<(), String> {
    loop {
        let reply = host
            .operation(json!({"type":"oidcStatus","attempt":attempt}))
            .await?;
        if reply["type"] != "oidcProgress" {
            return Err(String::new());
        }
        match reply["complete"].as_bool() {
            Some(true) => return Ok(()),
            Some(false) => cx.background_executor().timer(Duration::from_secs(1)).await,
            None => return Err(String::new()),
        }
    }
}

impl Explorer {
    fn cancel_recovery(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.state.chooser.recovery.as_mut() else {
            return;
        };
        // Reconnecting already owns navigation. Only stop a pending grant or save.
        if self.state.busy && !page.working {
            return;
        }
        page.task = None;
        if let (Some(attempt), Some(host)) = (page.attempt.take(), self.state.host.clone()) {
            cx.spawn(async move |_, _| cancel(&host, &attempt).await)
                .detach();
        }
        self.state.busy = false;
        self.catalog(cx);
    }

    fn finish_recovery(&mut self, outcome: Result<(), String>, cx: &mut Context<Self>) {
        let Some(page) = self.state.chooser.recovery.as_mut() else {
            return;
        };
        self.state.busy = false;
        self.state.notice = "";
        page.attempt = None;
        page.working = false;
        match outcome {
            Ok(()) => {
                let choice = page.flow.choice.clone();
                page.task = None;
                self.choose(choice, cx);
            }
            Err(code) => {
                page.flow.failed(&code);
                page.task = None;
                cx.notify()
            }
        }
    }

    fn poll_login(&mut self, host: Host, attempt: String, cx: &mut Context<Self>) {
        let Some(page) = self.state.chooser.recovery.as_mut() else {
            return;
        };
        page.attempt = Some(attempt.clone());
        page.task = Some(cx.spawn(async move |weak, cx| {
            let outcome = poll(&host, &attempt, cx).await;
            if outcome.is_err() {
                cancel(&host, &attempt).await;
            }
            let _ = weak.update(cx, |this, cx| this.finish_recovery(outcome, cx));
        }));
    }

    fn start_recovery(&mut self, reload: bool, cx: &mut Context<Self>) {
        if self.state.busy || !self.state.chooser.is_local() || self.state.connection.is_some() {
            return;
        }
        let Some(host) = self.state.host.clone() else {
            return;
        };
        let Some(page) = self.state.chooser.recovery.as_mut() else {
            return;
        };
        if reload || page.flow.action() == Some(RecoveryAction::Retry) {
            let choice = page.flow.choice.clone();
            self.choose(choice, cx);
            return;
        }
        let Some(command) = page.flow.command() else {
            return;
        };
        page.flow.error = "";
        page.working = true;
        self.state.busy = true;
        if page.flow.action() == Some(RecoveryAction::Save) {
            self.state.notice = "Saving credentials…";
            page.task = Some(cx.spawn(async move |weak, cx| {
                let outcome = host.operation(command).await.and_then(|reply| {
                    (reply["type"] == "oidcDone")
                        .then_some(())
                        .ok_or_else(String::new)
                });
                let _ = weak.update(cx, |this, cx| this.finish_recovery(outcome, cx));
            }));
        } else {
            self.state.notice = "Waiting for browser sign-in…";
            let generation = self.state.generation;
            // Keep the begin request alive across Cancel so even a late attempt
            // can be cancelled by its exact ID. Never poll it for another page.
            cx.spawn(async move |weak, cx| {
                let result = host.operation(command).await.and_then(|reply| {
                    if reply["type"] != "oidcStarted" {
                        return Err(String::new());
                    }
                    reply["attempt"]
                        .as_str()
                        .filter(|id| !id.is_empty())
                        .map(str::to_owned)
                        .ok_or_else(String::new)
                });
                let accepted = weak.update(cx, |this, cx| {
                    if this.state.generation != generation || this.state.chooser.recovery.is_none()
                    {
                        return false;
                    }
                    match &result {
                        Ok(id) => this.poll_login(host.clone(), id.clone(), cx),
                        Err(code) => this.finish_recovery(Err(code.clone()), cx),
                    }
                    true
                });
                if !matches!(accepted, Ok(true))
                    && let Ok(id) = result
                {
                    cancel(&host, &id).await;
                }
            })
            .detach();
        }
        cx.notify();
    }

    pub(super) fn recovery_panel(&self, mut body: Div, page: &Page, cx: &mut Context<Self>) -> Div {
        let flow = &page.flow;
        let action = flow.action();
        body = body
            .gap_3()
            .child(
                heading(div())
                    .text_size(px(21.))
                    .line_height(px(29.))
                    .child(flow.heading()),
            )
            .when_some(flow.issuer.as_ref(), |el, issuer| {
                el.child(
                    div()
                        .text_color(rgb(MUTED))
                        .child(format!("Issuer · {issuer}")),
                )
            });
        if action == Some(RecoveryAction::Save) {
            let message = "New credentials are only in memory. If you quit before saving, you may need to sign in again. Check secure storage and file access, then retry the save.";
            body = body.child(warning(message));
        } else {
            body = body.child(
                div()
                    .text_color(rgb(MUTED))
                    .child("You can also renew credentials with your usual tool, then reload."),
            );
        }
        if !flow.error.is_empty() {
            body = body.child(warning(flow.error));
        }
        let mut buttons = line().flex_wrap();
        if let Some(action) = action {
            let label = match action {
                RecoveryAction::SignIn => "Sign in with browser",
                RecoveryAction::Retry => "Retry",
                RecoveryAction::Save => "Retry save",
            };
            let button = primary("oidc-action", label);
            buttons = buttons.child(if self.state.busy {
                inactive(button)
            } else {
                button.on_click(cx.listener(|this, _, _, cx| this.start_recovery(false, cx)))
            });
        }
        let reload = control("oidc-reload", "Reload kubeconfig").child("Reload kubeconfig");
        buttons = buttons.child(if self.state.busy {
            inactive(reload)
        } else {
            reload.on_click(cx.listener(|this, _, _, cx| this.start_recovery(true, cx)))
        });
        let cancel = control("oidc-cancel", "Cancel").child("Cancel");
        body.child(buttons.child(if self.state.busy && !page.working {
            inactive(cancel)
        } else {
            cancel.on_click(cx.listener(|this, _, _, cx| this.cancel_recovery(cx)))
        }))
    }
}

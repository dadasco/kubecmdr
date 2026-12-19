//! Profile operations use a task separate from the active cluster watch.
//! A new directory snapshot replaces the old one after each operation.
use super::*;
#[cfg(not(target_family = "wasm"))]
use crate::adapter::ProfileFile;
use gpui_pods::live_protocol::connections::Sharing;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Setup {
    pub(super) advanced: bool,
    pub(super) attempt: Option<String>,
    pub(super) scan: Option<Task<()>>,
    pub(super) sharing: HashMap<String, Result<Option<Sharing>, ()>>,
}

enum Action {
    Login,
    Cancel(String),
    Activate(Value),
    Forget(Value),
    SetStorage(Value),
    #[cfg(not(target_family = "wasm"))]
    Import(ProfileFile),
    #[cfg(not(target_family = "wasm"))]
    Reset,
}

impl Action {
    fn notice(&self) -> &'static str {
        match self {
            Self::Login => "Waiting for Google…",
            Self::Cancel(_) => "Cancelling sign-in…",
            Self::Activate(_) => "Checking credentials…",
            Self::Forget(_) => "Removing account…",
            Self::SetStorage(_) => "Saving OIDC storage preference…",
            #[cfg(not(target_family = "wasm"))]
            Self::Import(_) => "Reading file…",
            #[cfg(not(target_family = "wasm"))]
            Self::Reset => "Switching client…",
        }
    }

    async fn run(
        self,
        host: &Host,
        weak: &WeakEntity<Explorer>,
        cx: &mut AsyncApp,
    ) -> Result<Option<String>, &'static str> {
        let (command, expected, message) = match self {
            Self::Login => return login(host, weak, cx).await,
            Self::Cancel(attempt) => (
                json!({"type":"signInCancel","attempt":attempt}),
                "signInCancelled",
                "Could not confirm cancellation. Check the account list before signing in again.",
            ),
            Self::Activate(command) => {
                let message = "Could not verify Application Default Credentials. Check the authorized_user file and try again.";
                let reply = host.call(command).await.map_err(|_| message)?;
                if reply["type"] != "adcActivated" {
                    return Err(message);
                }
                return reply["account"]["id"]
                    .as_str()
                    .map(|id| Some(id.to_owned()))
                    .ok_or(message);
            }
            Self::Forget(command) => (
                command,
                "forgotten",
                "Could not confirm account removal. Check the refreshed accounts before trying again.",
            ),
            Self::SetStorage(command) => (
                command,
                "oidcDone",
                "Could not confirm the storage change. Check the current setting before trying again.",
            ),
            #[cfg(not(target_family = "wasm"))]
            Self::Import(file) => return import_file(host, file, cx).await,
            #[cfg(not(target_family = "wasm"))]
            Self::Reset => {
                return host
                    .reset_oauth()
                    .await
                    .map(|_| None)
                    .map_err(|_| "Could not switch to the built-in client.");
            }
        };
        let reply = host.call(command).await.map_err(|_| message)?;
        (reply["type"] == expected).then_some(None).ok_or(message)
    }
}

async fn login(
    host: &Host,
    weak: &WeakEntity<Explorer>,
    cx: &mut AsyncApp,
) -> Result<Option<String>, &'static str> {
    let failed =
        "Could not start Google Sign-In. Check the OAuth client and allow the sign-in window.";
    // A disconnect can drop the chooser task while the host is issuing an
    // attempt. Finish that request and cancel any orphan before polling.
    let (tx, rx) = async_channel::bounded(1);
    let owner = weak.clone();
    let starter = host.clone();
    cx.spawn(async move |cx| {
        let result = starter.start_login(cx, || !tx.is_closed()).await;
        if let Ok(id) = &result {
            if tx.is_closed()
                || owner
                    .update(cx, |this, cx| {
                        this.state.chooser.setup.attempt = Some(id.clone());
                        cx.notify();
                    })
                    .is_err()
            {
                let _ = starter
                    .call(json!({"type":"signInCancel","attempt":id}))
                    .await;
                return;
            }
        }
        let _ = tx.try_send(result);
    })
    .detach();
    let attempt = rx.recv().await.map_err(|_| failed)?.map_err(|_| failed)?;
    for _ in 0..300 {
        let reply = host
            .call(json!({"type":"signInStatus","attempt":attempt}))
            .await;
        let Ok(reply) = reply else { break };
        if reply["type"] != "signInStatus" {
            break;
        }
        if let Some(id) = reply["account"]["id"].as_str() {
            return Ok(Some(id.into()));
        }
        if !reply["account"].is_null() {
            break;
        }
        cx.background_executor().timer(Duration::from_secs(1)).await;
    }
    let _ = host
        .call(json!({"type":"signInCancel","attempt":attempt}))
        .await;
    Err("Google Sign-In did not complete. Try again.")
}

#[cfg(not(target_family = "wasm"))]
async fn import_file(
    host: &Host,
    file: ProfileFile,
    cx: &mut AsyncApp,
) -> Result<Option<String>, &'static str> {
    let picks = cx
        .update(|app| {
            app.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: Some(file_label(file).into()),
            })
        })
        .await
        .ok()
        .and_then(Result::ok)
        .ok_or("Could not open the file picker.")?;
    if let Some(paths) = picks {
        let [path] = paths.as_slice() else {
            return Err("Select one trusted file.");
        };
        host.import_file(file, path.clone())
            .await
            .map_err(|_| "Could not use that file. Check its format and permissions.")?;
    }
    Ok(None)
}

#[cfg(not(target_family = "wasm"))]
fn file_label(kind: ProfileFile) -> &'static str {
    match kind {
        ProfileFile::OAuth => "Import client",
        ProfileFile::Adc => "Choose ADC file",
        ProfileFile::Kubeconfig => "Choose kubeconfig",
    }
}

impl Explorer {
    fn profile_action(&mut self, action: Action, cx: &mut Context<Self>) {
        if self.state.busy
            || (self.state.connection.is_some()
                && !self.cluster_profile_allowed(matches!(action, Action::SetStorage(_))))
            || !matches!(self.state.chooser.mode, Mode::Desktop | Mode::LocalWeb)
        {
            return;
        }
        let Some(host) = self.state.host.clone() else {
            return;
        };
        self.state.busy = true;
        self.state.notice = action.notice();
        let page = &mut self.state.chooser;
        page.directory.cancel_forget();
        page.setup.scan = None;
        let open = page.open;
        let advanced = page.setup.advanced;
        let cancelling = matches!(action, Action::Cancel(_));
        self.state.chooser.task = Some(cx.spawn(async move |weak, cx| {
            let outcome = action.run(&host, &weak, cx).await;
            if weak
                .update(cx, |this, cx| {
                    this.state.chooser.setup.attempt = None;
                    this.state.notice = "Loading connections…";
                    cx.notify()
                })
                .is_err()
            {
                return;
            }
            // Never replay a mutation on an ambiguous response. In particular
            // oidcSet requires a fresh revision even when the reply was lost.
            let page = match host.call(json!({"type":"sources"})).await {
                Ok(data) if data["type"] == "sources" => Chooser::load(host, data).await,
                _ => Err(()),
            };
            let _ = weak.update(cx, |this, cx| {
                this.state.busy = false;
                this.state.notice = "";
                match page {
                    Err(()) => {
                        if this.state.connection.is_none() { this.state.chooser = Chooser::default(); }
                        this.state.notice =
                            "Could not reload connections. Check the profile before trying again.";
                    }
                    Ok(mut page) => {
                        page.open = open;
                        page.setup.advanced = advanced;
                        this.state.chooser = page;
                        this.refresh_cluster_label();
                        this.scan_storage(cx);
                        this.check_edit_storage(cx);
                        match outcome {
                            Ok(Some(id)) => {
                                if let Some(account) = this.state.chooser.directory.account(&id) {
                                    this.choose(account.choice.clone(), cx);
                                } else {
                                    this.state.notice =
                                        "The selected account is no longer available.";
                                }
                            }
                            Ok(None) if cancelling => {
                                this.state.notice =
                                    "Sign-in cancelled. Close the Google sign-in tab if it is still open.";
                            }
                            Err(message) => this.state.notice = message,
                            _ => {}
                        }
                    }
                }
                cx.notify()
            });
        }));
        cx.notify();
    }

    pub(super) fn cancel_login(&mut self, cx: &mut Context<Self>) {
        if let Some(attempt) = self.state.chooser.setup.attempt.take() {
            // Drop the poller before sending cancellation. A late reply must
            // never select an account after the user has cancelled.
            self.state.chooser.task = None;
            self.state.busy = false;
            self.profile_action(Action::Cancel(attempt), cx);
        }
    }

    pub(in crate::workspace::connected) fn scan_storage(&mut self, cx: &mut Context<Self>) {
        let Some(host) = self.state.host.clone() else {
            return;
        };
        let page = &mut self.state.chooser;
        page.setup.scan = None;
        page.setup.sharing.clear();
        if page.open != Some(Provider::Kubeconfig) || page.mode == Mode::Hosted {
            return;
        }
        let files = page
            .directory
            .sources
            .iter()
            .map(|s| {
                (
                    s.id.clone(),
                    s.contexts
                        .iter()
                        .map(|c| c.title.clone())
                        .collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>();
        page.setup.scan = Some(cx.spawn(async move |weak, cx| {
            for (source, contexts) in files {
                let mut status = Ok(None);
                for context in contexts {
                    let command = json!({"type":"oidcInfo","source":source,"context":context});
                    match host.operation(command).await {
                        Ok(info) if info["type"] == "oidcInfo" && info["state"] == "none" => {}
                        Ok(info) => {
                            if let Some(sharing) = Sharing::parse(&info) {
                                status = Ok(Some(sharing));
                                break;
                            }
                            status = Err(());
                        }
                        Err(code) if code == "unsupported_auth" => {}
                        Err(_) => status = Err(()),
                    }
                }
                if weak
                    .update(cx, |this, cx| {
                        this.state.chooser.setup.sharing.insert(source, status);
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
        }));
    }
}

pub(super) fn primary(id: &'static str, label: &'static str) -> Stateful<Div> {
    control(id, label)
        .text_size(px(13.))
        .bg(rgb(ACCENT))
        .border_color(rgb(ACCENT))
        .text_color(rgb(WHITE))
        .hover(|e| e.bg(rgb(0x883109)))
        .child(label)
}
pub(super) fn warning(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(13.))
        .line_height(px(19.))
        .px(px(10.))
        .py(px(6.))
        .rounded(px(8.))
        .border_1()
        .border_color(rgb(0xecd7ba))
        .bg(rgb(0xfff8ed))
        .text_color(rgb(0x794610))
        .child(text.into())
}

impl Explorer {
    pub(super) fn account_row(
        &self,
        index: usize,
        entry: &Entry,
        button: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Div {
        let button = button.flex_1().flex_shrink(1.).min_w_0();
        let mut row = line().child(button);
        if self.state.chooser.mode != Mode::Hosted && !self.adding_cluster() {
            let id = entry.choice.command["account"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            let label = format!("Forget {} ({})", entry.title, entry.detail);
            row = row.pr(px(6.)).child(
                control(("forget", index), label.clone())
                    .border_0()
                    .child(icon("Trash2").text_color(rgb(INK)))
                    .tooltip(move |_, cx| cx.new(|_| Tip(label.clone())).into())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.state.busy {
                            return;
                        }
                        this.state.chooser.directory.request_forget(&id);
                        this.state.notice = "";
                        cx.notify()
                    })),
            );
        }
        row
    }
    pub(super) fn account_confirmation(&self, group: Div, cx: &mut Context<Self>) -> Div {
        let data = &self.state.chooser.directory;
        let Some(id) = data.forgetting() else {
            return group;
        };
        let Some(entry) = data.account(id) else {
            return group;
        };
        let id = id.to_owned();
        let message = format!(
            "Forget {} ({})? This removes its saved connections and disconnects sessions using this account in this app. External files are unchanged.",
            entry.title, entry.detail,
        );
        let cancel = control("cancel-forget", "Cancel")
            .child("Cancel")
            .on_click(cx.listener(|this, _, _, cx| {
                this.state.chooser.directory.cancel_forget();
                cx.notify()
            }));
        let confirm = control("confirm-forget", "Forget account")
            .text_color(rgb(0xa72935))
            .child("Forget account")
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(command) = this.state.chooser.directory.confirm_forget(&id) {
                    this.profile_action(Action::Forget(command), cx)
                }
            }));
        group.child(
            column()
                .flex_shrink_0()
                .p(px(12.))
                .gap_2()
                .bg(rgb(0xfff6ef))
                .border_t_1()
                .border_color(rgb(LINE))
                .child(
                    div()
                        .text_size(px(13.))
                        .line_height(px(19.))
                        .text_color(rgb(MUTED))
                        .child(message),
                )
                .child(line().flex_wrap().child(cancel).child(confirm)),
        )
    }

    pub(super) fn storage(
        &self,
        file: Div,
        source: &str,
        index: usize,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(result) = self.state.chooser.setup.sharing.get(source) else {
            return file;
        };
        let info = match result {
            Ok(Some(info)) => info,
            Ok(None) => return file,
            Err(()) => {
                let message = "Could not check OIDC token sharing. Check secure storage and file access, then reopen this panel.";
                return file.child(warning(message));
            }
        };
        let mut box_ = column()
            .flex_shrink_0()
            .py_1()
            .text_size(px(12.))
            .line_height(px(17.))
            .text_color(rgb(MUTED));
        if let Some(command) = info.toggle(source) {
            let label = "Save refreshed OIDC tokens to kubeconfig";
            box_ = box_.child(
                line()
                    .id(("share-oidc", index))
                    .focusable()
                    .tab_index(0)
                    .cursor_pointer()
                    .role(accesskit::Role::CheckBox)
                    .aria_label(label)
                    .focus_visible(|e| e.bg(rgb(TINT)))
                    .child(
                        line()
                            .size(px(15.))
                            .rounded(px(3.))
                            .border_1()
                            .border_color(rgb(BORDER))
                            .bg(rgb(WHITE))
                            .when(info.shared, |el| {
                                el.bg(rgb(ACCENT))
                                    .child(icon("Check").size(px(13.)).text_color(rgb(WHITE)))
                            }),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .text_size(px(13.))
                            .text_color(rgb(INK))
                            .child(label),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.profile_action(Action::SetStorage(command.clone()), cx)
                    })),
            );
            if !info.eligible {
                box_ = box_.child(format!(
                    "Sharing is unavailable. {} Uncheck to use private storage.",
                    info.reason
                ));
            }
            box_ = box_
                .child("Applies to all OIDC users in this file. Other tools can reuse the tokens.")
                .child("When off, new tokens stay private. Rotation may require kubectl sign-in.");
        } else {
            box_ = box_
                .child(heading(div()).child("OIDC storage · Private"))
                .child(info.reason.clone());
        }
        file.child(box_)
    }

    #[cfg(not(target_family = "wasm"))]
    pub(super) fn file_picker(&self, kind: ProfileFile, cx: &mut Context<Self>) -> Stateful<Div> {
        let label = file_label(kind);
        control(label, label)
            .text_size(px(13.))
            .child(icon("FolderOpen"))
            .child(label)
            .on_click(
                cx.listener(move |this, _, _, cx| this.profile_action(Action::Import(kind), cx)),
            )
    }

    pub(super) fn adc_panel(&self, mut panel: Div, cx: &mut Context<Self>) -> Div {
        let adc = self.state.chooser.directory.adc.as_ref();
        panel = panel.child(div().text_color(rgb(MUTED)).child(
            "Use an authorized_user JSON file. For other credential types, use Google Sign-In.",
        ));
        let mut button = primary("activate-adc", "Use ADC");
        if let Some(adc) = adc {
            panel = panel.child(
                div()
                    .rounded(px(6.))
                    .bg(rgb(0xf3efed))
                    .px(px(8.))
                    .py(px(6.))
                    .text_color(rgb(MUTED))
                    .text_size(px(12.))
                    .child(adc.label.clone()),
            );
            let command = adc.command.clone();
            button = button.on_click(cx.listener(move |this, _, _, cx| {
                this.profile_action(Action::Activate(command.clone()), cx)
            }));
        } else {
            panel = panel.child(warning(
                "The ADC source is unavailable. Reload connections to try again.",
            ));
            button = inactive(button);
        }
        let actions = line().flex_wrap().child(button);
        #[cfg(not(target_family = "wasm"))]
        let actions = actions.child(self.file_picker(ProfileFile::Adc, cx));
        panel.child(actions)
    }

    #[cfg(target_family = "wasm")]
    fn hosted_login(&mut self, cx: &mut Context<Self>) {
        if !self.state.chooser.signed_out || self.state.busy {
            return;
        }
        let Some(host) = self.state.host.clone() else {
            return;
        };
        self.state.busy = true;
        self.state.notice = "Waiting for Google…";
        // Full-page redirect. Only the local browser flow polls an attempt ID.
        self.state.chooser.task = Some(cx.spawn(async move |weak, cx| {
            if host.start_login(cx, || true).await.is_err() {
                let _ = weak.update(cx, |this, cx| {
                    this.state.busy = false;
                    this.state.notice = "Could not start Google Sign-In. Try again.";
                    cx.notify();
                });
            }
        }));
        cx.notify();
    }

    pub(super) fn google_panel(&self, mut panel: Div, cx: &mut Context<Self>) -> Div {
        let page = &self.state.chooser;
        if page.mode == Mode::LocalWeb {
            let help = "Start the server with --oauth-client FILE. Google Sign-In opens in a separate tab.";
            panel = panel.child(div().text_color(rgb(MUTED)).child(help));
        }
        let valid = page.oauth.is_none_or(|(_, valid, _)| valid);
        let mut sign_in = primary("google-start", "Sign in with Google")
            .child(icon("ArrowRight").text_color(rgb(WHITE)));
        #[cfg(target_family = "wasm")]
        if page.signed_out {
            let button = if self.state.busy {
                inactive(sign_in)
            } else {
                sign_in.on_click(cx.listener(|this, _, _, cx| this.hosted_login(cx)))
            };
            return panel.child(line().child(button));
        }
        if valid {
            sign_in = sign_in
                .on_click(cx.listener(|this, _, _, cx| this.profile_action(Action::Login, cx)));
        } else {
            sign_in = inactive(sign_in);
            let text = match page.oauth {
                Some((true, _, true)) => {
                    "Custom client unavailable. Switch to the built-in client or import a replacement under Advanced."
                }
                Some((true, _, false)) => {
                    "Custom client unavailable. Import a Google Desktop OAuth client JSON under Advanced."
                }
                _ => {
                    "No built-in client in this build. Import a Google Desktop OAuth client JSON under Advanced."
                }
            };
            panel = panel.child(warning(text));
        }
        panel = panel.child(line().child(sign_in));
        #[cfg(not(target_family = "wasm"))]
        if let Some((custom, valid, bundled)) = page.oauth {
            let advanced = page.setup.advanced;
            panel = panel.child(
                line()
                    .id("advanced-oauth")
                    .focusable()
                    .tab_index(0)
                    .cursor_pointer()
                    .role(accesskit::Role::Button)
                    .aria_label("Advanced")
                    .focus_visible(|el| el.bg(rgb(TINT)))
                    .child(if advanced { "▼" } else { "▶" })
                    .child("Advanced")
                    .on_click(cx.listener(|this, _, _, cx| {
                        if !this.state.busy {
                            let setup = &mut this.state.chooser.setup;
                            setup.advanced = !setup.advanced;
                            cx.notify()
                        }
                    })),
            );
            if advanced {
                if valid {
                    panel = panel.child(div().text_color(rgb(MUTED)).child(if custom {
                        "Using a custom client."
                    } else {
                        "Using the built-in client."
                    }));
                }
                panel = panel.child(
                    line()
                        .flex_wrap()
                        .child(self.file_picker(ProfileFile::OAuth, cx))
                        .when(custom && bundled, |el| {
                            el.child(
                                control("reset-client", "Use built-in client")
                                    .child("Use built-in client")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.profile_action(Action::Reset, cx)
                                    })),
                            )
                        }),
                );
            }
        }
        panel
    }

    pub(super) fn sign_out(&mut self, cx: &mut Context<Self>) {
        if self.state.busy || self.state.chooser.mode != Mode::Hosted {
            return;
        }
        let Some(host) = self.state.host.clone() else {
            return;
        };
        self.state.busy = true;
        self.state.notice = "Closing session…";
        // The browser host tears down the authenticated document on success.
        self.state.chooser.task = Some(cx.spawn(async move |weak, cx| {
            if host.call(json!({"type":"logout"})).await.is_err() {
                let _ = weak.update(cx, |this, cx| {
                    this.state.busy = false;
                    this.state.notice =
                        "Could not confirm sign-out. Reopen kubecmdr to check the session.";
                    cx.notify()
                });
            }
        }));
        cx.notify();
    }
}

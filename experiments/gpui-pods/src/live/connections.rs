//! The initial chooser shares the React Connections hierarchy and host selection commands.
use super::*;
use gpui_pods::live_protocol::connections::{Connections, Entry, Provider};

#[path = "clusters.rs"]
pub(super) mod clusters;
#[path = "profile.rs"]
mod profile;
#[path = "recovery.rs"]
mod recovery;

#[derive(Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Unknown,
    Desktop,
    LocalWeb,
    Hosted,
}

#[derive(Default)]
pub(super) struct Chooser {
    pub(super) directory: Connections,
    setup: profile::Setup,
    task: Option<Task<()>>,
    recovery: Option<recovery::Page>,
    oauth: Option<(bool, bool, bool)>,
    mode: Mode,
    signed_out: bool,
    yaml: bool,
    open: Option<Provider>,
    pub(super) license: bool,
    pub(super) cloud: Option<Vec<Choice>>,
}

impl Chooser {
    pub(super) fn recovering(&self) -> bool {
        self.recovery.is_some()
    }
    pub(super) fn is_local(&self) -> bool {
        matches!(self.mode, Mode::Desktop | Mode::LocalWeb)
    }
    pub(super) fn take_tab_saved(&mut self) -> Vec<Entry> {
        if matches!(self.mode, Mode::Hosted | Mode::Unknown) {
            std::mem::take(&mut self.directory.saved)
        } else {
            Vec::new()
        }
    }
    pub(super) fn restore_tab_saved(&mut self, saved: Vec<Entry>) {
        if self.mode == Mode::Hosted {
            self.directory.saved = saved;
        }
    }
    pub(super) fn take_login(&mut self) -> Option<String> {
        self.setup.attempt.take()
    }
    pub(super) fn stop_setup(&mut self) {
        self.task = None;
        self.directory.cancel_forget();
    }
    pub(super) fn reset_panels(&mut self) {
        self.stop_setup();
        self.open = None;
        self.cloud = None;
        self.recovery = None;
        self.license = false;
        self.setup = profile::Setup::default();
    }
    pub(super) fn recover(&mut self, flow: Recovery) {
        self.reset_panels();
        self.recovery = Some(recovery::Page::new(flow));
    }

    pub(super) async fn load(host: Host, sources: Value) -> Result<Self, ()> {
        let caps = host.call(json!({"type":"capabilities"})).await?;
        if caps["type"] != "capabilities" {
            return Err(());
        }
        let mode = match caps["mode"].as_str() {
            Some("desktop") => Mode::Desktop,
            Some("localWeb") => Mode::LocalWeb,
            Some("hosted") => Mode::Hosted,
            _ => return Err(()),
        };
        let local = if mode == Mode::Hosted {
            Value::Null
        } else {
            let choices = host.call(json!({"type":"localChoices"})).await?;
            if choices["type"] != "localChoices" || !choices["saved"].is_array() {
                return Err(());
            }
            choices
        };
        #[cfg(not(target_family = "wasm"))]
        let oauth = Some(host.oauth_status().await?);
        #[cfg(target_family = "wasm")]
        let oauth = None;
        let signed_out =
            cfg!(target_family = "wasm") && mode == Mode::Hosted && caps["signedOut"] == true;
        let mut directory = Connections::new(&caps, &sources, &local);
        if signed_out {
            directory.providers = vec![Provider::Google];
        }
        Ok(Self {
            mode,
            signed_out,
            open: signed_out.then_some(Provider::Google),
            oauth,
            yaml: cfg!(feature = "yaml-edits") && caps["yamlEdits"] == true,
            directory,
            ..Default::default()
        })
    }
}

// The browser's bundled Inter Regular has no synthetic bold. Limit the
// extra face to this screen, falling back to Inter for user-provided names.
fn heading(el: Div) -> Div {
    el.when(cfg!(target_family = "wasm"), |el| {
        let mut face = font("Connections Sans");
        face.fallbacks = Some(FontFallbacks::from_fonts(vec!["Inter".into()]));
        el.font(face)
    })
    .font_weight(FontWeight::SEMIBOLD)
}

fn section(label: &'static str) -> Div {
    heading(div())
        .mt(px(16.))
        .mb(px(6.))
        .text_size(px(11.))
        .line_height(px(16.))
        .text_color(rgb(MUTED))
        .child(label)
}
fn group() -> Div {
    column()
        .flex_shrink_0()
        .bg(rgb(WHITE))
        .border_1()
        .border_color(rgb(LINE))
        .rounded(px(10.))
        .overflow_hidden()
        .shadow_sm()
}
fn row(
    id: impl Into<ElementId>,
    title: &str,
    detail: &str,
    symbol: Option<&'static str>,
    expanded: Option<bool>,
) -> Stateful<Div> {
    let tint = 0xfff6ef;
    let arrow = match expanded {
        None => "ArrowRight",
        Some(true) => "ChevronUp",
        Some(false) => "ChevronDown",
    };
    line()
        .id(id)
        .role(accesskit::Role::Button)
        .aria_label(if detail.is_empty() {
            title.to_owned()
        } else {
            format!("{title}, {detail}")
        })
        .focusable()
        .tab_index(0)
        .cursor_pointer()
        .w_full()
        .gap(px(10.))
        .bg(rgb(if expanded == Some(true) { tint } else { WHITE }))
        .hover(|el| el.bg(rgb(tint)))
        .focus_visible(|el| el.bg(rgb(TINT)))
        .when(symbol.is_none(), |e| {
            e.px(px(8.)).py(px(5.)).rounded(px(7.)).mt(px(4.))
        })
        .when_some(symbol, |el, name| {
            el.px(px(12.)).py(px(9.)).child(
                line()
                    .size(px(30.))
                    .rounded(px(8.))
                    .bg(rgb(TINT))
                    .justify_center()
                    .child(icon(name).size(px(18.)).text_color(rgb(ACCENT))),
            )
        })
        .child(
            column()
                .flex_1()
                .child(
                    div()
                        .text_size(px(14.))
                        .line_height(px(18.))
                        .font_weight(FontWeight::MEDIUM)
                        .when(symbol.is_some() && symbol != Some("UserRound"), heading)
                        .child(title.to_owned()),
                )
                .when(!detail.is_empty(), |el| {
                    el.child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(rgb(MUTED))
                            .child(detail.to_owned()),
                    )
                }),
        )
        .child(icon(arrow).size(px(17.)).text_color(rgb(0x806e69)))
}
fn divider(el: Div, index: usize) -> Div {
    el.when(index > 0, |el| el.border_t_1().border_color(rgb(LINE)))
}

impl Explorer {
    pub(in crate::workspace) fn show_connections(&self) -> bool {
        self.state.connection.is_none()
    }
    fn connection_header(&self, header: crate::WindowHeader, cx: &mut Context<Self>) -> Div {
        let page = &self.state.chooser;
        let mode = match page.mode {
            Mode::Hosted => Some("Hosted"),
            Mode::LocalWeb => Some("Local web"),
            _ => None,
        };
        let compact = self.width <= 540.;
        let web = cfg!(target_family = "wasm");
        line()
            .h(px(crate::HEADER_HEIGHT))
            .pl(px(header.inset()))
            .pr(px(12.))
            .bg(rgb(CHROME))
            .border_b_1()
            .border_color(rgb(0x514853))
            .text_color(rgb(0xcebfb8))
            .text_size(px(12.))
            .child(
                self.about_button(
                    line()
                        .when(compact && web, |el| {
                            el.flex_col()
                                .gap_0()
                                .line_height(px(13.))
                                .text_size(px(11.))
                        })
                        .child(img(self.logo.clone()).w(px(23.)).h(px(25.)))
                        .when(!web || !compact, |el| {
                            el.child(
                                heading(div())
                                    .text_color(rgb(LIGHT))
                                    .text_size(px(if web { 16. } else { 15. }))
                                    .child("kubecmdr"),
                            )
                        })
                        .when_some(mode, |el, name| el.child(name)),
                    cx,
                ),
            )
            .child(header.titlebar_space())
            .when(page.mode != Mode::Unknown, |el| {
                el.child(icon("ShieldCheck").text_color(rgb(0xcebfb8)))
            })
            .when(self.width > 380. && page.mode != Mode::Unknown, |el| {
                el.child(if page.yaml {
                    "YAML editing available"
                } else {
                    "YAML editing disabled"
                })
            })
            .children(self.sign_out_button(cx))
            .children(header.exit_button())
    }

    pub(in crate::workspace) fn sign_out_button(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let page = &self.state.chooser;
        if page.mode != Mode::Hosted || page.signed_out {
            return None;
        }
        let button = control("sign-out", "Sign out")
            .bg(rgb(RAISED))
            .text_color(rgb(LIGHT))
            .border_color(rgb(0x514853))
            .hover(|el| el.bg(rgb(0x514853)))
            .child(icon("LogOut").text_color(rgb(LIGHT)))
            .when(self.width > 680., |el| el.child("Sign out"))
            .tooltip(|_, cx| cx.new(|_| Tip("Sign out".into())).into());
        if self.state.busy || self.state.editor.is_some() || self.state.actions.is_some() {
            return Some(inactive(button));
        }
        Some(button.on_click(cx.listener(|this, _, _, cx| {
            if this.state.chooser.mode == Mode::Hosted
                && !this.state.chooser.signed_out
                && this.state.editor.is_none()
                && this.state.actions.is_none()
            {
                this.navigate(
                    Choice {
                        label: "Sign out".into(),
                        command: json!({"type":"logout"}),
                    },
                    None,
                    cx,
                );
            }
        })))
    }
    fn select_entry(
        &self,
        button: Stateful<Div>,
        choice: &Choice,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let choice = choice.clone();
        button.on_click(cx.listener(move |this, _, _, cx| this.choose(choice.clone(), cx)))
    }
    fn entries(
        &self,
        entries: &[Entry],
        symbol: &'static str,
        q: &str,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut list = group();
        let mut shown = 0;
        for (i, e) in entries.iter().enumerate() {
            if !e.matches(q) {
                continue;
            }
            let button = row((symbol, i), &e.title, &e.detail, Some(symbol), None);
            let button = self.select_entry(button, &e.choice, cx);
            let item = if symbol == "UserRound" {
                self.account_row(i, e, button, cx)
            } else {
                div().child(button)
            };
            list = list.child(divider(item, shown));
            shown += 1;
        }
        if symbol == "UserRound" {
            list = self.account_confirmation(list, cx);
        }
        list.when(shown == 0, |el| {
            el.child(div().p_2().text_color(rgb(MUTED)).child("No matches."))
        })
    }
    fn reload_sources(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        control("reload-connections", "Reload connections")
            .child(icon("RefreshCw"))
            .child("Reload connections")
            .on_click(cx.listener(|this, _, _, cx| this.reload_chooser(cx)))
    }
    fn source_panel(&self, provider: Provider, cx: &mut Context<Self>) -> Div {
        let page = &self.state.chooser;
        let directory = &page.directory;
        let mut panel = column()
            .flex_shrink_0()
            .pl(px(if self.width < 420. { 12. } else { 52. }))
            .pr(px(12.))
            .pb(px(10.))
            .gap(px(8.))
            .bg(rgb(0xfff6ef))
            .text_size(px(13.))
            .line_height(px(19.));
        if provider == Provider::Kubeconfig {
            let hint = if page.mode == Mode::LocalWeb {
                "Use ~/.kube/config or configure a file at server startup. For GKE contexts that require an executable, use Google Sign-In."
            } else {
                "Use ~/.kube/config or select a file. For GKE contexts that require an executable, use Google Sign-In."
            };
            panel = panel.child(div().text_color(rgb(MUTED)).child(hint));
            let mut first = 0;
            let search = directory
                .sources
                .iter()
                .map(|s| s.contexts.len())
                .sum::<usize>()
                > 6;
            if search {
                panel = panel.child(self.picker.clone());
            }
            let q = self.picker.read(cx).text.trim().to_lowercase();
            for (index, source) in directory.sources.iter().enumerate() {
                let mut file = column().flex_shrink_0().child(
                    div()
                        .rounded(px(6.))
                        .bg(rgb(0xf3efed))
                        .px(px(8.))
                        .py(px(6.))
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .text_color(rgb(MUTED))
                        .child(source.label.clone()),
                );
                file = self.storage(file, &source.id, index, cx);
                let mut shown = 0;
                for (i, entry) in source.contexts.iter().enumerate() {
                    if search
                        && !q.is_empty()
                        && !entry.choice.label.to_lowercase().contains(&q)
                        && !entry.detail.to_lowercase().contains(&q)
                    {
                        continue;
                    }
                    let button = row(
                        ("context", first + i),
                        &entry.title,
                        &entry.detail,
                        None,
                        None,
                    );
                    file = file.child(self.select_entry(button, &entry.choice, cx));
                    shown += 1;
                }
                first += source.contexts.len();
                if shown == 0 {
                    file = file.child(div().text_color(rgb(MUTED)).child(
                        if source.contexts.is_empty() {
                            "No readable contexts."
                        } else {
                            "No matches."
                        },
                    ));
                }
                panel = panel.child(file);
            }
            if directory.sources.is_empty() {
                panel = panel.child("No readable contexts.");
            }
            #[cfg(not(target_family = "wasm"))]
            {
                panel = panel.child(
                    line().child(self.file_picker(crate::adapter::ProfileFile::Kubeconfig, cx)),
                );
            }
        } else if provider == Provider::Adc {
            panel = self.adc_panel(panel, cx);
        } else {
            panel = self.google_panel(panel, cx);
        }
        panel.when(!page.signed_out, |el| {
            el.child(line().child(self.reload_sources(cx)))
        })
    }
    fn providers(&self, cx: &mut Context<Self>) -> Div {
        let page = &self.state.chooser;
        let mut list = group();
        for (i, &provider) in page.directory.providers.iter().enumerate() {
            let (symbol, title, detail) = match provider {
                Provider::Google => (
                    "Cloud",
                    "Google Sign-In",
                    "Browse GKE clusters with a Google account.",
                ),
                Provider::Adc => (
                    "KeyRound",
                    "Application Default Credentials (ADC)",
                    "Use existing Google credentials on this device.",
                ),
                Provider::Kubeconfig => (
                    "FileKey2",
                    "Kubeconfig",
                    "Choose a context from a trusted file.",
                ),
            };
            let open = page.open == Some(provider);
            let button = row(("provider", i), title, detail, Some(symbol), Some(open)).on_click(
                cx.listener(move |this, _, _, cx| {
                    if this.state.busy {
                        return;
                    }
                    this.state.chooser.open = (!open).then_some(provider);
                    this.state.chooser.directory.cancel_forget();
                    this.state.notice = "";
                    this.scan_storage(cx);
                    this.picker.update(cx, |field, cx| field.clear(cx));
                    cx.notify()
                }),
            );
            list = list.child(
                divider(column().flex_shrink_0(), i)
                    .child(button)
                    .when(open, |el| el.child(self.source_panel(provider, cx))),
            );
        }
        list
    }

    fn directory(&self, mut body: Div, cx: &mut Context<Self>) -> Div {
        let page = &self.state.chooser;
        let data = &page.directory;
        let adding = self.adding_cluster();
        let subtitle = if adding {
            "Choose a cluster to connect, then give it a display name."
        } else if page.mode == Mode::Hosted {
            "Choose your Google account to browse allowed GKE clusters."
        } else if data.saved.is_empty() {
            "Add a cluster to start exploring Kubernetes resources."
        } else {
            "Choose a saved cluster or add another connection."
        };
        body = body
            .when(!adding, |el| {
                el.child(
                    heading(div())
                        .text_size(px(21.))
                        .line_height(px(29.))
                        .child("Connections"),
                )
            })
            .child(div().mt(px(3.)).text_color(rgb(MUTED)).child(subtitle));
        let search = data.accounts.len() + if adding { 0 } else { data.saved.len() } > 6;
        let q = if search && page.open.is_none() {
            body = body.child(div().mt_2().child(self.picker.clone()));
            self.picker.read(cx).text.trim().to_lowercase()
        } else {
            String::new()
        };
        if !adding && !data.saved.is_empty() {
            body = body.child(section("SAVED CLUSTERS")).child(self.entries(
                &data.saved,
                "Bookmark",
                &q,
                cx,
            ));
        }
        if !data.accounts.is_empty() {
            body = body.child(section("ACCOUNTS")).child(self.entries(
                &data.accounts,
                "UserRound",
                &q,
                cx,
            ));
        }
        if page.mode == Mode::Hosted && !page.signed_out {
            body = body.child(
                div()
                    .mt_2()
                    .text_color(rgb(MUTED))
                    .child("Sign out to switch Google accounts."),
            );
        } else if !data.providers.is_empty() {
            body = body
                .child(section(if adding { "SOURCES" } else { "ADD CLUSTER" }))
                .child(self.providers(cx));
        }
        if !adding && page.mode == Mode::LocalWeb {
            body = body.child(
                div()
                    .my(px(10.))
                    .text_color(rgb(MUTED))
                    .text_size(px(13.))
                    .line_height(px(19.))
                    .child(
                        "Keep your launch link private. It grants access to this local profile.",
                    ),
            );
        }
        body
    }

    fn cloud_choices(&self, body: Div, choices: &[Choice], cx: &mut Context<Self>) -> Div {
        let mut body = body
            .child(
                line().child(
                    control("back-connections", "Back to connections")
                        .child(icon("ArrowLeft"))
                        .child("Connections")
                        .on_click(cx.listener(|this, _, _, cx| this.reload_chooser(cx))),
                ),
            )
            .child(section(
                if choices
                    .first()
                    .is_some_and(|c| c.command["type"] == "clusters")
                {
                    "PROJECTS"
                } else {
                    "CLUSTERS"
                },
            ))
            .child(self.picker.clone());
        let q = self.picker.read(cx).text.trim().to_lowercase();
        let mut list = group();
        let mut shown = 0;
        for (i, c) in choices.iter().enumerate() {
            if !q.is_empty() && !c.label.to_lowercase().contains(&q) {
                continue;
            }
            let button = row(("cloud", i), &c.label, "", Some("Cloud"), None);
            list = list.child(divider(div(), shown).child(self.select_entry(button, c, cx)));
            shown += 1;
        }
        if shown > 0 {
            body = body.child(div().mt_2().child(list));
        } else if !choices.is_empty() {
            body = body.child(div().mt_2().text_color(rgb(MUTED)).child("No matches."));
        }
        body
    }

    pub(in crate::workspace) fn connections(
        &self,
        header: crate::WindowHeader,
        cx: &mut Context<Self>,
    ) -> Div {
        let page = &self.state.chooser;
        let h = (self.height - crate::HEADER_HEIGHT).max(0.);
        let mut body = column()
            .flex_shrink_0()
            .w_full()
            .max_w(px(590.))
            .px(px(16.))
            .pb(px(16.))
            .pt(px((self.height * 0.04).clamp(20., 40.)))
            .min_h(px(h));
        body = if page.mode == Mode::Unknown {
            body
        } else if let Some(recovery) = &page.recovery {
            self.recovery_panel(body, recovery, cx)
        } else if let Some(cloud) = &page.cloud {
            self.cloud_choices(body, cloud, cx)
        } else {
            self.directory(body, cx)
        };
        if !self.state.notice.is_empty() {
            let busy = self.state.busy;
            body = body.child(
                div()
                    .my_2()
                    .py(px(6.))
                    .px(px(10.))
                    .rounded(px(8.))
                    .border_1()
                    .text_size(px(13.))
                    .bg(rgb(if busy { TINT } else { 0xfff8ed }))
                    .border_color(rgb(if busy { 0xe4a178 } else { 0xecd7ba }))
                    .text_color(rgb(if busy { ACCENT } else { 0x794610 }))
                    .child(
                        line()
                            .flex_wrap()
                            .justify_between()
                            .child(div().min_w_0().child(self.state.notice))
                            .when(page.setup.attempt.is_some(), |el| {
                                el.child(
                                    control("cancel-login", "Cancel sign-in")
                                        .child("Cancel sign-in")
                                        .on_click(
                                            cx.listener(|this, _, _, cx| this.cancel_login(cx)),
                                        ),
                                )
                            }),
                    ),
            );
            if !busy
                && !page.signed_out
                && page.recovery.is_none()
                && page.open.is_none()
                && page.cloud.is_none()
            {
                body = body.child(line().child(self.reload_sources(cx)));
            }
        }
        let label = "Business Source License 1.1 · © 2026 Dadasco sp. z o.o.";
        body = body
            .child(div().flex_1())
            .child(
                line()
                    .mt(px(20.))
                    .id("license")
                    .role(accesskit::Role::Button)
                    .aria_label(label)
                    .focusable()
                    .tab_index(0)
                    .cursor_pointer()
                    .justify_center()
                    .text_center()
                    .focus_visible(|el| el.text_color(rgb(ACCENT)))
                    .text_size(px(12.))
                    .line_height(px(17.))
                    .text_color(rgb(MUTED))
                    .child(if page.license { "▼" } else { "▶" })
                    .child(div().min_w_0().child(label))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.chooser.license = !this.state.chooser.license;
                        cx.notify()
                    })),
            )
            .when(page.license, |el| {
                el.child(
                    div()
                        .mt_2()
                        .text_size(px(12.))
                        .line_height(px(19.))
                        .child(include_str!("../../../../LICENSE")),
                )
            });
        let root = column()
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(INK))
            .text_size(px(14.))
            .line_height(px(20.))
            .when(cfg!(target_family = "wasm"), |el| el.font_family("Inter"))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::tab_focus))
            .child(self.connection_header(header, cx));
        #[cfg(feature = "volume-browser")]
        let root = root.children(self.volume_notices(cx));
        root.child(
            column()
                .flex_1()
                .items_center()
                .id(if page.recovery.is_some() {
                    "recovery-panel"
                } else if page.cloud.is_some() {
                    "cloud-list"
                } else {
                    "connections-list"
                })
                .overflow_y_scroll()
                .child(body),
        )
    }
}

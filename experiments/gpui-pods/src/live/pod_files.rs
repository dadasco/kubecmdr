//! Consent and Pod identity stay outside the shared file view. Each container
//! gets a separate entity so a late reply cannot populate its replacement.
use super::*;
use crate::file_browser::{FileEvent, Files, Pod, Source};
use std::rc::Rc;

#[derive(PartialEq)]
enum Access {
    Checking,
    Disabled,
    Consent,
    Enabled,
    Failed,
}

pub(super) struct Browser {
    host: Host,
    object: Value,
    names: Rc<[String]>,
    container: String,
    access: Access,
    pending: Option<Task<()>>,
    files: Option<Entity<Files>>,
}
#[cfg(target_family = "wasm")]
impl Browser {
    pub(super) fn selected_text(&self, w: &Window, cx: &App) -> Option<String> {
        self.files.as_ref()?.read(cx).selected_text(w)
    }
}
impl Panel {
    pub(super) fn suspend_files(&mut self, cx: &App) {
        if let Some(view) = self.files.take() {
            let browser = view.read(cx);
            self.file_container = Some(browser.container.clone());
        }
    }
}
impl Explorer {
    pub(in crate::workspace::connected) fn sync_files(&mut self, cx: &mut Context<Self>) {
        if matches!(
            self.state.watch.health,
            Health::Loaded | Health::Live | Health::Manual
        ) {
            self.open_files(cx)
        } else if let Some(panel) = self.state.panel.as_mut() {
            panel.suspend_files(cx)
        }
    }
    pub(in crate::workspace::connected) fn open_files(&mut self, cx: &mut Context<Self>) {
        if !self
            .state
            .panel
            .as_ref()
            .is_some_and(|p| p.tab == "Files" && self.current_target(&p.data))
        {
            return;
        }
        let (Some(p), Some(host)) = (self.state.panel.as_mut(), self.state.host.clone()) else {
            return;
        };
        if p.tab != "Files"
            || p.files.is_some()
            || p.data.details.failed
            || p.details.is_some()
            || p.data.details.value.is_none()
        {
            return;
        }
        let object = p.data.command(Read::Details)["object"].take();
        let names: Rc<[String]> = p.data.containers().map(str::to_owned).collect();
        let container = p
            .file_container
            .take()
            .or_else(|| names.first().cloned())
            .unwrap_or_default();
        p.files = Some(cx.new(|cx| {
            let mut b = Browser {
                host,
                object,
                names,
                container,
                access: Access::Checking,
                pending: None,
                files: None,
            };
            b.check(false, cx);
            b
        }));
    }
}
impl Browser {
    fn check(&mut self, enable: bool, cx: &mut Context<Self>) {
        if self.pending.is_some() || (enable && self.access != Access::Consent) {
            return;
        }
        self.access = Access::Checking;
        self.files = None;
        let host = self.host.clone();
        let command = json!({"type":"fileAccess","connection":self.object["view"]["connection"],"enable":enable});
        self.pending = Some(cx.spawn(async move |weak, cx| {
            let result = bounded(
                &host,
                command,
                cx.background_executor().timer(Duration::from_secs(15)),
            )
            .await;
            let _ = weak.update(cx, |this, cx| {
                this.pending = None;
                this.access = match result {
                    Ok(v) if v["type"] == "fileAccess" => {
                        match (v["allowed"].as_bool(), v["enabled"].as_bool()) {
                            (Some(false), _) => Access::Disabled,
                            (Some(true), Some(false)) => Access::Consent,
                            (Some(true), Some(true)) => Access::Enabled,
                            _ => Access::Failed,
                        }
                    }
                    _ => Access::Failed,
                };
                if this.access == Access::Enabled {
                    this.show_container(cx)
                }
                cx.notify()
            });
        }));
        cx.notify()
    }
    fn show_container(&mut self, cx: &mut Context<Self>) {
        if self.access != Access::Enabled || !self.names.contains(&self.container) {
            return;
        }
        let Some(generation) = self.object["view"]["generation"].as_u64() else {
            self.access = Access::Failed;
            return;
        };
        let source = Source::Pod(Rc::new(Pod {
            host: self.host.clone(),
            object: self.object.clone(),
            names: self.names.clone(),
            container: self.container.clone(),
        }));
        let files = cx.new(|cx| Files::new(source, generation, cx));
        cx.subscribe(&files, |this, source, event: &FileEvent, cx| {
            if this.files.as_ref() != Some(&source) {
                return;
            }
            match event {
                FileEvent::Disabled => {
                    this.files = None;
                    this.access = Access::Failed;
                }
                FileEvent::Choose(name) => {
                    if name == &this.container || !this.names.contains(name) {
                        return;
                    }
                    this.container = name.clone();
                    this.show_container(cx)
                }
            }
            cx.notify()
        })
        .detach();
        self.files = Some(files);
    }
}
impl Render for Browser {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = column().flex_1().gap_2().px_3().py_2();
        match self.access {
            Access::Checking => body.child("Checking Files access…"),
            Access::Disabled => body.child("Files is disabled by the server operator."),
            Access::Failed => body.child(
                line()
                    .flex_wrap()
                    .child("Couldn’t check Files access.")
                    .child(
                        control("retry-files", "Retry")
                            .child("Retry")
                            .on_click(cx.listener(|this, _, _, cx| this.check(false, cx))),
                    ),
            ),
            Access::Consent => {
                let warning = concat!(
                    "Enabling Files allows Kubernetes exec in all accessible Pods and containers on this connection until disconnect. ",
                    "Even read operations can execute untrusted image code and reveal mounted Secrets and service account tokens."
                );
                body.child(
                    column()
                        .id("files-consent")
                        .overflow_y_scroll()
                        .gap_2()
                        .p_3()
                        .max_w(px(580.))
                        .text_color(rgb(MUTED))
                        .child(
                            line()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(INK))
                                .child(icon("ShieldAlert").text_color(rgb(0xa36715)))
                                .child("Browse container files"),
                        )
                        .child(warning)
                        .child(
                            line().child(
                                control("enable-files", "Enable Files")
                                    .bg(rgb(ACCENT))
                                    .text_color(rgb(WHITE))
                                    .hover(|b| b.bg(rgb(0x923505)))
                                    .child("Enable Files")
                                    .on_click(cx.listener(|this, _, _, cx| this.check(true, cx))),
                            ),
                        ),
                )
            }
            Access::Enabled if self.names.is_empty() => body.child("No containers found."),
            Access::Enabled => {
                if let Some(files) = &self.files {
                    return body.child(files.clone());
                }
                body.child("The selected container is no longer available. Choose a container.")
                    .child(
                        line()
                            .flex_wrap()
                            .children(self.names.iter().enumerate().map(|(i, name)| {
                                control(("file-container", i), name.clone())
                                    .child(name.clone())
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.container = this.names[i].clone();
                                        this.show_container(cx);
                                        cx.notify()
                                    }))
                            })),
                    )
            }
        }
    }
}

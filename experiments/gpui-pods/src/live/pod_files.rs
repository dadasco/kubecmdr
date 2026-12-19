//! One transient Files browser per selected snapshot. Dropping the tab drops
//! its subscription, current directory and preview. The engine owns consent.
use super::*;
use gpui_pods::files::{Listing, Preview as TextPreview, child, size};

#[derive(PartialEq)]
enum Access {
    Checking,
    Disabled,
    Consent,
    Enabled,
}
#[derive(Clone, Copy, PartialEq)]
enum Action {
    Check,
    Enable,
    List,
    Preview,
    Usage,
}
use self::Action::*;
enum ResultView {
    Text(TextPreview),
    Binary,
    Usage(u64),
}
pub(super) struct Browser {
    host: Host,
    object: Value,
    names: Vec<String>,
    container: String,
    access: Access,
    dir: String,
    listing: Option<Listing>,
    hidden: bool,
    visible: gpui_pods::files::Visible,
    selected: Option<usize>,
    result: Option<ResultView>,
    pending: Option<Task<()>>,
    serial: u64,
    action: Action,
    retry: Option<&'static str>,
    reselect: Option<(String, String)>,
    left: UniformListScrollHandle,
    right: UniformListScrollHandle,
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
        let names: Vec<_> = p.data.containers().map(str::to_owned).collect();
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
                dir: "/".into(),
                listing: None,
                hidden: false,
                visible: Default::default(),
                selected: None,
                result: None,
                pending: None,
                serial: 0,
                action: Check,
                retry: None,
                reselect: None,
                left: Default::default(),
                right: Default::default(),
            };
            b.run(Check, cx);
            b
        }));
    }
}
fn message(code: &str) -> &'static str {
    match code {
        "filesDisabled" => "Files disabled. Check access again.",
        "filesExecDenied" | "forbidden" | "unauthorized" => {
            "Access denied. Check Pod read and exec permissions."
        }
        "filesBusy" => "File operations are busy. Try again.",
        "filesNotFound" | "filesChanged" | "filesType" => {
            "Entry unavailable or changed. Refresh the directory."
        }
        "filesUnsupportedOS" => "Choose a running Linux container.",
        "filesStopped" | "containerUnavailable" => "This container is not running.",
        "filesPathDenied" => "Permission denied for this path.",
        "filesTimeout" => "The read timed out. The remote process may continue.",
        "filesMissingExecutable" | "filesNoTools" | "filesNoShell" => {
            "Required file utilities are unavailable in this container."
        }
        _ => "Couldn’t read container files. Check the target and permissions.",
    }
}
async fn read(host: &Host, cmd: Value, generation: u64) -> Result<Value, String> {
    let mut stream = host.stream(cmd).map_err(|_| String::new())?;
    let first = stream.next_result().await.map_err(|e| e.code)?;
    let Payload::PodFiles { result } = first.payload else {
        return Err(String::new());
    };
    if first.generation != generation || first.sequence != 1 {
        return Err(String::new());
    }
    let end = stream.next_result().await.map_err(|e| e.code)?;
    if end.generation != generation || end.sequence != 2 || !matches!(end.payload, Payload::End) {
        return Err(String::new());
    }
    Ok(result)
}
fn modified(seconds: i64) -> String {
    seconds
        .checked_mul(1000)
        .filter(|ms| ms.unsigned_abs() <= 8_640_000_000_000_000)
        .map(timestamp)
        .unwrap_or_else(|| "Unknown time".into())
}
impl Browser {
    fn cancel(&mut self) {
        self.serial += 1;
        self.pending = None;
        self.retry = None;
        self.reselect = None;
    }
    fn path(&self) -> Option<String> {
        match self.selected {
            Some(i) => child(&self.dir, &self.listing.as_ref()?.entries.get(i)?.name),
            None => Some(self.dir.clone()),
        }
    }
    fn run(&mut self, action: Action, cx: &mut Context<Self>) {
        let host = self.host.clone();
        let generation = self.object["view"]["generation"]
            .as_u64()
            .unwrap_or_default();
        let access = matches!(action, Check | Enable);
        let command = if access {
            if action == Enable && self.access != Access::Consent {
                return;
            }
            self.access = Access::Checking;
            json!({"type":"fileAccess","connection":self.object["view"]["connection"],"enable":action==Enable})
        } else {
            let Some(container) = self.names.iter().find(|name| **name == self.container) else {
                return;
            };
            if self.access != Access::Enabled {
                return;
            }
            let (op, path) = match action {
                List => ("list", self.dir.clone()),
                Usage if self.selected.is_none() => ("usage", self.dir.clone()),
                Preview
                    if self.selected.is_some_and(|i| {
                        self.listing
                            .as_ref()
                            .and_then(|l| l.entries.get(i))
                            .is_some_and(|e| e.kind == "regular")
                    }) =>
                {
                    let Some(path) = self.path() else { return };
                    ("preview", path)
                }
                _ => return,
            };
            json!({"type":"podFiles","object":self.object,"container":container,"path":path,"action":op})
        };
        self.serial += 1;
        let token = self.serial;
        self.action = action;
        self.retry = None;
        self.result = None;
        self.right = Default::default();
        self.pending = Some(cx.spawn(async move |weak, cx| {
            let result = if access {
                bounded(
                    &host,
                    command,
                    cx.background_executor().timer(Duration::from_secs(15)),
                )
                .await
            } else {
                read(&host, command, generation).await
            };
            let _ = weak.update(cx, |this, cx| {
                if token != this.serial {
                    return;
                }
                this.pending = None;
                match result {
                    Ok(v) => {
                        if !this.finish(v, cx) {
                            this.retry = Some("Unexpected file response.")
                        }
                    }
                    Err(code) => {
                        if access || code == "filesDisabled" {
                            this.action = Check;
                            this.access = Access::Checking;
                            this.listing = None;
                            this.selected = None;
                        }
                        this.retry = Some(if access {
                            "Couldn’t check Files access."
                        } else {
                            message(&code)
                        })
                    }
                }
                cx.notify()
            });
        }));
        cx.notify()
    }
    fn finish(&mut self, v: Value, cx: &mut Context<Self>) -> bool {
        match self.action {
            Check | Enable => {
                self.action = Check;
                if v["type"] != "fileAccess" {
                    return false;
                }
                self.access = match (v["allowed"].as_bool(), v["enabled"].as_bool()) {
                    (Some(false), _) => Access::Disabled,
                    (Some(true), Some(false)) => Access::Consent,
                    (Some(true), Some(true)) => Access::Enabled,
                    _ => return false,
                };
                if self.access == Access::Enabled && !self.names.is_empty() {
                    self.directory("/".into(), cx)
                }
            }
            List => {
                let Some(list) = Listing::parse(v) else {
                    return false;
                };
                self.visible = list.visible(self.hidden);
                self.listing = Some(list);
                if let Some((name, kind)) = self.reselect.take() {
                    let list = self.listing.as_ref().unwrap();
                    if let Some(i) = list.entries.iter().position(|e| {
                        e.name == name && e.kind == kind && (self.hidden || !name.starts_with('.'))
                    }) {
                        self.select(i, cx)
                    } else {
                        self.retry = Some("File changed or missing from this listing.")
                    }
                }
            }
            Preview => {
                self.result = match v["type"].as_str() {
                    Some("binary") => Some(ResultView::Binary),
                    Some("text") => {
                        let (Some(text), Some(truncated)) =
                            (v["text"].as_str(), v["truncated"].as_bool())
                        else {
                            return false;
                        };
                        gpui_pods::files::Preview::new(text.to_owned(), truncated)
                            .map(ResultView::Text)
                    }
                    _ => None,
                };
                if self.result.is_none() {
                    return false;
                }
            }
            Usage => {
                let Some(n) = v["kib"].as_u64().filter(|_| v["type"] == "usage") else {
                    return false;
                };
                self.result = Some(ResultView::Usage(n));
            }
        }
        true
    }
    fn directory(&mut self, path: String, cx: &mut Context<Self>) {
        self.cancel();
        self.dir = path;
        self.visible = Default::default();
        self.listing = None;
        self.selected = None;
        self.left = Default::default();
        self.run(List, cx)
    }
    fn select(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(e) = self.listing.as_ref().and_then(|l| l.entries.get(i)) else {
            return;
        };
        let Some(path) = child(&self.dir, &e.name) else {
            return;
        };
        let action = e.action();
        self.cancel();
        self.result = None;
        match action {
            Some("list") => self.directory(path, cx),
            Some("preview") => {
                self.selected = Some(i);
                self.run(Preview, cx)
            }
            _ => {
                self.selected = Some(i);
                cx.notify()
            }
        }
    }
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let file = self
            .selected
            .and_then(|i| self.listing.as_ref()?.entries.get(i))
            .map(|e| (e.name.clone(), e.kind.clone()));
        self.directory(self.dir.clone(), cx);
        self.reselect = file;
    }
    fn toggle_hidden(&mut self, cx: &mut Context<Self>) {
        self.hidden = !self.hidden;
        if !self.hidden
            && let Some(path) = self.path()
        {
            let parent = gpui_pods::files::visible_ancestor(&path);
            if parent != path {
                self.directory(parent.into(), cx);
                return;
            }
        }
        if let Some(list) = &self.listing {
            self.visible = list.visible(self.hidden);
            self.left = Default::default();
        }
        cx.notify()
    }
    fn listing(&self, cx: &mut Context<Self>) -> Div {
        let count = self.visible.indices.len();
        let rows = uniform_list(
            "file-entries",
            count,
            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                let Some(list) = &this.listing else {
                    return Vec::new();
                };
                let token = this.serial;
                range
                    .filter_map(|i| {
                        let i = *this.visible.indices.get(i)?;
                        let e = list.entries.get(i)?;
                        let dir = e.kind == "directory";
                        let name = e.name.escape_debug().to_string();
                        let meta = match e.kind.as_str() {
                            "directory" => "›".into(),
                            "regular" => size(e.bytes),
                            kind => kind.to_owned(),
                        };
                        Some(
                            control(("file", i), format!("{} {name}", e.kind))
                                .h(px(26.))
                                .w_full()
                                .border_0()
                                .rounded_none()
                                .when(this.selected == Some(i), |el| {
                                    el.bg(rgb(TINT)).text_color(rgb(ACCENT))
                                })
                                .child(div().flex_1().min_w_0().truncate().child(if dir {
                                    format!("›  {name}")
                                } else {
                                    name
                                }))
                                .child(div().text_size(px(11.)).text_color(rgb(MUTED)).child(meta))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if token == this.serial {
                                        this.select(i, cx)
                                    }
                                })),
                        )
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.left)
        .size_full();
        column()
            .flex_1()
            .min_w_0()
            .h_full()
            .border_r_1()
            .border_color(rgb(LINE))
            .child(rows)
    }
    fn metadata_rows(&self, cx: &mut Context<Self>) -> Div {
        let rows = uniform_list(
            "file-metadata",
            self.visible.indices.len(),
            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                let Some(list) = &this.listing else {
                    return Vec::new();
                };
                let token = this.serial;
                range
                    .filter_map(|index| {
                        let i = *this.visible.indices.get(index)?;
                        let e = list.entries.get(i)?;
                        let name = e.name.escape_debug().to_string();
                        let bytes = if e.kind == "regular" {
                            size(e.bytes)
                        } else {
                            "—".to_owned()
                        };
                        Some(
                            control(("file-meta", i), name.clone())
                                .h(px(24.))
                                .w_full()
                                .px_0()
                                .border_0()
                                .rounded_none()
                                .child(div().min_w_0().flex_1().truncate().child(name))
                                .child(div().w(px(75.)).child(bytes))
                                .child(
                                    div()
                                        .w(px(185.))
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(12.))
                                        .child(modified(e.modified)),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if token == this.serial {
                                        this.select(i, cx)
                                    }
                                })),
                        )
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.right)
        .size_full();
        column()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(
                line()
                    .text_size(px(12.))
                    .text_color(rgb(MUTED))
                    .child(div().flex_1().child("Name"))
                    .child(div().w(px(75.)).child("Size"))
                    .child(div().w(px(185.)).child("Modified")),
            )
            .child(rows)
    }
    fn content(&self, cx: &mut Context<Self>) -> Div {
        let mut body = column().flex_1().min_w_0().h_full().px_3().gap_1();
        if let Some(e) = self
            .selected
            .and_then(|i| self.listing.as_ref()?.entries.get(i))
        {
            body = body.child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(MUTED))
                    .child(format!(
                        "{} · {} · {}",
                        e.kind,
                        size(e.bytes),
                        modified(e.modified)
                    )),
            );
            if matches!(e.kind.as_str(), "link" | "special") {
                body = body.child("Metadata only. Links and special files are not opened.")
            }
        } else if let Some(list) = &self.listing {
            let (dirs, files, bytes) = self.visible.summary;
            let others = self.visible.indices.len() - dirs - files;
            let suffix = if others > 0 {
                format!(" · {others} other")
            } else {
                String::new()
            };
            body = body.child(format!(
                "{dirs} {} · {files} {} · {} in files{suffix}",
                if dirs == 1 { "folder" } else { "folders" },
                if files == 1 { "file" } else { "files" },
                size(bytes)
            ));
            if self.visible.indices.is_empty() {
                body = body.child(if list.entries.is_empty() {
                    "No entries."
                } else {
                    "Only hidden entries."
                });
            }
            if list.partial {
                body = body.child(
                    div()
                        .text_color(rgb(ACCENT))
                        .child("Partial listing. Counts include visible entries only."),
                )
            }
            if self.pending.is_none() && self.result.is_none() && self.retry.is_none() {
                body = body
                    .child(
                        line().child(
                            control("disk-usage", "Calculate total size")
                                .child("Calculate total size")
                                .on_click(cx.listener(|this, _, _, cx| this.run(Usage, cx))),
                        ),
                    )
                    .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(
                        "Includes hidden entries and nested mounts. Does not follow symlinks.",
                    ))
            }
        }
        if self.pending.is_some() {
            return body.child(
                line()
                    .child(if self.action == Usage {
                        "Calculating…"
                    } else {
                        "Reading…"
                    })
                    .child(control("cancel-files", "Cancel").child("Cancel").on_click(
                        cx.listener(|this, _, _, cx| {
                            this.cancel();
                            this.retry = Some("Cancelled. The remote process may continue.");
                            cx.notify()
                        }),
                    )),
            );
        }
        if let Some(reason) = self.retry {
            return body.child(self.retry_row(reason, cx));
        }
        if self.selected.is_none() && !self.visible.indices.is_empty() {
            if let Some(ResultView::Usage(n)) = &self.result {
                body = body.child(format!("{n} KiB recursive disk usage"))
            }
            return body.child(self.metadata_rows(cx));
        }
        match &self.result {
            Some(ResultView::Binary) => {
                body.child("Binary file or unsupported text encoding. Preview unavailable.")
            }
            Some(ResultView::Usage(n)) => body.child(format!("{n} KiB recursive disk usage")),
            Some(ResultView::Text(p)) => {
                if p.truncated {
                    body = body.child("Preview truncated at 1 MiB.")
                }
                if p.rows() == 0 {
                    return body.child("Empty file.");
                }
                let rows = uniform_list(
                    "file-text",
                    p.rows(),
                    cx.processor(|this, range: std::ops::Range<usize>, _, _| {
                        let Some(ResultView::Text(p)) = &this.result else {
                            return Vec::new();
                        };
                        range
                            .filter(|&i| i < p.rows())
                            .map(|i| {
                                let (n, text) = p.line(i);
                                line()
                                    .h(px(18.))
                                    .text_size(px(12.))
                                    .whitespace_nowrap()
                                    .child(
                                        div()
                                            .w(px(52.))
                                            .text_color(rgb(MUTED))
                                            .child(n.to_string()),
                                    )
                                    .child(text.to_owned())
                            })
                            .collect()
                    }),
                )
                .track_scroll(&self.right)
                .size_full();
                body.child(
                    column()
                        .id("file-scroll")
                        .flex_1()
                        .overflow_x_scroll()
                        .child(
                            div()
                                .w(px(72. + p.longest as f32 * 12.))
                                .min_w_full()
                                .h_full()
                                .child(rows),
                        ),
                )
            }
            None => body,
        }
    }
    fn retry_row(&self, reason: &'static str, cx: &mut Context<Self>) -> Div {
        line().flex_wrap().child(reason).child(
            control("retry-files", "Retry")
                .child("Retry")
                .on_click(cx.listener(|this, _, _, cx| this.run(this.action, cx))),
        )
    }
}
impl Render for Browser {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = column().flex_1().min_h_0().gap_2().px_3().py_2();
        match self.access{
        Access::Checking=>return if let Some(message)=self.retry{body.child(self.retry_row(message,cx))}else{body.child("Checking Files access…")},
        Access::Disabled=>return body.child("Files is disabled by the server operator."),
        Access::Consent=>return body.child(column().id("files-consent").overflow_y_scroll().gap_2().p_3().bg(rgb(BG))
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Browse container files"))
            .child("Enabling Files allows Kubernetes exec in all accessible Pods and containers on this connection until disconnect. Even reads can execute untrusted image code and reveal mounted Secrets and service account tokens.")
            .child(line().child(control("enable-files","Enable Files").bg(rgb(TINT)).text_color(rgb(ACCENT)).child("Enable Files").on_click(cx.listener(|this,_,_,cx|this.run(Enable,cx)))))),
        Access::Enabled=>{}
    }
        if self.names.is_empty() {
            return body.child("No containers found.");
        }
        let mut picker = line()
            .id("file-containers")
            .min_w_0()
            .flex_1()
            .overflow_x_scroll()
            .child("Container");
        for (i, name) in self.names.iter().enumerate() {
            picker = picker.child(
                control(("file-container", i), name.clone())
                    .child(name.clone())
                    .when(self.container == *name, |el| {
                        el.bg(rgb(TINT)).text_color(rgb(ACCENT))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.names[i] != this.container {
                            this.container = this.names[i].clone();
                            this.hidden = false;
                            this.directory("/".into(), cx)
                        }
                    })),
            );
        }
        if !self.names.contains(&self.container) {
            return body
                .child(picker)
                .child("The selected container is no longer available. Choose a container.");
        }
        let mut crumbs = line().id("file-path").min_w_0().overflow_x_scroll();
        let mut path = String::new();
        for (i, part) in self.dir.split('/').enumerate() {
            if i > 0 && part.is_empty() {
                continue;
            }
            if i > 0 {
                path.push('/');
                path.push_str(part)
            }
            let target = if i == 0 { "/".to_owned() } else { path.clone() };
            let label = if i == 0 {
                "/".into()
            } else {
                part.escape_debug().to_string()
            };
            crumbs = crumbs.child(
                control(("file-dir", i), label.clone())
                    .border_0()
                    .child(label)
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.directory(target.clone(), cx)),
                    ),
            );
        }
        if let Some(e) = self
            .selected
            .and_then(|i| self.listing.as_ref()?.entries.get(i))
        {
            crumbs = crumbs.child(e.name.escape_debug().to_string())
        }
        body.child(
            line()
                .child(picker)
                .child(
                    control("file-hidden", "Show hidden")
                        .child("Show hidden")
                        .when(self.hidden, |el| el.bg(rgb(TINT)).text_color(rgb(ACCENT)))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_hidden(cx))),
                )
                .child(
                    control("refresh-files", "Refresh files")
                        .child("Refresh")
                        .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
                ),
        )
        .child(crumbs)
        .child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .child(self.listing(cx))
                .child(self.content(cx)),
        )
    }
}

//! Both file views share presentation, navigation, and bounded preview indexing.
//! The source owns its target for the entire lifetime of this view.
use crate::{console_selection::Selection, style::*};
use gpui::{prelude::*, *};
use gpui_pods::files::{self, Preview, Tree};
use serde_json::Value;
#[cfg(feature = "pod-files")]
use {crate::adapter::Host, gpui_pods::live_protocol::Payload, serde_json::json, std::rc::Rc};

#[derive(Clone)]
pub enum Source {
    #[cfg(feature = "volume-browser")]
    Volume(crate::volume_session::Session),
    #[cfg(feature = "pod-files")]
    Pod(Rc<Pod>),
}
#[cfg(feature = "pod-files")]
pub struct Pod {
    pub host: Host,
    pub object: Value,
    pub names: Rc<[String]>,
    pub container: String,
}
#[cfg(feature = "pod-files")]
pub enum FileEvent {
    Choose(String),
    Disabled,
}
#[cfg(feature = "pod-files")]
impl EventEmitter<FileEvent> for Files {}

#[cfg(feature = "pod-files")]
impl Pod {
    async fn request(&self, generation: u64, path: String, action: &str) -> Result<Value, String> {
        let cmd = json!({"type":"podFiles","object":self.object,"container":self.container,"path":path,"action":action});
        read(&self.host, cmd, generation).await
    }
}
impl Source {
    async fn read(&self, generation: u64, path: String, directory: bool) -> Result<Value, String> {
        match self {
            #[cfg(feature = "volume-browser")]
            Self::Volume(session) => session.read(generation, path, directory).await,
            #[cfg(feature = "pod-files")]
            Self::Pod(pod) => {
                pod.request(generation, path, if directory { "list" } else { "preview" })
                    .await
            }
        }
    }
    #[cfg(feature = "pod-files")]
    fn pod(&self) -> Option<&Rc<Pod>> {
        match self {
            Self::Pod(pod) => Some(pod),
            #[cfg(feature = "volume-browser")]
            Self::Volume(_) => None,
        }
    }
}

#[cfg(feature = "pod-files")]
enum Usage {
    Idle,
    Waiting { _task: Task<()> },
    Size(u64),
    Failed(&'static str),
}
#[cfg(feature = "pod-files")]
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
#[cfg(feature = "pod-files")]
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

fn alert(text: impl Into<SharedString>) -> Div {
    div().text_color(rgb(0xa22d1e)).child(text.into())
}
pub struct Files {
    #[cfg(feature = "pod-files")]
    usage: Usage,
    #[cfg(feature = "pod-files")]
    picker: Option<usize>,
    #[cfg(feature = "pod-files")]
    menu_scroll: ScrollHandle,
    source: Source,
    generation: u64,
    tree: Tree,
    path: String,
    kind: String,
    meta: String,
    pending: Option<Task<()>>,
    message: Option<&'static str>,
    retry: bool,
    branches: std::collections::HashMap<String, Result<Task<()>, String>>,
    selection: Selection,
    preview: Option<Preview>,
    page: usize,
    syntax: gpui_pods::inspection::Syntax,
    right: UniformListScrollHandle,
}
fn glyph(kind: &str, open: bool) -> Svg {
    match kind {
        "directory" => icon(if open { "FolderOpen" } else { "Folder" }).text_color(rgb(ACCENT)),
        "regular" => icon("File"),
        "link" => icon("Link2"),
        _ => icon("SquareDashed"),
    }
}
fn modified(time: i64) -> String {
    time.checked_mul(1000)
        .filter(|n| n.unsigned_abs() <= 8640000000000000)
        .map(crate::adapter::timestamp)
        .unwrap_or_else(|| "Unknown time".into())
}
impl Files {
    pub fn scroll(&mut self, key: &str, cx: &mut Context<Self>) {
        let row_height = if self.preview.is_some() {
            console::ROW
        } else {
            32.
        };
        let (top, step) = {
            let list = self.right.0.borrow();
            let top = (f32::from(-list.base_handle.offset().y) / row_height) as usize;
            let visible = (f32::from(list.base_handle.bounds().size.height) / row_height) as usize;
            (top, visible.saturating_sub(1).max(1))
        };
        let count = self.preview.as_ref().map_or_else(
            || {
                self.tree
                    .list(&self.path)
                    .map_or(0, |f| f.visible.indices.len())
            },
            |p| self.page_range(p).len(),
        );
        let target = match key {
            "home" => 0,
            "end" => count,
            "pageup" => top.saturating_sub(step),
            _ => top + step,
        };
        self.right
            .scroll_to_item_strict(target.min(count.saturating_sub(1)), ScrollStrategy::Top);
        cx.notify()
    }

    pub fn new(source: Source, generation: u64, cx: &mut Context<Self>) -> Self {
        let mut files = Self {
            source,
            #[cfg(feature = "pod-files")]
            usage: Usage::Idle,
            #[cfg(feature = "pod-files")]
            picker: None,
            #[cfg(feature = "pod-files")]
            menu_scroll: ScrollHandle::new(),
            generation,
            tree: Tree::default(),
            path: "/".into(),
            kind: "directory".into(),
            meta: String::new(),
            pending: None,
            message: None,
            retry: false,
            branches: Default::default(),
            selection: Selection::new(cx),
            preview: None,
            page: 0,
            syntax: Default::default(),
            right: Default::default(),
        };
        files.select("/".into(), false, cx);
        files
    }
    fn select(&mut self, path: String, refresh: bool, cx: &mut Context<Self>) {
        if refresh {
            self.branches.clear();
        } else {
            self.branches.remove(&path);
        }
        #[cfg(feature = "pod-files")]
        {
            self.usage = Usage::Idle;
            self.picker = None;
        }
        if refresh && self.kind != "directory" {
            self.refresh_file(cx);
            return;
        }
        self.tree.reveal(&path);
        let entry = if path == "/" {
            None
        } else {
            let Some((parent, name)) = path.rsplit_once('/') else {
                return;
            };
            let Some(e) = self
                .tree
                .list(if parent.is_empty() { "/" } else { parent })
                .and_then(|f| f.listing.entries.iter().find(|e| e.name == name))
            else {
                return;
            };
            if !self.tree.hidden && name.starts_with('.') {
                return;
            }
            Some(e)
        };
        self.pending = None;
        self.selection.clear();
        self.preview = None;
        self.page = 0;
        self.syntax = Default::default();
        self.message = None;
        self.retry = false;
        self.right = Default::default();
        self.path = path.clone();
        self.meta = entry
            .map(|e| {
                format!(
                    "{} · {} · {}",
                    e.kind,
                    files::size(e.bytes),
                    modified(e.modified)
                )
            })
            .unwrap_or_default();
        self.kind = entry.map_or("directory", |e| e.kind.as_str()).to_owned();
        cx.notify();
        if entry.is_some_and(|e| e.action().is_none()) {
            self.message = Some("Links and special files cannot be previewed.");
            return;
        }
        if self.kind == "directory" && self.tree.list(&path).is_some() {
            if !refresh {
                return;
            }
            self.tree.invalidate(&path);
        }
        let source = self.source.clone();
        let generation = self.generation;
        let directory = self.kind == "directory";
        self.pending = Some(cx.spawn(async move |weak, cx| {
            let result = source.read(generation, path.clone(), directory).await;
            let _ = weak.update(cx, |this, cx| {
                this.pending = None;
                match result {
                    Ok(v) if directory => {
                        if !this.tree.insert(&path, v) {
                            this.failure("", cx)
                        }
                    }
                    Ok(v) if v["type"] == "binary" => {
                        this.message =
                            Some("Binary file or unsupported text encoding. Preview unavailable.")
                    }
                    Ok(v) if v["type"] == "text" => {
                        this.preview = v["text"]
                            .as_str()
                            .zip(v["truncated"].as_bool())
                            .and_then(|(text, truncated)| Preview::new(text.to_owned(), truncated));
                        match &this.preview {
                            None => this.failure("", cx),
                            Some(p) if p.rows() == 0 => this.message = Some("Empty file."),
                            _ => this.set_page(0, cx),
                        }
                    }
                    Err(code) => this.failure(&code, cx),
                    _ => this.failure("", cx),
                }
                cx.notify()
            });
        }));
    }
    // A partial parent listing can omit the selected file. Retain its identity
    // for retry, and never issue a preview until a fresh listing confirms it.
    fn refresh_file(&mut self, cx: &mut Context<Self>) {
        let Some((parent, name)) = self.path.rsplit_once('/') else {
            return;
        };
        let parent = if parent.is_empty() { "/" } else { parent }.to_owned();
        let name = name.to_owned();
        let source = self.source.clone();
        let generation = self.generation;
        self.selection.clear();
        self.preview = None;
        self.syntax = Default::default();
        self.message = None;
        self.pending = Some(cx.spawn(async move |weak, cx| {
            let result = source.read(generation, parent.clone(), true).await;
            let _ = weak.update(cx, |this, cx| {
                this.pending = None;
                cx.notify();
                let value = match result {
                    Ok(value) => value,
                    Err(code) => return this.failure(&code, cx),
                };
                this.branches.clear();
                if !this.tree.insert(&parent, value) {
                    return this.failure("", cx);
                }
                let listing = &this.tree.list(&parent).unwrap().listing;
                if let Some(entry) = listing.entries.iter().find(|e| e.name == name) {
                    if entry.kind == "regular" && this.kind != "regular" {
                        return this.failure("filesChanged", cx);
                    }
                    this.select(this.path.clone(), false, cx);
                } else {
                    this.message = Some(if listing.partial {
                        "Partial listing. The selected entry was not returned."
                    } else {
                        "The selected entry was not found."
                    });
                    this.retry = true;
                }
            });
        }));
        cx.notify()
    }
    fn cancel(&mut self, cx: &mut Context<Self>) {
        self.pending = None;
        self.message = Some("Cancelled. The remote process may continue.");
        self.retry = true;
        cx.notify()
    }
    fn failure(&mut self, code: &str, cx: &mut Context<Self>) {
        #[cfg(feature = "pod-files")]
        if self.source.pod().is_some() {
            if code == "filesDisabled" {
                cx.emit(FileEvent::Disabled)
            }
        }
        #[cfg(not(feature = "pod-files"))]
        let _ = cx;
        self.retry = true;
        self.message = Some(self.error_message(code));
    }
    fn error_message(&self, code: &str) -> &'static str {
        #[cfg(feature = "pod-files")]
        if self.source.pod().is_some() {
            return message(code);
        }
        match code {
            "filesPathDenied" | "forbidden" => "Permission denied for this path.",
            "filesTimeout" => "The file operation timed out.",
            "filesNotFound" | "filesChanged" | "filesType" => {
                "Entry unavailable or changed. Refresh the directory."
            }
            "filesBusy" => "File operations are busy. Try again.",
            _ => "Couldn’t read this path. Check access and session status.",
        }
    }
    #[cfg(feature = "pod-files")]
    fn calculate(&mut self, cx: &mut Context<Self>) {
        let Some(pod) = self.source.pod().cloned() else {
            return;
        };
        if self.kind != "directory"
            || self.tree.list(&self.path).is_none()
            || matches!(self.usage, Usage::Waiting { .. })
        {
            return;
        }
        let generation = self.generation;
        let path = self.path.clone();
        let task = cx.spawn(async move |weak, cx| {
            let result = pod.request(generation, path, "usage").await;
            let _ = weak.update(cx, |this, cx| {
                this.usage = match result {
                    Ok(v) if v["type"] == "usage" => v["kib"]
                        .as_u64()
                        .map(Usage::Size)
                        .unwrap_or(Usage::Failed("Unexpected file response.")),
                    Err(code) => {
                        if code == "filesDisabled" {
                            cx.emit(FileEvent::Disabled)
                        }
                        Usage::Failed(message(&code))
                    }
                    _ => Usage::Failed("Unexpected file response."),
                };
                cx.notify()
            });
        });
        self.usage = Usage::Waiting { _task: task };
        cx.notify()
    }
    #[cfg(feature = "pod-files")]
    fn usage_control(&self, cx: &mut Context<Self>) -> Div {
        let row = line().flex_wrap();
        const TIP: &str = "Recursive disk usage including hidden entries and nested mounts, without following symlinks";
        match self.usage {
            Usage::Idle => row.child(
                control("file-usage", "Calculate total size")
                    .tooltip(|_, cx| cx.new(|_| Tip(TIP.into())).into())
                    .child(icon("Calculator"))
                    .child("Calculate total size")
                    .on_click(cx.listener(|this, _, _, cx| this.calculate(cx))),
            ),
            Usage::Waiting { .. } => row.child("Calculating…").child(
                control("file-usage-cancel", "Cancel")
                    .child("Cancel")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.usage = Usage::Idle;
                        cx.notify()
                    })),
            ),
            Usage::Size(kib) => row.child(format!(
                "{kib} KiB recursive disk usage including hidden entries and nested mounts"
            )),
            Usage::Failed(reason) => row.child(alert(reason)).child(
                control("file-usage-retry", "Retry")
                    .child("Retry")
                    .on_click(cx.listener(|this, _, _, cx| this.calculate(cx))),
            ),
        }
    }
    #[cfg(feature = "pod-files")]
    fn picker(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let pod = self.source.pod()?;
        let current = pod.names.iter().position(|name| name == &pod.container)?;
        Some(
            control("file-container", format!("Container: {}", pod.container))
                .tooltip({
                    let name = pod.container.clone();
                    move |_, cx| cx.new(|_| Tip(name.clone())).into()
                })
                .justify_between()
                .w(px(144.))
                .child(div().truncate().child(pod.container.clone()))
                .child(icon("ChevronDown"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.picker = if this.picker.is_none() {
                        this.menu_scroll.scroll_to_item(current);
                        Some(current)
                    } else {
                        None
                    };
                    cx.notify()
                }))
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                    let Some(pod) = this.source.pod() else { return };
                    let index = this.picker.unwrap_or(current);
                    this.picker = match event.keystroke.key.as_str() {
                        "up" => Some(index.saturating_sub(1)),
                        "down" => Some((index + 1).min(pod.names.len() - 1)),
                        "escape" if this.picker.is_some() => None,
                        "enter" | "space" if this.picker.is_some() => {
                            cx.emit(FileEvent::Choose(pod.names[index].clone()));
                            None
                        }
                        "tab" => {
                            this.picker = None;
                            cx.notify();
                            return;
                        }
                        _ => return,
                    };
                    if let Some(selected) = this.picker {
                        this.menu_scroll.scroll_to_item(selected);
                    }
                    cx.stop_propagation();
                    cx.notify()
                })),
        )
    }
    #[cfg(feature = "pod-files")]
    fn menu(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let highlight = self.picker?;
        let pod = self.source.pod()?;
        Some(
            column()
                .absolute()
                .top(px(30.))
                .left_0()
                .id("container-list")
                .w(px(212.))
                .min_w(px(212.))
                .max_w(relative(0.9))
                .track_scroll(&self.menu_scroll)
                .max_h(px(138.))
                .overflow_y_scroll()
                .bg(rgb(WHITE))
                .border_1()
                .border_color(rgb(LINE))
                .rounded_md()
                .shadow_md()
                .p_1()
                .occlude()
                .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    let origin = this.menu_scroll.bounds().origin;
                    let trigger =
                        Bounds::new(point(origin.x, origin.y - px(30.)), size(px(144.), px(28.)));
                    if trigger.contains(&event.position) {
                        return;
                    }
                    this.picker = None;
                    cx.notify()
                }))
                .children(pod.names.iter().enumerate().map(|(i, name)| {
                    let target = name.clone();
                    control(("container-option", i), name.clone())
                        .tooltip({
                            let name = name.clone();
                            move |_, cx| cx.new(|_| Tip(name.clone())).into()
                        })
                        .border_0()
                        .w_full()
                        .child(div().truncate().child(name.clone()))
                        .when(i == highlight, |d| d.bg(rgb(TINT)).text_color(rgb(ACCENT)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.picker = None;
                            cx.emit(FileEvent::Choose(target.clone()));
                            cx.notify()
                        }))
                })),
        )
    }
    fn tools(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let mut route = line().id("path").min_w_0().flex_1().overflow_x_scroll();
        let mut path = String::new();
        for (i, name) in self.path.split('/').enumerate() {
            if i > 0 {
                if name.is_empty() {
                    break;
                }
                path.push('/');
                path.push_str(name);
                route = route.child(icon("ChevronRight").size(px(13.)))
            }
            let target = if i == 0 { "/".to_owned() } else { path.clone() };
            let label = if i == 0 {
                "/".to_owned()
            } else {
                name.escape_debug().to_string()
            };
            route = route.child(
                control(("crumb", i), label.clone())
                    .border_0()
                    .px_1()
                    .when(target == self.path, |d| {
                        d.text_color(rgb(ACCENT)).bg(rgb(TINT))
                    })
                    .child(label)
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.select(target.clone(), false, cx)),
                    ),
            )
        }
        let tools = line().id("file-tools");
        #[cfg(feature = "pod-files")]
        let tools = tools.children(self.picker(cx));
        tools
            .child(route)
            .child(
                control("hidden", "Show hidden")
                    .border_0()
                    .child(
                        div()
                            .size(px(14.))
                            .rounded_sm()
                            .border_1()
                            .border_color(rgb(BORDER))
                            .when(self.tree.hidden, |d| {
                                d.bg(rgb(ACCENT))
                                    .child(icon("Check").size(px(12.)).text_color(rgb(WHITE)))
                            }),
                    )
                    .child("Show hidden")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.tree.show_hidden(!this.tree.hidden);
                        let target = files::visible_ancestor(&this.path);
                        if !this.tree.hidden && target != this.path {
                            this.select(target.to_owned(), false, cx)
                        }
                        cx.notify()
                    })),
            )
            .child(
                control("refresh", "Refresh")
                    .child(icon("RefreshCw"))
                    .child("Refresh")
                    .on_click(
                        cx.listener(|this, _, _, cx| this.select(this.path.clone(), true, cx)),
                    ),
            )
    }
    fn toggle(&mut self, path: String, cx: &mut Context<Self>) {
        if let Some(Ok(_)) = self.branches.remove(&path) {
            cx.notify();
            return;
        }
        if self.tree.list(&path).is_some() {
            if self.tree.open(&path) {
                self.branches.retain(|p, _| {
                    path != "/" && !p.strip_prefix(&path).is_some_and(|s| s.starts_with('/'))
                });
            }
            self.tree.toggle(&path);
            cx.notify();
            return;
        }
        if path == self.path {
            if self.pending.is_some() {
                self.cancel(cx)
            } else {
                self.select(path, false, cx)
            }
            return;
        }
        // Keep expansion and its error on the branch, independent of the selected file.
        let source = self.source.clone();
        let generation = self.generation;
        let target = path.clone();
        let task = cx.spawn(async move |weak, cx| {
            let result = source.read(generation, path.clone(), true).await;
            let _ = weak.update(cx, |this, cx| {
                this.branches.remove(&path);
                cx.notify();
                let code = match result {
                    Ok(value) => {
                        if this.tree.insert(&path, value) {
                            return;
                        }
                        String::new()
                    }
                    Err(code) => code,
                };
                #[cfg(feature = "pod-files")]
                if code == "filesDisabled" && this.source.pod().is_some() {
                    cx.emit(FileEvent::Disabled);
                    return;
                }
                this.branches.insert(path, Err(code));
            });
        });
        self.branches.insert(target, Ok(task));
        cx.notify();
    }
    fn tree(&self, cx: &mut Context<Self>) -> impl IntoElement {
        uniform_list(
            "tree",
            self.tree.rows.len(),
            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                range
                    .filter_map(|i| {
                        let row = this.tree.rows.get(i)?;
                        let (path, name, kind) = if let Some(index) = row.index {
                            let e = this.tree.list(&row.parent)?.listing.entries.get(index)?;
                            (
                                files::child(&row.parent, &e.name)?,
                                e.name.escape_debug().to_string(),
                                e.kind.as_str(),
                            )
                        } else {
                            ("/".to_owned(), "/".to_owned(), "directory")
                        };
                        let open = this.tree.open(&path);
                        let mut node = line()
                            .id(("branch", i))
                            .w_full()
                            .h(px(26.))
                            .rounded_sm()
                            .gap_0()
                            .pl(px((row.depth.min(8) * 15) as f32))
                            .hover(|d| d.bg(rgb(0xfff6ef)))
                            .when(path == this.path, |d| {
                                d.bg(rgb(TINT)).text_color(rgb(ACCENT))
                            });
                        if kind == "directory" {
                            let target = path.clone();
                            let (action, symbol) = match this.branches.get(&path) {
                                Some(Ok(_)) => ("Cancel loading", "X"),
                                Some(Err(_)) => ("Retry", "RefreshCw"),
                                None if open => ("Collapse", "ChevronDown"),
                                None => ("Expand", "ChevronRight"),
                            };
                            node = node.child(
                                control(("toggle", i), format!("{action} {name}"))
                                    .border_0()
                                    .bg(rgba(0))
                                    .px_0()
                                    .h(px(24.))
                                    .w(px(20.))
                                    .child(icon(symbol))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.toggle(target.clone(), cx)
                                    })),
                            )
                        } else {
                            node = node.child(div().w(px(20.)).flex_shrink_0())
                        }
                        let branch = this.branches.get(&path);
                        Some(
                            node.child(
                                control(("entry", i), name.clone())
                                    .h(px(24.))
                                    .bg(rgba(0))
                                    .border_0()
                                    .pl_0()
                                    .flex_1()
                                    .min_w_0()
                                    .child(glyph(kind, open))
                                    .child(div().truncate().child(name))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.select(path.clone(), false, cx)
                                    })),
                            )
                            .when_some(branch, |node, state| match state {
                                Ok(_) => node.child("Loading…"),
                                Err(code) => {
                                    let reason = this.error_message(code);
                                    node.child(
                                        div()
                                            .id(("branch-error", i))
                                            .text_color(rgb(0xa22d1e))
                                            .child("Failed")
                                            .tooltip(move |_, cx| {
                                                cx.new(|_| Tip(reason.into())).into()
                                            }),
                                    )
                                }
                            }),
                        )
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .size_full()
    }
    fn page_range(&self, p: &Preview) -> std::ops::Range<usize> {
        p.page(self.page)
    }
    fn set_page(&mut self, page: usize, cx: &mut Context<Self>) {
        let Some(p) = &self.preview else { return };
        self.selection.clear();
        self.page = page.min(p.pages().saturating_sub(1));
        self.right = Default::default();
        if self.path.rsplit_once('.').is_some_and(|(_, ext)| {
            ext.eq_ignore_ascii_case("yaml") || ext.eq_ignore_ascii_case("yml")
        }) {
            self.syntax = gpui_pods::inspection::Syntax::new(p.page_text(self.page));
        }
        cx.notify()
    }
    pub(crate) fn selected_text(&self, w: &Window) -> Option<String> {
        let span = self.selection.selected(w)?;
        let p = self.preview.as_ref()?;
        let page = self.page_range(p);
        span.text(page.len(), |row| p.raw_row(page.start + row))
    }
    fn pane(&self, cx: &mut Context<Self>) -> Div {
        let mut pane = column().flex_1().p_2().gap_2();
        if self.kind != "directory" {
            pane = pane
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(self.path.escape_debug().to_string()),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(MUTED))
                        .child(self.meta.clone()),
                )
        }
        if self.pending.is_some() {
            return pane.child(
                line().child("Loading…").child(
                    control("file-cancel", "Cancel")
                        .child("Cancel")
                        .on_click(cx.listener(|this, _, _, cx| this.cancel(cx))),
                ),
            );
        }
        if let Some(message) = self.message {
            pane = pane.child(message);
            if self.retry {
                pane = pane.child(
                    line().child(control("retry", "Retry").child("Retry").on_click(
                        cx.listener(|this, _, _, cx| this.select(this.path.clone(), true, cx)),
                    )),
                )
            }
            return pane;
        }
        if let Some(p) = &self.preview {
            if p.truncated {
                pane = pane.child(alert("Preview truncated at 1 MiB."))
            }
            if p.pages() > 1 {
                let mut nav = line();
                for (id, label, next) in [
                    ("previous", "Previous", self.page.checked_sub(1)),
                    (
                        "next",
                        "Next",
                        (self.page + 1 < p.pages()).then_some(self.page + 1),
                    ),
                ] {
                    let button = control(id, label).child(label);
                    nav = nav.child(if let Some(page) = next {
                        button.on_click(cx.listener(move |this, _, _, cx| this.set_page(page, cx)))
                    } else {
                        inactive(button)
                    });
                    if id == "previous" {
                        nav = nav.child(format!("Page {} of {}", self.page + 1, p.pages()))
                    }
                }
                pane = pane.child(nav);
            }
            let page = self.page_range(p);
            let last = page.clone().next_back().map_or(0, |i| p.line(i).0);
            let gutter = console::gutter_width(last as usize);
            let rows = uniform_list(
                "preview",
                page.len(),
                cx.processor(move |this, range: std::ops::Range<usize>, w, _| {
                    let Some(preview) = this.preview.as_ref() else {
                        return Vec::new();
                    };
                    let page = this.page_range(preview);
                    this.selection.begin(
                        w,
                        gpui_pods::selection::Span::all(page.len(), |row| {
                            preview.raw_row(page.start + row)
                        }),
                    );
                    range
                        .filter_map(|row| {
                            let i = page.clone().nth(row)?;
                            let (n, text) = preview.line(i);
                            let start = preview.offset(i) - preview.offset(page.start);
                            let marks = this
                                .syntax
                                .row(start..start + text.len())
                                .map(|(range, token)| (range, yaml_token(token)));
                            let content = StyledText::new(text.to_owned()).with_highlights(marks);
                            Some(
                                console::numbered(n, gutter)
                                    .child(this.selection.row(row, content)),
                            )
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.right)
            .size_full();
            return pane.child(
                self.selection
                    .bind(
                        console::surface().id("preview-scroll"),
                        cx,
                        |this| Some(&mut this.selection),
                        Self::selected_text,
                    )
                    .flex_1()
                    .overflow_x_scroll()
                    .child(
                        div()
                            .w(px(gutter
                                + console::GAP
                                + console::PAD
                                + p.longest as f32 * 13.))
                            .min_w_full()
                            .h_full()
                            .child(rows),
                    ),
            );
        }
        let Some(folder) = self.tree.list(&self.path) else {
            return pane;
        };
        let (dirs, files, bytes) = folder.visible.summary;
        let count = folder.visible.indices.len();
        let summary = line()
            .flex_wrap()
            .when(folder.listing.partial, |d| {
                d.child(alert("Partial listing"))
            })
            .child(format!(
                "{dirs} folder{} · {files} file{} · {} in files",
                if dirs == 1 { "" } else { "s" },
                if files == 1 { "" } else { "s" },
                files::size(bytes)
            ))
            .when(count > dirs + files, |d| {
                d.child(format!("· {} other", count - dirs - files))
            });
        #[cfg(feature = "pod-files")]
        let summary = if self.source.pod().is_some() {
            summary.child(self.usage_control(cx))
        } else {
            summary
        };
        pane = pane.child(summary);
        if count == 0 {
            return pane.child(if !folder.listing.entries.is_empty() {
                "Only hidden entries."
            } else if folder.listing.partial {
                "No entries returned."
            } else {
                "Empty folder."
            });
        }
        let rows = uniform_list(
            "contents",
            count,
            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                range
                    .filter_map(|i| {
                        let f = this.tree.list(&this.path)?;
                        let e = f.listing.entries.get(*f.visible.indices.get(i)?)?;
                        let size = match e.kind.as_str() {
                            "directory" => "—".into(),
                            "regular" => files::size(e.bytes),
                            _ => e.kind.clone(),
                        };
                        let path = files::child(&this.path, &e.name)?;
                        let name = e.name.escape_debug().to_string();
                        Some(
                            control(("contents", i), name.clone())
                                .w_full()
                                .h(px(32.))
                                .rounded_none()
                                .border_0()
                                .border_b_1()
                                .border_color(rgb(LINE))
                                .child(glyph(&e.kind, false))
                                .child(div().flex_1().truncate().child(name))
                                .child(div().w(px(90.)).child(size))
                                .child(div().w(px(205.)).child(modified(e.modified)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.select(path.clone(), false, cx)
                                })),
                        )
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.right)
        .flex_1()
        .w_full();
        pane.child(
            column()
                .id("folder-scroll")
                .overflow_x_scroll()
                .flex_1()
                .child(
                    column()
                        .h_full()
                        .min_w(px(460.))
                        .child(
                            line()
                                .h(px(29.))
                                .px_2()
                                .bg(rgb(BG))
                                .text_color(rgb(MUTED))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(div().flex_1().child("Name"))
                                .child(div().w(px(90.)).child("Size"))
                                .child(div().w(px(205.)).child("Modified")),
                        )
                        .child(rows),
                ),
        )
    }
}
impl Render for Files {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = f32::from(w.viewport_size().width) - 32.;
        let root = column()
            .relative()
            .size_full()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let key = event.keystroke.key.as_str();
                if matches!(key, "pageup" | "pagedown" | "home" | "end") {
                    this.scroll(key, cx);
                    cx.stop_propagation()
                }
            }))
            .gap(px(7.))
            .child(self.tools(cx))
            .child(
                line()
                    .items_stretch()
                    .gap_0()
                    .flex_1()
                    .min_h_0()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(LINE))
                    .overflow_hidden()
                    .child(
                        column()
                            .w(px(if width < 570. {
                                width * 0.35
                            } else {
                                (width * 0.26).clamp(155., 310.)
                            }))
                            .bg(rgb(BG))
                            .border_r_1()
                            .border_color(rgb(LINE))
                            .p_1()
                            .child(self.tree(cx)),
                    )
                    .child(self.pane(cx)),
            );
        #[cfg(feature = "pod-files")]
        let root = root.children(self.menu(cx));
        root
    }
}

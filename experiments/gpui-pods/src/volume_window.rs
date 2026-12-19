//! Separate read-only browser. The explorer and its profile never render in this window.
use crate::{style::*, volume_session::Session};
use gpui::{prelude::*, *};
use gpui_pods::{
    files::{self, Preview},
    live_protocol::Payload,
    volumes::{Info, Phase, Tree},
};
use serde_json::Value;
use std::time::Duration;
use web_time::Instant;

pub struct Browser {
    focus: FocusHandle,
    info: Info,
    session: Option<Session>,
    done: async_channel::Sender<Option<Value>>,
    phase: Phase,
    generation: Option<u64>,
    deadline: Option<Instant>,
    status: Option<Task<()>>,
    timer: Option<Task<()>>,
    extension: Option<Task<()>>,
    denied: bool,
    reason: Option<String>,
    cleanup: Option<Value>,
    files: Option<Entity<Files>>,
}
impl Browser {
    pub fn new(
        info: Info,
        done: async_channel::Sender<Option<Value>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        w.set_window_title(&format!(
            "{} / {} / {} · Read-only · kubecmdr",
            info.cluster, info.namespace, info.claim
        ));
        cx.on_release(|this, cx| {
            if let Some(session) = this.session.take() {
                let done = this.done.clone();
                cx.spawn(async move |_| {
                    let _ = done.try_send(session.end().await);
                })
                .detach()
            }
        })
        .detach();
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        Self {
            focus,
            info,
            session: None,
            done,
            phase: Phase::Starting,
            generation: None,
            deadline: None,
            status: None,
            timer: None,
            extension: None,
            denied: false,
            reason: None,
            cleanup: None,
            files: None,
        }
    }
    pub fn claim(
        &mut self,
        claim: impl Future<Output = Option<Session>> + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.phase != Phase::Starting {
            return;
        }
        let done = self.done.clone();
        cx.spawn(async move |weak, cx| {
            let session = claim.await;
            let accepted = weak
                .update(cx, |this, cx| {
                    if this.phase != Phase::Starting {
                        return false;
                    }
                    if let Some(session) = session.clone() {
                        this.session = Some(session.clone());
                        this.watch(session, cx);
                        true
                    } else {
                        this.reason =
                            Some("The volume ticket expired. Open Browse Files again.".into());
                        this.end(cx);
                        false
                    }
                })
                .unwrap_or(false);
            if !accepted && let Some(session) = session {
                let _ = done.try_send(session.end().await);
            }
        })
        .detach()
    }
    fn watch(&mut self, session: Session, cx: &mut Context<Self>) {
        self.status = Some(cx.spawn(async move |weak, cx| {
            if let Ok(mut stream) = session.status() {
                let mut sequence = 0;
                while let Some(packet) = stream.next().await {
                    sequence += 1;
                    let Payload::VolumeStatus { status } = packet.payload else {
                        break;
                    };
                    if packet.sequence != sequence {
                        break;
                    }
                    if !weak
                        .update(cx, |this, cx| {
                            if *this.generation.get_or_insert(packet.generation)
                                != packet.generation
                            {
                                return false;
                            }
                            this.phase = status.phase;
                            if let Some(reason) = status.reason {
                                this.reason = Some(reason)
                            }
                            if let Some(cleanup) = status.cleanup {
                                this.cleanup = Some(cleanup)
                            }
                            if this.phase == Phase::Ready {
                                this.sync(status.remaining, cx);
                            } else {
                                this.files = None;
                                this.extension = None;
                                this.timer = None;
                            }
                            if this.phase == Phase::Ended {
                                this.end(cx);
                                return false;
                            }
                            cx.notify();
                            true
                        })
                        .unwrap_or(false)
                    {
                        break;
                    }
                }
            }
            let _ = weak.update(cx, |this, cx| {
                if this.session.is_some() {
                    this.reason
                        .get_or_insert("Volume status connection lost.".into());
                    this.end(cx)
                }
            });
        }));
    }
    fn sync(&mut self, seconds: u32, cx: &mut Context<Self>) {
        self.deadline = Some(Instant::now() + Duration::from_secs(seconds.into()));
        if seconds == 0 {
            self.files = None;
            return;
        }
        if self.files.is_none() {
            let session = self.session.clone().unwrap();
            let generation = self.generation.unwrap();
            self.files = Some(cx.new(|cx| Files::new(session, generation, cx)));
        }
        if self.timer.is_none() {
            self.timer = Some(cx.spawn(async move |weak, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    if !weak
                        .update(cx, |this, cx| {
                            let active = this.remaining() > 0;
                            if !active {
                                this.files = None;
                                this.timer = None;
                            }
                            cx.notify();
                            active
                        })
                        .unwrap_or(false)
                    {
                        break;
                    }
                }
            }));
        }
    }
    fn remaining(&self) -> u32 {
        self.deadline.map_or(0, |t| {
            t.saturating_duration_since(Instant::now())
                .as_secs_f64()
                .ceil() as u32
        })
    }
    fn extend(&mut self, cx: &mut Context<Self>) {
        if self.phase != Phase::Ready
            || self.remaining() == 0
            || !self.info.can_extend
            || self.extension.is_some()
        {
            return;
        }
        let session = self.session.clone().unwrap();
        self.denied = false;
        self.extension = Some(cx.spawn(async move |weak, cx| {
            let remaining = session.extend().await;
            let _ = weak.update(cx, |this, cx| {
                this.extension = None;
                if let Some(seconds) = remaining {
                    this.sync(seconds, cx)
                } else {
                    this.denied = true
                }
                cx.notify()
            });
        }));
        cx.notify()
    }
    fn end(&mut self, cx: &mut Context<Self>) {
        self.status = None;
        self.files = None;
        self.timer = None;
        self.extension = None;
        let Some(session) = self.session.take() else {
            self.phase = Phase::Ended;
            let _ = self.done.try_send(None);
            cx.notify();
            return;
        };
        self.phase = Phase::Ending;
        let done = self.done.clone();
        let known = self.cleanup.clone();
        cx.spawn(async move |weak, cx| {
            let cleanup = session.end().await.or(known);
            let _ = done.try_send(cleanup.clone());
            let _ = weak.update(cx, |this, cx| {
                this.phase = Phase::Ended;
                this.cleanup = cleanup;
                cx.notify()
            });
        })
        .detach();
        cx.notify()
    }
}

impl Render for Browser {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use Phase::*;
        let info = &self.info;
        let title = format!("{} / {} / {}", info.cluster, info.namespace, info.claim);
        let left = self.remaining();
        let mut header = line()
            .flex_wrap()
            .gap(px(9.))
            .px(px(18.))
            .py(px(9.))
            .border_b_1()
            .border_color(rgb(LINE))
            .child(icon("Database").text_color(rgb(ACCENT)).size(px(20.)))
            .child(
                div()
                    .flex_grow(1.)
                    .min_w_0()
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                line()
                    .bg(rgb(0xe7f7f1))
                    .text_color(rgb(0x15664f))
                    .rounded_md()
                    .py_1()
                    .px_2()
                    .child(icon("ShieldCheck").text_color(rgb(GREEN)))
                    .child("Read-only"),
            );
        if self.phase == Ready {
            header = header.child(
                line()
                    .text_color(rgb(MUTED))
                    .child(icon("Clock"))
                    .child(format!("{}:{:02} left", left / 60, left % 60)),
            );
            if info.can_extend {
                let button = control("extend", "Extend by 30 minutes").child("Extend");
                header = header.child(if left == 0 || self.extension.is_some() {
                    inactive(button)
                } else {
                    button.on_click(cx.listener(|this, _, _, cx| this.extend(cx)))
                })
            }
        }
        if !matches!(self.phase, Ending | Ended) {
            let label = if self.phase == Ready {
                "End session"
            } else {
                "Cancel"
            };
            header = header.child(
                control("end", label)
                    .child(label)
                    .on_click(cx.listener(|this, _, _, cx| this.end(cx))),
            )
        }
        let mut body = column().flex_1().p(px(16.)).gap_2();
        if self.phase == Ready {
            if left <= 120 {
                body = body.child(alert(if left == 0 {
                    "Session time elapsed. Checking status…"
                } else {
                    "Session expires soon."
                }))
            }
            if self.denied {
                body = body.child(alert(
                    "Couldn’t extend session. Check Job patch permission.",
                ))
            }
            if left > 0 {
                body = body.children(self.files.clone())
            }
        } else {
            let text = match self.phase {
                Starting if info.temporary_claim => "Preparing temporary PVC and Job…",
                Starting => "Starting temporary Job…",
                Scheduling => "Scheduling helper Pod…",
                Mounting => "Mounting volume read-only…",
                Ending => "Ending session and checking cleanup…",
                Ended => "Session ended",
                Ready => unreachable!(),
            };
            body = body
                .items_center()
                .justify_center()
                .text_color(rgb(MUTED))
                .child(
                    div()
                        .text_size(px(16.))
                        .text_color(rgb(INK))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(text),
                );
            if self.phase != Ended {
                body = body.child(
                    div()
                        .w(px(200.))
                        .h(px(4.))
                        .bg(rgb(LINE))
                        .rounded_full()
                        .child(div().h_full().bg(rgb(ACCENT)).rounded_full().w(relative(
                            match self.phase {
                                Starting => 0.25,
                                Scheduling => 0.5,
                                Mounting => 0.75,
                                _ => 1.,
                            },
                        ))),
                )
            }
            if let Some(reason) = &self.reason {
                body = body.child(alert(reason.clone()))
            }
            if self.phase == Ended {
                if self
                    .cleanup
                    .as_ref()
                    .is_some_and(|v| v["type"] == "released")
                {
                    body = body.child(if info.temporary_claim {
                        "Temporary Job and PVC cleanup complete."
                    } else {
                        "Temporary Job released."
                    })
                } else if let Some(message) = info.warning(self.cleanup.as_ref()) {
                    body = body.child(alert(message))
                } else if self.cleanup.is_none() {
                    body = body.child(alert("Cleanup could not be confirmed."))
                }
            }
        }
        column()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, w, cx| {
                let key = event.keystroke.key.as_str();
                if key == "tab" {
                    if event.keystroke.modifiers.shift {
                        w.focus_prev(cx)
                    } else {
                        w.focus_next(cx)
                    }
                } else if matches!(key, "pageup" | "pagedown" | "home" | "end")
                    && let Some(files) = &this.files
                {
                    files.update(cx, |view, cx| {
                        let top = (f32::from(-view.right.0.borrow().base_handle.offset().y)
                            / if view.preview.is_some() { 18. } else { 32. })
                            as usize;
                        let count = view.preview.as_ref().map_or_else(
                            || {
                                view.tree
                                    .list(&view.path)
                                    .map_or(0, |f| f.visible.indices.len())
                            },
                            |p| view.page_range(p).len(),
                        );
                        let step = (f32::from(w.viewport_size().height) - 200.).max(40.)
                            / if view.preview.is_some() { 18. } else { 32. };
                        let target = match key {
                            "home" => 0,
                            "end" => count,
                            "pageup" => top.saturating_sub(step as usize),
                            _ => top + step as usize,
                        };
                        view.right.scroll_to_item_strict(
                            target.min(count.saturating_sub(1)),
                            ScrollStrategy::Top,
                        );
                        cx.notify()
                    });
                } else {
                    return;
                }
                cx.stop_propagation();
            }))
            .size_full()
            .when(cfg!(target_family = "wasm"), |d| d.font_family("Inter"))
            .bg(rgb(WHITE))
            .text_color(rgb(INK))
            .text_size(px(13.))
            .line_height(px(19.))
            .child(header)
            .child(body)
    }
}
fn alert(text: impl Into<SharedString>) -> Div {
    div().text_color(rgb(0xa22d1e)).child(text.into())
}

struct Files {
    session: Session,
    generation: u64,
    tree: Tree,
    path: String,
    directory: bool,
    meta: String,
    pending: Option<Task<()>>,
    message: Option<&'static str>,
    retry: bool,
    branch: Option<Task<()>>,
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
    fn new(session: Session, generation: u64, cx: &mut Context<Self>) -> Self {
        let mut files = Self {
            session,
            generation,
            tree: Tree::default(),
            path: "/".into(),
            directory: true,
            meta: String::new(),
            pending: None,
            message: None,
            retry: false,
            branch: None,
            preview: None,
            page: 0,
            syntax: Default::default(),
            right: Default::default(),
        };
        files.select("/".into(), false, cx);
        files
    }
    fn select(&mut self, path: String, refresh: bool, cx: &mut Context<Self>) {
        self.branch = None;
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
        self.directory = entry.is_none_or(|e| e.kind == "directory");
        cx.notify();
        if refresh && let Some(e) = entry.filter(|_| !self.directory) {
            // A refresh re-reads the parent before previewing a file. Never
            // replay a preview if the entry was replaced by a link.
            let expected = e.kind.clone();
            let (parent, name) = path.rsplit_once('/').unwrap();
            let parent = if parent.is_empty() { "/" } else { parent }.to_owned();
            let name = name.to_owned();
            let session = self.session.clone();
            let generation = self.generation;
            self.pending = Some(cx.spawn(async move |weak, cx| {
                let response = session.read(generation, parent.clone(), true).await;
                let _ = weak.update(cx, |this, cx| {
                    this.pending = None;
                    if let Ok(value) = response
                        && this.tree.insert(&parent, value)
                    {
                        if this.tree.list(&parent).is_some_and(|f| {
                            f.listing
                                .entries
                                .iter()
                                .any(|e| e.name == name && e.kind == expected)
                        }) {
                            this.select(path, false, cx);
                            return;
                        }
                        this.select(parent, false, cx);
                        this.failure("filesChanged")
                    } else {
                        this.failure("")
                    }
                    cx.notify()
                });
            }));
            return;
        }
        if entry.is_some_and(|e| e.action().is_none()) {
            self.message = Some("Links and special files cannot be previewed.");
            return;
        }
        if self.directory && self.tree.list(&path).is_some() {
            if !refresh {
                return;
            }
            self.tree.invalidate(&path);
        }
        let session = self.session.clone();
        let generation = self.generation;
        let directory = self.directory;
        self.pending = Some(cx.spawn(async move |weak, cx| {
            let result = session.read(generation, path.clone(), directory).await;
            let _ = weak.update(cx, |this, cx| {
                this.pending = None;
                match result {
                    Ok(v) if directory => {
                        if !this.tree.insert(&path, v) {
                            this.failure("")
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
                            None => this.failure(""),
                            Some(p) if p.rows() == 0 => this.message = Some("Empty file."),
                            _ => this.set_page(0, cx),
                        }
                    }
                    Err(code) => this.failure(&code),
                    _ => this.failure(""),
                }
                cx.notify()
            });
        }));
    }
    fn failure(&mut self, code: &str) {
        self.retry = true;
        self.message = Some(match code {
            "filesPathDenied" | "forbidden" => "Permission denied for this path.",
            "filesTimeout" => "The file operation timed out.",
            "filesNotFound" | "filesChanged" | "filesType" => {
                "Entry unavailable or changed. Refresh the directory."
            }
            "filesBusy" => "File operations are busy. Try again.",
            _ => "Couldn’t read this path. Check access and session status.",
        });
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
        line()
            .id("file-tools")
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
        self.branch = None;
        if self.tree.list(&path).is_some() {
            self.tree.toggle(&path);
            cx.notify();
            return;
        }
        // Expand in place without replacing a preview in the other pane.
        if self.pending.is_some() || path == self.path {
            self.select(path, false, cx);
            return;
        }
        let session = self.session.clone();
        let generation = self.generation;
        self.branch = Some(cx.spawn(async move |weak, cx| {
            let result = session.read(generation, path.clone(), true).await;
            let _ = weak.update(cx, |this, cx| {
                this.branch = None;
                if !result.is_ok_and(|value| this.tree.insert(&path, value)) {
                    this.path = path;
                    this.directory = true;
                    this.preview = None;
                    this.failure("");
                }
                cx.notify()
            });
        }));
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
                            node = node.child(
                                control(
                                    ("toggle", i),
                                    format!("{} {name}", if open { "Collapse" } else { "Expand" }),
                                )
                                .border_0()
                                .bg(rgba(0))
                                .px_0()
                                .h(px(24.))
                                .w(px(20.))
                                .child(icon(if open { "ChevronDown" } else { "ChevronRight" }))
                                .on_click(cx.listener(
                                    move |this, _, _, cx| this.toggle(target.clone(), cx),
                                )),
                            )
                        } else {
                            node = node.child(div().w(px(20.)).flex_shrink_0())
                        }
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
                            ),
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
        self.page = page.min(p.pages().saturating_sub(1));
        self.right = Default::default();
        if self.path.rsplit_once('.').is_some_and(|(_, ext)| {
            ext.eq_ignore_ascii_case("yaml") || ext.eq_ignore_ascii_case("yml")
        }) {
            self.syntax = gpui_pods::inspection::Syntax::new(p.page_text(self.page));
        }
        cx.notify()
    }
    fn pane(&self, cx: &mut Context<Self>) -> Div {
        let mut pane = column().flex_1().p_2().gap_2();
        if !self.directory {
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
            return pane.child("Loading…");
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
            let rows = uniform_list(
                "preview",
                self.page_range(p).len(),
                cx.processor(|this, range: std::ops::Range<usize>, _, _| {
                    range
                        .filter_map(|i| {
                            let p = this.preview.as_ref()?;
                            let range = this.page_range(p);
                            let i = range.clone().nth(i)?;
                            let (n, text) = p.line(i);
                            let start = p.offset(i) - p.offset(range.start);
                            let marks = this
                                .syntax
                                .row(start..start + text.len())
                                .map(|(range, token)| (range, yaml_token(token)));
                            let content = StyledText::new(text.to_owned()).with_highlights(marks);
                            Some(
                                line()
                                    .h(px(18.))
                                    .text_size(px(12.))
                                    .whitespace_nowrap()
                                    .child(
                                        div()
                                            .w(px(54.))
                                            .text_color(rgb(MUTED))
                                            .child(n.to_string()),
                                    )
                                    .child(content),
                            )
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.right)
            .size_full();
            return pane.child(
                column()
                    .id("preview-scroll")
                    .flex_1()
                    .overflow_x_scroll()
                    .child(
                        div()
                            .w(px(72. + p.longest as f32 * 13.))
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
        pane = pane.child(
            line()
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
                }),
        );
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
        column()
            .size_full()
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
            )
    }
}

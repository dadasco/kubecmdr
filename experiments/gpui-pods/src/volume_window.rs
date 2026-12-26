//! Separate read-only browser. The explorer and its profile never render in this window.
use crate::{
    file_browser::{Files, Source},
    style::*,
    volume_session::Session,
};
use gpui::{prelude::*, *};
use gpui_pods::{
    live_protocol::Payload,
    volumes::{Info, Phase},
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
        #[cfg(target_family = "wasm")]
        {
            let window = w.window_handle().downcast::<Self>().expect("volume window");
            let mut app = cx.to_async();
            crate::adapter::observe_copy(move || {
                window
                    .update(&mut app, |this, w, cx| {
                        this.files.as_ref()?.read(cx).selected_text(w)
                    })
                    .ok()
                    .flatten()
            });
        }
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
            self.files = Some(cx.new(|cx| Files::new(Source::Volume(session), generation, cx)));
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
    fn render(&mut self, _w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(target_family = "wasm")]
        crate::web_focus::after_render(_w, cx);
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
                    files.update(cx, |view, cx| view.scroll(key, cx));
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

//! An inspector owns exactly one log subscription. Changing tabs drops the stream.
use super::*;
use gpui_pods::pod_logs::Tail;

pub(super) struct Logs {
    request: Option<Request>,
    container: String,
    previous: bool,
    following: bool,
    failed: bool,
    wrap: bool,
    menu: bool,
    tail: Tail,
    search: Entity<Field>,
    scroll: UniformListScrollHandle,
}
impl Logs {
    fn show_tail(&self) {
        if let Some(last) = self.tail.len().checked_sub(1) {
            self.scroll.scroll_to_item(last, ScrollStrategy::Nearest);
        }
    }
    pub(super) fn resize(&mut self, width: f32) {
        if self
            .tail
            .wrap(self.wrap.then_some(((width - 32.) / 9.).max(12.) as usize))
        {
            self.show_tail()
        }
    }
}
fn toggle(id: &'static str, active: bool) -> Stateful<Div> {
    control(id, id)
        .child(id)
        .flex_shrink_0()
        .when(active, |el| el.bg(rgb(TINT)).text_color(rgb(ACCENT)))
}

impl Explorer {
    fn logs_mut(&mut self) -> Option<&mut Logs> {
        self.state.panel.as_mut()?.logs.as_mut()
    }
    pub(super) fn open_logs(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.state.panel.as_mut() else {
            return;
        };
        if p.tab != "Logs" || p.logs.is_some() {
            return;
        }
        let Some((container, previous)) = p
            .target
            .clone()
            .or_else(|| p.data.containers().next().map(|n| (n.to_owned(), false)))
        else {
            return;
        };
        let search = cx.new(|cx| Field::new("Filter logs", false, cx));
        cx.observe(&search, |this, field, cx| {
            if let Some(logs) = this.logs_mut()
                && logs.search == field
            {
                logs.tail.filter(&field.read(cx).text);
                logs.show_tail();
                cx.notify()
            }
        })
        .detach();
        p.logs = Some(Logs {
            request: None,
            container,
            previous,
            following: false,
            wrap: true,
            menu: false,
            failed: false,
            tail: Tail::default(),
            search,
            scroll: UniformListScrollHandle::new(),
        });
        self.stream_logs(false, cx);
    }
    pub(super) fn resume_logs(&mut self, cx: &mut Context<Self>) {
        if let Some(logs) = self.logs_mut()
            && logs.request.is_some()
        {
            let follow = logs.following;
            self.stream_logs(follow, cx)
        }
    }
    pub(super) fn stream_logs(&mut self, follow: bool, cx: &mut Context<Self>) {
        let (Some(panel), Some(host)) = (self.state.panel.as_mut(), self.state.host.clone()) else {
            return;
        };
        let Some(logs) = panel.logs.as_mut() else {
            return;
        };
        let Some(request) = panel.data.logs(&logs.container, follow, logs.previous) else {
            return;
        };
        logs.request = None;
        logs.tail = Tail::default();
        logs.tail.filter(&logs.search.read(cx).text);
        logs.menu = false;
        logs.following = follow;
        logs.failed = false;
        let token = Rc::new(());
        let expected = token.clone();
        let generation = self.state.generation;
        let task = cx.spawn(async move |weak, cx| {
            let mut ended = false;
            if let Ok(mut stream) = host.stream(request) {
                let mut sequence = 0;
                while let Some(packet) = stream.next().await {
                    if packet.generation != generation || packet.sequence != sequence + 1 {
                        break;
                    }
                    sequence = packet.sequence;
                    match packet.payload {
                        Payload::End => {
                            ended = true;
                            break;
                        }
                        Payload::Log { chunk } => {
                            if !weak
                                .update(cx, |this, cx| {
                                    let Some(logs) = this.active_logs(&expected, generation) else {
                                        return false;
                                    };
                                    logs.tail.append(&chunk);
                                    logs.show_tail();
                                    cx.notify();
                                    true
                                })
                                .unwrap_or(false)
                            {
                                return;
                            }
                        }
                        _ => break,
                    }
                }
            }
            let _ = weak.update(cx, |this, cx| {
                if let Some(logs) = this.active_logs(&expected, generation) {
                    logs.request = None;
                    logs.following = false;
                    logs.failed = !ended;
                    cx.notify()
                }
            });
        });
        logs.request = Some(Request { token, _task: task });
        cx.notify()
    }
    fn active_logs(&mut self, token: &Rc<()>, generation: u64) -> Option<&mut Logs> {
        let p = self.state.panel.as_mut()?;
        if self.state.generation != generation
            || !p
                .data
                .matches(&self.inv, self.state.connection.as_deref()?, generation)
        {
            return None;
        }
        p.logs.as_mut().filter(|l| {
            l.request
                .as_ref()
                .is_some_and(|r| Rc::ptr_eq(&r.token, token))
        })
    }
    fn instance(&mut self, previous: bool, cx: &mut Context<Self>) {
        if let Some(logs) = self.logs_mut()
            && logs.previous != previous
        {
            logs.search.update(cx, |field, cx| field.clear(cx));
            logs.previous = previous;
            self.stream_logs(false, cx)
        }
    }
    pub(super) fn log_view(
        &self,
        p: &Panel,
        logs: &Logs,
        width: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut tools = line()
            .id("log-controls")
            .overflow_x_scroll()
            .px_3()
            .py_1()
            .child(
                control("container", "Select container")
                    .flex_shrink_0()
                    .child(logs.container.clone())
                    .child(icon("ChevronDown"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(logs) = this.logs_mut() {
                            logs.menu = !logs.menu;
                            cx.notify()
                        }
                    })),
            )
            .child(
                toggle("Current", !logs.previous)
                    .on_click(cx.listener(|this, _, _, cx| this.instance(false, cx))),
            )
            .child(
                toggle("Previous instance", logs.previous)
                    .on_click(cx.listener(|this, _, _, cx| this.instance(true, cx))),
            );
        if logs.previous {
            tools = tools.child(div().px_2().text_color(rgb(MUTED)).child("Follow"))
        } else {
            tools = tools.child(
                toggle(
                    if logs.following { "Stop" } else { "Follow" },
                    logs.following,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(logs) = this.logs_mut() {
                        if logs.following {
                            logs.request = None;
                            logs.following = false;
                            cx.notify()
                        } else {
                            this.stream_logs(true, cx)
                        }
                    }
                })),
            )
        }
        tools = tools
            .child(
                toggle("Wrap lines", logs.wrap).on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(logs) = this.logs_mut() {
                        logs.wrap = !logs.wrap;
                        logs.resize(width);
                        logs.show_tail();
                        cx.notify()
                    }
                })),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(MUTED))
                    .whitespace_nowrap()
                    .child("Starts with the last 200 lines"),
            );
        let mut body = column().relative().flex_1().child(tools).child(
            line()
                .px_3()
                .pb_1()
                .child(div().flex_1().max_w(px(360.)).child(logs.search.clone()))
                .child(
                    button("Copy matching log lines", "Copy")
                        .child("Copy lines")
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(logs) = this.logs_mut() {
                                let text = logs.tail.text();
                                if !text.is_empty() {
                                    cx.write_to_clipboard(ClipboardItem::new_string(text))
                                }
                            }
                        })),
                ),
        );
        if logs.failed {
            body = body.child(
                line()
                    .text_color(rgb(ACCENT))
                    .px_3()
                    .child("Log stream interrupted. Check access and refresh."),
            )
        }
        if logs.tail.is_empty() {
            let msg = if !logs.search.read(cx).text.is_empty() {
                "No matching lines."
            } else if logs.request.is_some() {
                "Waiting for logs…"
            } else {
                "No log output."
            };
            body = body.child(div().px_3().text_color(rgb(MUTED)).child(msg));
        } else {
            let list = uniform_list(
                "log-lines",
                logs.tail.len(),
                cx.processor(|this, range: std::ops::Range<usize>, _, _| {
                    let logs = this.state.panel.as_ref().and_then(|p| p.logs.as_ref());
                    range
                        .map(|pos| {
                            let value = logs.and_then(|l| l.tail.row(pos)).unwrap_or_default();
                            div().h(px(20.)).whitespace_nowrap().child(value.to_owned())
                        })
                        .collect()
                }),
            )
            .track_scroll(&logs.scroll)
            .size_full();
            let content_width = if logs.wrap {
                width
            } else {
                (logs.tail.longest() as f32 * 12. + 24.).max(width)
            };
            body = body.child(
                column()
                    .id("log-scroll")
                    .overflow_x_scroll()
                    .flex_1()
                    .child(div().pl_3().h_full().w(px(content_width)).child(list)),
            )
        }
        if logs.menu {
            let mut options = column()
                .id("log-containers")
                .absolute()
                .top(px(34.))
                .left(px(12.))
                .min_w(px(180.))
                .max_h(px(150.))
                .bg(rgb(WHITE))
                .shadow_lg()
                .rounded_md()
                .border_1()
                .border_color(rgb(LINE))
                .p_1()
                .overflow_y_scroll()
                .occlude()
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    if let Some(logs) = this.logs_mut() {
                        logs.menu = false;
                        cx.notify()
                    }
                }));
            for (i, name) in p.data.containers().enumerate() {
                let name = name.to_string();
                options = options.child(
                    control(("log-container", i), name.clone())
                        .border_0()
                        .flex_shrink_0()
                        .child(name.clone())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(logs) = this.logs_mut() {
                                logs.container = name.clone();
                                logs.search.update(cx, |field, cx| field.clear(cx));
                                this.stream_logs(false, cx)
                            }
                        })),
                );
            }
            body = body.child(options)
        }
        body
    }
}

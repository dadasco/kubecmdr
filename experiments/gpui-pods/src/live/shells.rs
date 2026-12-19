//! Connection-scoped Pod terminals. Watches and navigation may outlive individual tabs.
use super::*;
use gpui_pods::{
    pod_containers::{Container, items},
    terminal::{Phase, Terminal},
};
#[path = "terminal_view.rs"]
mod view;

#[derive(Default)]
pub(crate) struct Dock {
    tabs: Vec<Entity<Tab>>,
    active: usize,
    serial: usize,
    collapsed: bool,
    maximized: bool,
    height: Option<f32>,
    drag: Option<f32>,
}

struct Tab {
    id: usize,
    label: String,
    location: String,
    host: Host,
    term: Terminal,
    focus: FocusHandle,
    reader: Option<Task<()>>,
    writer: Option<Task<()>>,
    bounds: Bounds<Pixels>,
    selection: Option<(usize, usize)>,
    marked: String,
}

impl Tab {
    fn start(
        host: Host,
        cmd: Value,
        id: usize,
        label: String,
        location: String,
        cx: &mut Context<Self>,
    ) -> Self {
        let view = &cmd["object"]["view"];
        let term = Terminal::new(
            view["connection"].as_str().unwrap().into(),
            view["generation"].as_u64().unwrap(),
        );
        let source = host.clone();
        let reader = cx.spawn(async move |weak, cx| {
            let mut stream = match source.open_shell(cmd).await {
                Ok(stream) => stream,
                Err(code) => {
                    let _ = weak.update(cx, |tab, cx| {
                        tab.term.fail(&code);
                        cx.notify()
                    });
                    return;
                }
            };
            let mut burst = 0;
            loop {
                let frame = stream.read().await;
                let keep = weak
                    .update(cx, |tab, cx| {
                        match frame {
                            Ok(v) => tab.term.accept(v),
                            Err(code) => tab.term.fail(&code),
                        }
                        tab.selection = None;
                        tab.flush(cx);
                        cx.notify();
                        tab.term.open()
                    })
                    .unwrap_or(false);
                if !keep {
                    return;
                }
                burst += 1;
                if burst == 8 {
                    cx.background_executor()
                        .timer(Duration::from_millis(1))
                        .await;
                    burst = 0;
                }
            }
        });
        Self {
            id,
            label,
            location,
            host,
            term,
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
            reader: Some(reader),
            writer: None,
            bounds: Default::default(),
            selection: None,
            marked: String::new(),
        }
    }
    fn flush(&mut self, cx: &mut Context<Self>) {
        let Some(cmd) = self.term.next_control() else {
            return;
        };
        let host = self.host.clone();
        self.writer = Some(cx.spawn(async move |weak, cx| {
            let mut next = Some(cmd);
            while let Some(cmd) = next {
                let timer = cx.background_executor().timer(Duration::from_secs(30));
                let reply = bounded(&host, cmd, timer).await;
                next = weak
                    .update(cx, |tab, cx| {
                        tab.term.ack(reply);
                        if !tab.term.open() {
                            tab.reader = None;
                            cx.notify()
                        }
                        tab.term.next_control()
                    })
                    .ok()
                    .flatten();
            }
        }));
    }
    fn close(&mut self, cx: &mut Context<Self>) {
        self.reader = None;
        self.writer = None;
        if let Some(cmd) = self.term.close() {
            let host = self.host.clone();
            cx.spawn(async move |_, cx| {
                let deadline = cx.background_executor().timer(Duration::from_secs(5));
                let _ = bounded(&host, cmd, deadline).await;
            })
            .detach()
        }
    }
}

impl Explorer {
    pub(in crate::workspace) fn terminal_focused(&self, w: &Window, cx: &App) -> bool {
        let d = &self.state.shells;
        !d.collapsed
            && d.tabs
                .get(d.active)
                .is_some_and(|tab| tab.read(cx).focus.is_focused(w))
    }

    pub(in crate::workspace) fn dock_maximized(&self) -> bool {
        self.state.shells.maximized
    }

    pub(in crate::workspace) fn finish_dock_drag(&mut self) {
        self.state.shells.drag = None;
    }

    pub(super) fn shell_available(
        &self,
        panel: &Panel,
        c: &Container<'_>,
        cx: &App,
    ) -> Option<&'static str> {
        let state = &c.status["state"];
        if !self.current_target(&panel.data) || panel.details.is_some() || panel.data.details.failed
        {
            return Some("Refresh the Pod before opening a shell.");
        }
        if c.name.is_empty()
            || !state["running"].is_object()
            || !state["waiting"].is_null()
            || !state["terminated"].is_null()
        {
            return Some("The container must be running to start a shell.");
        }
        if cfg!(target_family = "wasm")
            && self
                .state
                .shells
                .tabs
                .iter()
                .filter(|t| t.read(cx).term.open())
                .count()
                >= 2
        {
            return Some("Local browser limit reached. Close an active shell first.");
        }
        None
    }
    pub(super) fn launch_shell(
        &mut self,
        expected: &Value,
        container: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(host) = self.state.host.clone().filter(Host::shells) else {
            return;
        };
        let Some(panel) = self.state.panel.as_ref() else {
            return;
        };
        if panel.tab != "Containers"
            || !self.inv.kind.as_ref().is_some_and(Kind::pods)
            || !panel.opened.has(container)
        {
            return;
        }
        let Some(data) = panel.data.details.value.as_ref() else {
            return;
        };
        let Some(c) = items(&data.object)
            .into_iter()
            .find(|c| c.name == container)
        else {
            return;
        };
        if self.shell_available(panel, &c, cx).is_some() {
            return;
        }
        let target = panel.data.command(Read::Details)["object"].take();
        if target != *expected {
            return;
        }
        let name = target["name"].as_str().unwrap_or_default();
        let ns = target["namespace"].as_str().unwrap_or_default();
        let location = format!(
            "{}    ·    {ns}    ·    {name}    ·    {container}",
            self.write_cluster()
        );
        let dock = &mut self.state.shells;
        dock.serial += 1;
        let id = dock.serial;
        let label = format!("{container}  #{id}");
        let command = json!({"type":"podShell","object":target,"container":container});
        let tab = cx.new(|cx| Tab::start(host, command, id, label, location, cx));
        let mut was_open = true;
        cx.observe(&tab, move |_, tab, cx| {
            let open = tab.read(cx).term.open();
            if was_open != open {
                was_open = open;
                cx.notify()
            }
        })
        .detach();
        dock.active = dock.tabs.len();
        dock.collapsed = false;
        w.focus(&tab.read(cx).focus.clone(), cx);
        dock.tabs.push(tab);
        cx.notify()
    }
    pub(in crate::workspace::connected) fn close_shells(&mut self, cx: &mut Context<Self>) {
        for tab in std::mem::take(&mut self.state.shells).tabs {
            tab.update(cx, |t, cx| t.close(cx));
        }
    }
    fn shell_tab(&mut self, id: usize, close: bool, w: &mut Window, cx: &mut Context<Self>) {
        let d = &mut self.state.shells;
        let Some(i) = d.tabs.iter().position(|t| t.read(cx).id == id) else {
            return;
        };
        if close {
            d.tabs.remove(i).update(cx, |t, cx| t.close(cx));
            if d.tabs.is_empty() {
                *d = Default::default();
                w.focus(&self.focus, cx);
                cx.notify();
                return;
            }
            if i < d.active {
                d.active -= 1
            }
            d.active = d.active.min(d.tabs.len() - 1)
        } else {
            d.active = i;
            d.collapsed = false
        }
        // Never redirect typing to a different shell after a close.
        if close {
            w.focus(&self.focus, cx)
        } else if !d.collapsed {
            w.focus(&d.tabs[d.active].read(cx).focus.clone(), cx)
        }
        cx.notify()
    }
    pub(in crate::workspace) fn drag_dock(
        &mut self,
        event: &MouseMoveEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let d = &mut self.state.shells;
        if event.pressed_button != Some(MouseButton::Left) {
            d.drag = None
        }
        if let Some(offset) = d.drag {
            let height = f32::from(w.viewport_size().height);
            d.height =
                Some((offset - f32::from(event.position.y)).clamp(148., (height - 235.).max(148.)));
            cx.notify()
        }
    }
    pub(in crate::workspace) fn render_dock(
        &mut self,
        _w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let d = &mut self.state.shells;
        let tab = d.tabs.get(d.active)?.clone();
        let max = (self.height - 235.).max(148.);
        let height = if d.collapsed {
            38.
        } else if d.maximized {
            self.height
        } else {
            d.height.unwrap_or(260.).clamp(148., max)
        };
        self.height = (self.height - height).max(0.);
        let mut tabs = line()
            .id("shell-tabs")
            .flex_1()
            .min_w_0()
            .overflow_x_scroll();
        for (i, t) in d.tabs.iter().enumerate() {
            let t = t.read(cx);
            let id = t.id;
            tabs = tabs.child(
                line()
                    .gap_0()
                    .rounded_md()
                    .when(i == d.active, |el| el.bg(rgb(RAISED)))
                    .child(
                        control(("shell-tab", id), t.label.clone())
                            .border_0()
                            .bg(transparent_black())
                            .text_color(rgb(if i == d.active { PEACH } else { LIGHT }))
                            .child(t.label.clone())
                            .hover(|el| el.bg(rgb(RAISED)))
                            .on_click(
                                cx.listener(move |this, _, w, cx| this.shell_tab(id, false, w, cx)),
                            ),
                    )
                    .child(
                        control(("close-shell", id), format!("Close {}", t.label))
                            .border_0()
                            .bg(transparent_black())
                            .text_color(rgb(LIGHT))
                            .child("×")
                            .hover(|el| el.bg(rgb(ACCENT)))
                            .on_click(
                                cx.listener(move |this, _, w, cx| this.shell_tab(id, true, w, cx)),
                            ),
                    ),
            );
        }
        let mut bar = line()
            .px_2()
            .h(px(36.))
            .child(div().text_color(rgb(PEACH)).child("Pod shells"))
            .child(tabs);
        for (label, expand) in [
            (if d.maximized { "Restore" } else { "Maximize" }, true),
            (if d.collapsed { "Expand" } else { "Collapse" }, false),
        ] {
            bar = bar.child(
                control(("shell-layout", usize::from(expand)), label)
                    .text_size(px(12.))
                    .bg(rgb(RAISED))
                    .text_color(rgb(LIGHT))
                    .border_0()
                    .hover(|el| el.bg(rgb(ACCENT)))
                    .child(label)
                    .on_click(cx.listener(move |this, _, w, cx| {
                        let d = &mut this.state.shells;
                        if expand {
                            d.maximized = !d.maximized;
                            d.collapsed = false
                        } else {
                            d.collapsed = !d.collapsed;
                            d.maximized = false
                        }
                        if d.collapsed {
                            w.focus(&this.focus, cx)
                        } else if let Some(t) = d.tabs.get(d.active) {
                            w.focus(&t.read(cx).focus.clone(), cx)
                        }
                        cx.notify()
                    })),
            )
        }
        Some(
            column()
                .bg(rgb(CHROME))
                .text_color(rgb(LIGHT))
                .flex_shrink_0()
                .h(px(height))
                .overflow_hidden()
                .when(d.maximized, |el| el.w_full())
                .when(!d.collapsed && !d.maximized, |el| {
                    el.child(
                        div()
                            .id("shell-resize")
                            .focusable()
                            .tab_index(0)
                            .aria_label("Resize Pod shells")
                            .h(px(4.))
                            .flex_shrink_0()
                            .cursor_row_resize()
                            .bg(rgb(RAISED))
                            .hover(|el| el.bg(rgb(PEACH)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, event: &MouseDownEvent, _, _| {
                                    this.state.shells.drag =
                                        Some(height + f32::from(event.position.y))
                                }),
                            )
                            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                                let delta = match e.keystroke.key.as_str() {
                                    "up" => 16.,
                                    "down" => -16.,
                                    _ => return,
                                };
                                this.state.shells.height = Some((height + delta).clamp(148., max));
                                cx.stop_propagation();
                                cx.notify()
                            })),
                    )
                })
                .child(bar)
                .when(!d.collapsed, |el| el.child(tab)),
        )
    }
}

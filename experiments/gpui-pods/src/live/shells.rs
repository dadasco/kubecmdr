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
    scroll: ScrollHandle,
    collapsed: bool,
    maximized: bool,
    height: Option<f32>,
    drag: Option<f32>,
}

struct Target {
    cluster: String,
    namespace: String,
    pod: String,
    container: String,
    number: usize,
}

impl Target {
    fn label(&self) -> String {
        let mut label = format!("{} / {}", self.pod, self.container);
        if self.number > 1 {
            label.push_str(&format!(" ({})", self.number));
        }
        label
    }
}

struct Tab {
    id: usize,
    label: String,
    target: Target,
    host: Host,
    term: Terminal,
    focus: FocusHandle,
    tab_focus: FocusHandle,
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
        target: Target,
        w: &mut Window,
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
        let focus = cx.focus_handle().tab_index(0).tab_stop(true);
        cx.on_focus(&focus, w, |this, w, cx| {
            this.focus_changed(w.is_window_active(), cx)
        })
        .detach();
        cx.on_blur(&focus, w, |this, _, cx| this.focus_changed(false, cx))
            .detach();
        cx.observe_window_activation(w, |this, w, cx| {
            this.focus_changed(w.is_window_active() && this.focus.is_focused(w), cx);
        })
        .detach();
        Self {
            id,
            label: target.label(),
            target,
            host,
            term,
            focus,
            tab_focus: cx.focus_handle().tab_index(0),
            reader: Some(reader),
            writer: None,
            bounds: Default::default(),
            selection: None,
            marked: String::new(),
        }
    }
    fn focus_changed(&mut self, focused: bool, cx: &mut Context<Self>) {
        self.term.set_focused(focused);
        self.flush(cx);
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
        let mut destination = Target {
            cluster: self.write_cluster(),
            namespace: ns.to_owned(),
            pod: name.to_owned(),
            container: container.to_owned(),
            number: 1,
        };
        let dock = &mut self.state.shells;
        let taken = dock
            .tabs
            .iter()
            .filter_map(|tab| {
                let other = &tab.read(cx).target;
                (other.namespace == ns && other.pod == name && other.container == container)
                    .then_some(other.number)
            })
            .collect::<std::collections::HashSet<_>>();
        while taken.contains(&destination.number) {
            destination.number += 1;
        }
        dock.serial += 1;
        let id = dock.serial;
        let command = json!({"type":"podShell","object":target,"container":container});
        let tab = cx.new(|cx| Tab::start(host, command, id, destination, w, cx));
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
        dock.scroll.scroll_to_item(dock.active);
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
        d.scroll.scroll_to_item(d.active);
        // Keep typing out of the remaining terminal until the user activates it.
        if close {
            w.focus(&d.tabs[d.active].read(cx).tab_focus.clone(), cx)
        } else if !d.collapsed {
            w.focus(&d.tabs[d.active].read(cx).focus.clone(), cx)
        }
        cx.notify()
    }
    fn tab_key(&mut self, id: usize, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let dock = &self.state.shells;
        let Some(i) = dock.tabs.iter().position(|tab| tab.read(cx).id == id) else {
            return;
        };
        let count = dock.tabs.len();
        let next = match e.keystroke.key.as_str() {
            "left" => (i + count - 1) % count,
            "right" => (i + 1) % count,
            "home" => 0,
            "end" => count - 1,
            "delete" => {
                self.shell_tab(id, true, w, cx);
                cx.stop_propagation();
                return;
            }
            _ => return,
        };
        dock.scroll.scroll_to_item(next);
        w.focus(&dock.tabs[next].read(cx).tab_focus.clone(), cx);
        cx.stop_propagation();
        cx.notify();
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
            d.height = Some(
                (offset - f32::from(event.position.y))
                    .round()
                    .clamp(140., max_height(height)),
            );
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
        let max = max_height(self.height);
        let height = if d.collapsed {
            47.
        } else if d.maximized {
            (self.height - crate::HEADER_HEIGHT).max(0.)
        } else {
            d.height
                .unwrap_or(((self.height - crate::HEADER_HEIGHT) * 0.35).round())
                .clamp(140., max)
        };
        if !d.maximized {
            self.height = (self.height - height).max(0.);
        }
        let mut tabs = line()
            .id("shell-tabs")
            .role(accesskit::Role::TabList)
            .aria_label("Pod shells")
            .gap(px(4.))
            .p(px(2.))
            .flex_1()
            .min_w_0()
            .overflow_x_scroll()
            .track_scroll(&d.scroll);
        for (i, t) in d.tabs.iter().enumerate() {
            let t = t.read(cx);
            let id = t.id;
            let selected = i == d.active;
            let title = format!("{} / {}", t.target.namespace, t.label);
            let close = format!("Close {}", t.label);
            let ink = if selected { ACCENT } else { INK };
            tabs = tabs.child(
                line()
                    .gap_0()
                    .max_w(px((self.width - 130.).clamp(90., 440.)))
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(if selected { 0xe4a178 } else { LINE }))
                    .when(selected, |el| el.bg(rgb(TINT)))
                    .child(
                        control(("shell-tab", id), t.label.clone())
                            .track_focus(&t.tab_focus.clone().tab_stop(selected))
                            .focus_visible(|el| el.bg(rgb(PEACH)))
                            .role(accesskit::Role::Tab)
                            .aria_selected(selected)
                            .border_0()
                            .bg(transparent_black())
                            .text_color(rgb(ink))
                            .flex_shrink(1.)
                            .min_w_0()
                            .child(div().truncate().child(t.label.clone()))
                            .tooltip(move |_, cx| cx.new(|_| Tip(title.clone())).into())
                            .on_key_down(
                                cx.listener(move |this, e, w, cx| this.tab_key(id, e, w, cx)),
                            )
                            .on_click(
                                cx.listener(move |this, _, w, cx| this.shell_tab(id, false, w, cx)),
                            ),
                    )
                    .child(
                        control(("close-shell", id), close.clone())
                            .tab_stop(selected)
                            .border_0()
                            .px(px(5.))
                            .focus_visible(|el| el.bg(rgb(PEACH)))
                            .bg(transparent_black())
                            .child(icon("X").text_color(rgb(ink)))
                            .tooltip(move |_, cx| cx.new(|_| Tip(close.clone())).into())
                            .on_click(
                                cx.listener(move |this, _, w, cx| this.shell_tab(id, true, w, cx)),
                            ),
                    ),
            );
        }
        let mut bar = line()
            .px_3()
            .py(px(3.))
            .gap(px(4.))
            .border_b_1()
            .border_color(rgb(LINE))
            .child(tabs);
        for (label, symbol, expand) in [
            if d.maximized {
                ("Restore Pod shells size", "Minimize2", true)
            } else {
                ("Maximize Pod shells", "Maximize2", true)
            },
            if d.collapsed {
                ("Expand Pod shells", "ChevronUp", false)
            } else {
                ("Collapse Pod shells", "ChevronDown", false)
            },
        ] {
            if expand && d.collapsed {
                continue;
            }
            bar = bar.child(
                control(("shell-layout", usize::from(expand)), label)
                    .px(px(5.))
                    .border_0()
                    .bg(transparent_black())
                    .when(d.collapsed, |el| {
                        let n = d.tabs.len();
                        el.child(format!("{n} shell{}", if n == 1 { "" } else { "s" }))
                    })
                    .focus_visible(|el| el.bg(rgb(PEACH)))
                    .child(icon(symbol).text_color(rgb(INK)))
                    .tooltip(move |_, cx| cx.new(|_| Tip(label.into())).into())
                    .on_click(cx.listener(move |this, _, w, cx| {
                        let d = &mut this.state.shells;
                        if expand {
                            d.maximized = !d.maximized;
                        } else {
                            d.collapsed = !d.collapsed;
                            d.maximized = false;
                        }
                        if let Some(t) = d.tabs.get(d.active) {
                            let tab = t.read(cx);
                            let focus = if d.collapsed {
                                tab.tab_focus.clone()
                            } else {
                                tab.focus.clone()
                            };
                            w.focus(&focus, cx)
                        }
                        cx.notify()
                    })),
            );
        }
        Some(
            column()
                .bg(rgb(BG))
                .text_color(rgb(INK))
                .border_t_1()
                .border_color(rgb(BORDER))
                .when(!d.maximized, |el| el.flex_shrink_0().h(px(height)))
                .overflow_hidden()
                .when(d.maximized, |el| el.w_full().flex_1().min_h_0())
                .when(d.maximized || d.collapsed, |el| el.pt(px(5.)))
                .when(!d.collapsed && !d.maximized, |el| {
                    el.child(
                        line()
                            .id("shell-resize")
                            .focusable()
                            .tab_index(0)
                            .aria_label("Resize Pod shells")
                            .h(px(5.))
                            .justify_center()
                            .cursor_row_resize()
                            .hover(|el| el.bg(rgb(TINT)))
                            .focus_visible(|el| el.bg(rgb(PEACH)))
                            .child(div().w(px(34.)).h(px(3.)).bg(rgb(BORDER)).rounded_md())
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, event: &MouseDownEvent, _, _| {
                                    this.state.shells.drag =
                                        Some(height + f32::from(event.position.y))
                                }),
                            )
                            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                                let target = match e.keystroke.key.as_str() {
                                    "up" => height + 16.,
                                    "down" => height - 16.,
                                    "home" => 140.,
                                    "end" => max,
                                    _ => return,
                                };
                                this.state.shells.height = Some(target.clamp(140., max));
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

fn max_height(height: f32) -> f32 {
    (height - crate::HEADER_HEIGHT - 380.).max(140.)
}

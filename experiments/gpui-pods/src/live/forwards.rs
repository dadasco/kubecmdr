//! Connection-scoped listener management. Only one mutation runs at a time.
use super::*;
use gpui_pods::{
    forwarding::{Forward, Scheme, Snapshot, Status, Target},
    inventory::Entry,
};

#[derive(Default)]
pub(in crate::workspace::connected) struct Manager {
    snapshot: Snapshot,
    alert_scroll: ScrollHandle,
    dialog: Option<Dialog>,
    notice: &'static str,
    busy: bool,
    stale: bool,
    poll: Option<Task<()>>,
    operation: Option<Task<()>>,
    dismissed: std::collections::HashSet<String>,
}
struct AlertFocus {
    handle: FocusHandle,
    revealed: Option<(usize, f32, f32)>,
}
enum Dialog {
    List,
    Port {
        slot: usize,
        dest: Target,
        input: Entity<Field>,
        scheme: Scheme,
        auto: bool,
    },
}
struct Port<'a> {
    port: u16,
    label: &'a str,
    target: Option<&'a str>,
}
fn ports(e: &Entry) -> impl Iterator<Item = Port<'_>> {
    let pods = e
        .row
        .pod
        .iter()
        .flat_map(|p| p.tcp.iter())
        .zip(e.ports.split(", "))
        .map(|(&port, label)| Port {
            port,
            label,
            target: None,
        });
    let services = e
        .row
        .service
        .iter()
        .flat_map(|s| s.port_entries.iter())
        .map(|p| Port {
            port: if p.protocol == "TCP" { p.port } else { 0 },
            label: &p.label,
            target: p.target.as_deref(),
        });
    pods.chain(services)
}
fn error(code: &str) -> &'static str {
    match code {
        "forwardBind" => "Local port unavailable. Choose a different port or use auto-assign.",
        "forwardDuplicate" => "A forward already exists for this port.",
        "forwardTarget" | "notFound" => {
            "Target unavailable. Refresh the resource and check the declared port."
        }
        "forwardUnsupported" => "Port forwarding is unavailable on this host.",
        "forbidden" | "unauthorized" => "Access denied. Check Pod and port-forward permissions.",
        "forwardUpgrade" | "forwardSetup" => {
            "Unable to connect to the target Pod. Check port-forward support."
        }
        _ => "Outcome unconfirmed. Check Port Forwards before trying again.",
    }
}
impl Explorer {
    pub(crate) fn can_forward_ports(&self, e: &Entry) -> bool {
        self.state.catalog.forwards
            && self.inv.kind.as_ref().is_some_and(|k| {
                k.pods() || (k.core("Service") && k.plural == "services" && k.namespaced)
            })
            && ports(e).any(|p| p.port > 0)
    }
    fn destination(&self, slot: usize, uid: &str, remote: u16) -> Option<Target> {
        if !self.inv.visible_uid(slot, uid)
            || !matches!(
                self.state.watch.health,
                Health::Loaded | Health::Live | Health::Manual
            )
        {
            return None;
        }
        let e = self.inv.entry(slot);
        if !self.can_forward_ports(e) {
            return None;
        }
        let port = ports(e).find(|p| p.port == remote)?;
        let k = self.inv.kind.as_ref()?;
        let mut request = subscription(
            self.state.connection.as_deref()?,
            k,
            self.inv.scope(),
            self.state.generation,
        );
        Some(Target {
            object: json!({"view":request["view"].take(),"uid":uid,"name":e.row.name,"namespace":e.row.namespace.as_deref()?}),
            kind: k.kind.clone(),
            remote,
            target: port.target.map(str::to_owned),
        })
    }
    pub(crate) fn port_cell(
        &self,
        base: Div,
        slot: usize,
        e: &Entry,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut row = line()
            .w_full()
            .min_w_0()
            .id(("tcp-ports", slot))
            .overflow_x_scroll();
        for (i, p) in ports(e).enumerate() {
            if p.port == 0 {
                row = row.child(p.label.to_owned());
                continue;
            }
            let active = self.state.forwards.snapshot.items.iter().find(|f| {
                f.uid == e.row.uid
                    && f.remote == p.port
                    && Some(&f.namespace) == e.row.namespace.as_ref()
                    && self.inv.kind.as_ref().is_some_and(|k| k.kind == f.kind)
            });
            let label = active.map_or_else(
                || p.label.to_owned(),
                |f| format!("{} → {}", p.port, f.local),
            );
            let generation = self.state.generation;
            let uid = e.row.uid.clone();
            let remote = p.port;
            let target = p.target.map(str::to_owned);
            let mut button = control(("forward-port", i), format!("{} · {label}", e.row.name))
                .flex_shrink_0()
                .h(px(22.))
                .px_1()
                .text_size(px(12.))
                .bg(rgb(BG))
                .child(label);
            if let Some(f) = active {
                button = if f.status == Status::Active && !self.state.forwards.stale {
                    button.bg(rgb(0xdef6eb)).text_color(rgb(0x087354))
                } else {
                    button.bg(rgb(TINT))
                };
            }
            row = row.child(
                if matches!(
                    self.state.watch.health,
                    Health::Loaded | Health::Live | Health::Manual
                ) {
                    button.on_click(cx.listener(move |this, _, w, cx| {
                        cx.stop_propagation();
                        if this.state.generation == generation
                            && let Some(dest) = this.destination(slot, &uid, remote)
                            && dest.target == target
                        {
                            this.choose_port(slot, &dest, w, cx)
                        }
                    }))
                } else {
                    inactive(button)
                },
            );
        }
        base.px(px(3.)).child(row)
    }
    fn valid_port(&self, slot: usize, target: &Target) -> bool {
        self.destination(
            slot,
            target.object["uid"].as_str().unwrap_or_default(),
            target.remote,
        )
        .as_ref()
            == Some(target)
    }
    fn choose_port(&mut self, slot: usize, dest: &Target, w: &mut Window, cx: &mut Context<Self>) {
        if !self.valid_port(slot, dest) {
            return;
        }
        let input = cx.new(|cx| {
            let mut f = Field::value(cx);
            f.placeholder = "Auto-assign";
            f
        });
        let m = &mut self.state.forwards;
        m.notice = "";
        if !m.snapshot.items.iter().any(|f| dest.matches(f)) {
            w.focus(&input.read(cx).focus.clone(), cx)
        } else {
            w.focus(&self.focus, cx)
        }
        m.dialog = Some(Dialog::Port {
            slot,
            dest: dest.clone(),
            input,
            scheme: Scheme::default_for(dest.remote),
            auto: false,
        });
        cx.notify()
    }
    pub(in crate::workspace::connected) fn manage_forwards(&mut self, cx: &mut Context<Self>) {
        if !self.state.catalog.forwards {
            return;
        }
        self.menu = None;
        self.overlay = false;
        self.state.forwards.dialog = Some(Dialog::List);
        self.refresh_forwards(cx);
        cx.notify()
    }
    pub(in crate::workspace) fn forward_dialog_open(&self) -> bool {
        self.state.forwards.dialog.is_some()
    }
    fn close_forward(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.state.forwards.busy {
            self.state.forwards.dialog = None;
            self.state.forwards.notice = "";
            w.focus(&self.focus, cx);
            cx.notify()
        }
    }
    pub(in crate::workspace::connected) fn refresh_forwards(&mut self, cx: &mut Context<Self>) {
        let (Some(host), Some(owner)) = (self.state.host.clone(), self.state.connection.clone())
        else {
            return;
        };
        if !self.state.catalog.forwards || self.state.forwards.busy {
            return;
        }
        self.state.forwards.poll = Some(cx.spawn(async move |weak, cx| {
            let mut wait = false;
            loop {
                if wait {
                    cx.background_executor().timer(Duration::from_secs(2)).await
                }
                let timer = cx.background_executor().timer(Duration::from_secs(15));
                let result = bounded(
                    &host,
                    json!({"type":"listForwards","connection":owner}),
                    timer,
                )
                .await
                .ok()
                .and_then(Snapshot::parse);
                let again = weak
                    .update(cx, |this, cx| {
                        if this.state.connection.as_ref() != Some(&owner) {
                            return false;
                        }
                        let m = &mut this.state.forwards;
                        if m.busy {
                            return false;
                        }
                        m.stale = result.is_none();
                        if let Some(mut current) = result {
                            m.dismissed
                                .retain(|id| current.failures.iter().any(|f| &f.id == id));
                            current.failures.retain(|f| !m.dismissed.contains(&f.id));
                            m.snapshot = current;
                        }
                        cx.notify();
                        m.stale || !m.snapshot.items.is_empty()
                    })
                    .unwrap_or(false);
                if !again {
                    break;
                }
                wait = true;
            }
        }))
    }
    fn dismiss_forward_button(&self, id: &str, cx: &mut Context<Self>) -> Stateful<Div> {
        let owner = self.state.connection.clone();
        let id = id.to_owned();
        control(
            SharedString::from(format!("dismiss-forward-{id}")),
            "Dismiss forward failure",
        )
        .tooltip(|_, cx| cx.new(|_| Tip("Dismiss forward failure".into())).into())
        .on_click(cx.listener(move |this, _, _, cx| {
            if this.state.connection != owner {
                return;
            }
            let m = &mut this.state.forwards;
            m.snapshot.failures.retain(|f| f.id != id);
            m.dismissed.insert(id.clone());
            cx.notify()
        }))
    }

    pub(in crate::workspace) fn forward_alerts(
        &self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let manager = &self.state.forwards;
        let failures = &manager.snapshot.failures;
        if failures.is_empty() {
            return None;
        }
        // Keep the workspace usable if several listeners stop together.
        Some(
            column()
                .id("forward-alerts")
                .pt(px(6.))
                .max_h(px((self.height * 0.25).clamp(47., 129.)))
                .flex_shrink_0()
                .overflow_y_scroll()
                .track_scroll(&manager.alert_scroll)
                .children(failures.iter().enumerate().map(|(index, f)| {
                    let id = SharedString::from(format!("forward-alert-{}", f.id));
                    let focus = w.with_global_id(id.clone().into(), |key, w| {
                        w.with_element_state(key, |previous: Option<AlertFocus>, w| {
                            let mut state = previous.unwrap_or_else(|| AlertFocus {
                                handle: cx.focus_handle().tab_index(0).tab_stop(true),
                                revealed: None,
                            });
                            // Reveal once on focus, reordering or resize. Leave wheel scrolling alone.
                            let target = state.handle.is_focused(w).then_some((
                                index,
                                self.width,
                                self.height,
                            ));
                            if target.is_some() && state.revealed != target {
                                manager.alert_scroll.scroll_to_item(index);
                            }
                            state.revealed = target;
                            (state.handle.clone(), state)
                        })
                    });
                    notice_bar(
                        id,
                        f.message.clone(),
                        true,
                        self.dismiss_forward_button(&f.id, cx).track_focus(&focus),
                    )
                })),
        )
    }

    fn start_forward(&mut self, cx: &mut Context<Self>) {
        let m = &self.state.forwards;
        let Some(Dialog::Port {
            slot,
            dest,
            input,
            scheme,
            auto,
        }) = m.dialog.as_ref()
        else {
            return;
        };
        if m.busy
            || m.stale
            || !self.valid_port(*slot, dest)
            || m.snapshot.items.iter().any(|f| dest.matches(f))
        {
            return;
        }
        let Some(command) = dest.start(&input.read(cx).text, *scheme) else {
            self.state.forwards.notice = "Enter a port from 1 to 65535 or leave it blank.";
            cx.notify();
            return;
        };
        self.mutate_forward(command, Some((dest.clone(), *auto)), cx)
    }
    fn mutate_forward(
        &mut self,
        cmd: Value,
        start: Option<(Target, bool)>,
        cx: &mut Context<Self>,
    ) {
        let (Some(host), Some(owner)) = (self.state.host.clone(), self.state.connection.clone())
        else {
            return;
        };
        let m = &mut self.state.forwards;
        if m.busy || !self.state.catalog.forwards {
            return;
        }
        // Cancel a pre-mutation list, then reconcile even after a lost response.
        m.poll = None;
        m.busy = true;
        m.notice = "";
        m.operation = Some(cx.spawn(async move |weak, cx| {
            let timer = cx.background_executor().timer(Duration::from_secs(45));
            let response = bounded(&host, cmd.clone(), timer).await;
            let _ = weak.update(cx, |this, cx| {
                if this.state.connection.as_ref() != Some(&owner) {
                    return;
                }
                let m = &mut this.state.forwards;
                m.busy = false;
                let mut open = None;
                match response {
                    Ok(mut r) if start.is_some() && r["type"] == "forwardStarted" => {
                        let (dest, auto) = start.unwrap();
                        if let Ok(f) = serde_json::from_value::<Forward>(r["forward"].take())
                            && dest.matches(&f)
                            && f.local != 0
                            && !f.id.is_empty()
                            && cmd["scheme"] == json!(f.scheme)
                            && (cmd["local"].is_null() || cmd["local"] == f.local)
                        {
                            m.snapshot.items.retain(|old| old.id != f.id);
                            if auto && f.url().is_some() {
                                open = Some(f.clone())
                            }
                            m.snapshot.items.push(f)
                        } else {
                            m.notice = error("");
                            m.stale = true
                        }
                    }
                    Ok(r) if start.is_none() && r["type"] == "forwards" => {
                        m.snapshot.items.retain(|f| cmd["id"] != f.id);
                        if matches!(m.dialog, Some(Dialog::Port { .. })) {
                            m.dialog = Some(Dialog::List)
                        }
                    }
                    Err(code) => {
                        m.notice = error(&code);
                        m.stale = true
                    }
                    _ => {
                        m.notice = error("");
                        m.stale = true
                    }
                }
                if let Some(f) = open {
                    this.open_listener(&f, cx)
                } else {
                    this.refresh_forwards(cx)
                }
                cx.notify()
            });
        }));
        cx.notify()
    }
    fn open_listener(&mut self, f: &Forward, cx: &mut Context<Self>) {
        let (Some(_host), Some(owner)) = (self.state.host.clone(), self.state.connection.clone())
        else {
            return;
        };
        let m = &mut self.state.forwards;
        if m.busy || m.stale || !m.snapshot.items.contains(f) || f.url().is_none() {
            return;
        }
        m.poll = None;
        m.busy = true;
        let f = f.clone();
        m.operation = Some(cx.spawn(async move |weak, cx| {
            #[cfg(target_family = "wasm")]
            let ok = crate::adapter::open_forward(&owner, &f.id).await.is_ok();
            #[cfg(not(target_family = "wasm"))]
            let ok = bounded(
                &_host,
                json!({"type":"listForwards","connection":owner}),
                cx.background_executor().timer(Duration::from_secs(10)),
            )
            .await
            .ok()
            .and_then(Snapshot::parse)
            .is_some_and(|s| s.items.contains(&f));
            let _ = weak.update(cx, |this, cx| {
                if this.state.connection.as_ref() != Some(&owner) {
                    return;
                }
                let m = &mut this.state.forwards;
                m.busy = false;
                m.notice = if ok {
                    ""
                } else {
                    "Unable to open. Check the listener and browser pop-up permissions."
                };
                #[cfg(not(target_family = "wasm"))]
                if ok && let Some(url) = f.url() {
                    cx.open_url(&url)
                }
                this.refresh_forwards(cx);
                cx.notify();
            });
        }));
        cx.notify()
    }
}

impl Explorer {
    fn listener(&self, f: &Forward, i: usize, cx: &mut Context<Self>) -> Div {
        let m = &self.state.forwards;
        let active = f.status == Status::Active;
        let mut row = line()
            .flex_wrap()
            .child(
                div()
                    .text_color(rgb(if active { GREEN } else { ACCENT }))
                    .child(if active { "Active" } else { "Reconnecting" }),
            )
            .child(f.address())
            .child(div().flex_1());
        let copy = f.clone();
        let button = control(("copy-listener", i), "Copy local address").child("Copy");
        row = row.child(if m.stale || m.busy {
            inactive(button)
        } else {
            button.on_click(cx.listener(move |this, _, _, cx| {
                let m = &mut this.state.forwards;
                if !m.busy && !m.stale && m.snapshot.items.contains(&copy) {
                    cx.write_to_clipboard(ClipboardItem::new_string(copy.address()));
                    m.notice = "Local address copied.";
                    cx.notify();
                }
            }))
        });
        if f.url().is_some() {
            let issued = f.clone();
            let button = control(("open-listener", i), "Open in browser").child("Open");
            row = row.child(if m.stale || m.busy {
                inactive(button)
            } else {
                button.on_click(cx.listener(move |this, _, _, cx| this.open_listener(&issued, cx)))
            });
        }
        let stop = f.clone();
        let button = control(("stop-listener", i), "Stop forwarding").child("Stop forwarding");
        row.child(if m.busy{inactive(button)}else{button.on_click(cx.listener(move|this,_,_,cx|{
        if this.state.forwards.snapshot.items.contains(&stop){
            this.mutate_forward(json!({"type":"stopForward","connection":this.state.connection,"id":stop.id}),None,cx)
        }
    }))})
    }
    pub(in crate::workspace) fn forward_area(&self, cx: &mut Context<Self>) -> Div {
        let m = &self.state.forwards;
        let mut panel = column()
            .p_4()
            .gap_3()
            .w(px(560.))
            .max_w_full()
            .max_h_full()
            .bg(rgb(WHITE))
            .rounded_lg();
        let mut footer = line().justify_end();
        let cluster = self.write_cluster();
        let title = |label: &'static str| {
            div()
                .text_size(px(17.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(label)
        };
        match m.dialog.as_ref().unwrap() {
            Dialog::List => {
                panel = panel
                    .child(title("Port Forwards"))
                    .child(format!("{cluster}  ·  All namespaces"));
                for (i, f) in m.snapshot.items.iter().enumerate() {
                    panel = panel.child(
                        column()
                            .flex_shrink_0()
                            .bg(rgb(BG))
                            .p_2()
                            .gap_2()
                            .child(format!(
                                "{} / {}  ·  {}  ·  {}/TCP  ·  {}",
                                f.kind,
                                f.name,
                                f.namespace,
                                f.remote,
                                f.scheme.name()
                            ))
                            .child(self.listener(f, i, cx)),
                    );
                }
                if m.snapshot.items.is_empty() && !m.stale {
                    panel = panel
                        .child("No active port forwards. Select a TCP port in Pods or Services.")
                }
                for f in &m.snapshot.failures {
                    panel = panel.child(
                        line()
                            .child(
                                div()
                                    .flex_1()
                                    .text_color(rgb(ACCENT))
                                    .child(f.message.clone()),
                            )
                            .child(self.dismiss_forward_button(&f.id, cx).child("Dismiss")),
                    );
                }
                footer = footer.child(
                    control("refresh-forwards", "Refresh")
                        .child("Refresh")
                        .on_click(cx.listener(|this, _, _, cx| this.refresh_forwards(cx))),
                );
            }
            Dialog::Port {
                slot,
                dest,
                input,
                scheme,
                auto,
            } => {
                let active = m.snapshot.items.iter().find(|f| dest.matches(f));
                let name = dest.object["name"].as_str().unwrap_or_default();
                let ns = dest.object["namespace"].as_str().unwrap_or_default();
                let target = dest
                    .target
                    .as_ref()
                    .map(|t| format!(" → Pod :{t}"))
                    .unwrap_or_default();
                panel = panel
                    .child(title(if active.is_some() {
                        "Active port forward"
                    } else {
                        "Forward port"
                    }))
                    .child(
                        column()
                            .flex_shrink_0()
                            .bg(rgb(BG))
                            .p_2()
                            .gap_1()
                            .child(format!("{} / {name}", dest.kind))
                            .child(format!("{cluster} / {ns}  ·  {}/TCP{target}", dest.remote)),
                    );
                if let Some(f) = active {
                    panel = panel.child(self.listener(f, 0, cx))
                } else {
                    let valid = self.valid_port(*slot, dest);
                    panel = panel.child("Local port").child(
                        line().child("127.0.0.1:").child(
                            div()
                                .w(px(170.))
                                .when(!m.busy, |el| el.child(input.clone()))
                                .when(m.busy, |el| {
                                    let local = &input.read(cx).text;
                                    el.child(if local.is_empty() {
                                        "Auto-assign".to_string()
                                    } else {
                                        local.clone()
                                    })
                                }),
                        ),
                    );
                    let mut options = line().child("Protocol");
                    for opt in [Scheme::Tcp, Scheme::Http, Scheme::Https] {
                        options = options.child(
                            control(opt.name(), opt.name())
                                .child(opt.name())
                                .when(*scheme == opt, |el| {
                                    el.bg(rgb(TINT)).text_color(rgb(ACCENT))
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let m = &mut this.state.forwards;
                                    if !m.busy
                                        && let Some(Dialog::Port { scheme, auto, .. }) =
                                            &mut m.dialog
                                    {
                                        *scheme = opt;
                                        if opt == Scheme::Tcp {
                                            *auto = false
                                        };
                                        cx.notify()
                                    }
                                })),
                        );
                    }
                    panel = panel.child(options);
                    if *scheme != Scheme::Tcp {
                        panel = panel.child(
                            line().child(
                                control("auto-open", "Open automatically")
                                    .child(if *auto {
                                        "✓ Open automatically"
                                    } else {
                                        "Open automatically"
                                    })
                                    .when(*auto, |el| el.bg(rgb(TINT)))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let m = &mut this.state.forwards;
                                        if !m.busy
                                            && let Some(Dialog::Port { auto, .. }) = &mut m.dialog
                                        {
                                            *auto = !*auto;
                                            cx.notify()
                                        }
                                    })),
                            ),
                        );
                    }
                    panel=panel.child(div().text_color(rgb(MUTED)).child("Other processes on this machine can use this listener. Forward only trusted applications."));
                    if !valid {
                        panel = panel
                            .child("The target changed. Refresh the resource before forwarding.")
                    }
                    let button = control("start-forward", "Start forwarding")
                        .bg(rgb(TINT))
                        .text_color(rgb(ACCENT))
                        .child("Start forwarding");
                    footer = footer.child(if !valid || m.busy || m.stale {
                        inactive(button)
                    } else {
                        button.on_click(cx.listener(|this, _, _, cx| this.start_forward(cx)))
                    });
                }
            }
        }
        if m.stale {
            panel = panel.child("Checking listener status…")
        }
        if !m.notice.is_empty() {
            panel = panel.child(div().text_color(rgb(ACCENT)).child(m.notice))
        }
        footer = if m.busy {
            footer.child("Working…")
        } else {
            footer.child(
                control("close-forward", "Close")
                    .child("Close")
                    .on_click(cx.listener(|this, _, w, cx| this.close_forward(w, cx))),
            )
        };
        column()
            .size_full()
            .p_3()
            .bg(rgb(CHROME))
            .items_center()
            .justify_center()
            .text_color(rgb(INK))
            .text_size(px(13.))
            .line_height(px(19.))
            .when(cfg!(target_family = "wasm"), |el| el.font_family("Inter"))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, w, cx| {
                if e.keystroke.key == "escape" {
                    this.close_forward(w, cx);
                    cx.stop_propagation()
                } else {
                    this.tab_focus(e, w, cx)
                }
            }))
            .child(panel.child(footer).id("port-dialog").overflow_y_scroll())
    }
}

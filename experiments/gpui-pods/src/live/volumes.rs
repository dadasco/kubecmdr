use super::*;
use crate::volume_session::Launcher;
use gpui_pods::volumes::{Binding, Offer};

#[derive(Default)]
pub(super) struct Manager {
    serial: usize,
    dialog: Option<Dialog>,
    active: Vec<(usize, Binding, Launcher)>,
    notices: Vec<String>,
}
impl Manager {
    pub(super) fn disconnect(&mut self) {
        self.dialog = None;
        for (_, _, window) in self.active.drain(..) {
            window.close()
        }
    }
}
impl Drop for Manager {
    fn drop(&mut self) {
        self.disconnect()
    }
}
struct Dialog {
    id: usize,
    slot: usize,
    object: Value,
    focus: FocusHandle,
    menu: Option<Point<Pixels>>,
    step: Step,
    busy: bool,
    trusted: bool,
    consent: bool,
    pending: Option<Launcher>,
    task: Option<Task<()>>,
    error: Option<&'static str>,
}
impl Drop for Dialog {
    fn drop(&mut self) {
        if let Some(window) = self.pending.take() {
            window.close()
        }
    }
}
enum Step {
    Inspect,
    Priority,
    Namespace {
        field: Entity<Field>,
        options: Option<Vec<String>>,
        open: bool,
    },
    Confirm(Box<Offer>),
}
impl Dialog {
    fn namespace(&self, cx: &App) -> Option<String> {
        if let Step::Namespace { field, options, .. } = &self.step {
            let name = field.read(cx).text.trim();
            if !name.is_empty()
                && options
                    .as_ref()
                    .is_none_or(|names| names.iter().any(|n| n == name))
            {
                return Some(name.to_owned());
            }
        }
        None
    }
    fn enabled(&self, cx: &App) -> bool {
        if self.busy {
            return false;
        }
        match &self.step {
            Step::Inspect => false,
            Step::Priority => self.consent,
            Step::Namespace { .. } => self.namespace(cx).is_some(),
            Step::Confirm(o) => o.start(self.trusted, self.consent).is_some(),
        }
    }
}
fn failure(code: &str) -> &'static str {
    match code {
        "volumePolicy" => "Volume browsing is disabled for this cluster or namespace.",
        "volumeBusy" => "A volume browser is already running for this volume.",
        "volumeExpired" => "Volume authorization expired. Open Browse Files again.",
        "volumePriorityRequired" | "volumePriorityMissing" => {
            "Ask the cluster operator to create the kubecmdr-volume-browser PriorityClass with value -1, globalDefault false and preemptionPolicy Never."
        }
        "forbidden" | "unauthorized" => "Access denied. Check volume and helper Job permissions.",
        "window" => "Couldn’t open the volume window. Allow pop-ups and try again.",
        "changed" => "The volume binding changed. Open Browse Files again.",
        _ => "Couldn’t browse this volume. Check the binding, active consumers and permissions.",
    }
}
impl Explorer {
    pub(crate) fn volume_kind(&self) -> bool {
        self.inv.kind.as_ref().is_some_and(|k| {
            (k.core("PersistentVolume") && k.plural == "persistentvolumes" && !k.namespaced)
                || (k.core("PersistentVolumeClaim")
                    && k.plural == "persistentvolumeclaims"
                    && k.namespaced)
        })
    }
    fn volume_object(&self, slot: usize, uid: &str) -> Option<Value> {
        if !self.volume_kind()
            || !self.inv.visible_uid(slot, uid)
            || uid.is_empty()
            || !matches!(
                self.state.watch.health,
                Health::Loaded | Health::Live | Health::Manual
            )
        {
            return None;
        }
        let row = &self.inv.entry(slot).row;
        let kind = self.inv.kind.as_ref()?;
        if row.name.is_empty()
            || kind.namespaced != row.namespace.is_some()
            || row.namespace.as_ref().is_some_and(|ns| {
                ns.is_empty() || (!self.inv.scope().is_empty() && !self.inv.scope().contains(ns))
            })
        {
            return None;
        }
        let mut sub = subscription(
            self.state.connection.as_deref()?,
            kind,
            self.inv.scope(),
            self.state.generation,
        );
        Some(json!({"view":sub["view"].take(),"name":row.name,"namespace":row.namespace,"uid":uid}))
    }
    fn current_volume(&self, id: usize) -> bool {
        self.state.volumes.dialog.as_ref().is_some_and(|d| {
            d.id == id
                && self
                    .volume_object(d.slot, d.object["uid"].as_str().unwrap_or_default())
                    .as_ref()
                    == Some(&d.object)
        })
    }
    pub(crate) fn volume_button(&self, slot: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let row = &self.inv.entry(slot).row;
        let uid = row.uid.clone();
        control(
            ("volume-actions", slot),
            format!("Actions for {}", row.name),
        )
        .w(px(30.))
        .px_0()
        .justify_center()
        .border_0()
        .bg(rgba(0))
        .when(
            self.state
                .volumes
                .dialog
                .as_ref()
                .is_some_and(|d| d.slot == slot),
            |b| b.bg(rgb(TINT)),
        )
        .child(icon("Ellipsis"))
        .on_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
            cx.stop_propagation();
            let Some(object) = this.volume_object(slot, &uid) else {
                return;
            };
            let focus = cx.focus_handle();
            w.focus(&focus, cx);
            let m = &mut this.state.volumes;
            m.serial += 1;
            m.dialog = Some(Dialog {
                id: m.serial,
                slot,
                object,
                focus,
                menu: Some(event.position()),
                step: Step::Inspect,
                busy: false,
                trusted: false,
                consent: false,
                pending: None,
                task: None,
                error: None,
            });
            cx.notify()
        }))
    }
    fn dismiss_volume(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.state.volumes.dialog = None;
        w.focus(&self.focus, cx);
        cx.notify()
    }
    pub(in crate::workspace) fn volume_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(d) = &mut self.state.volumes.dialog else {
            return false;
        };
        match e.keystroke.key.as_str() {
            "escape" => {
                if let Step::Namespace { open: true, .. } = d.step {
                    if let Step::Namespace { open, .. } = &mut d.step {
                        *open = false
                    }
                    cx.notify()
                } else {
                    self.dismiss_volume(w, cx)
                }
            }
            "enter" if d.menu.is_some() => self.volume_action(cx),
            "tab" => {
                let focus = d.focus.clone();
                self.tab_focus(e, w, cx);
                if !focus.contains_focused(w, cx) {
                    w.focus(&focus, cx)
                }
            }
            _ => return true,
        }
        cx.stop_propagation();
        true
    }
    fn volume_action(&mut self, cx: &mut Context<Self>) {
        let Some(d) = &self.state.volumes.dialog else {
            return;
        };
        let id = d.id;
        if !self.current_volume(id) {
            self.state.volumes.dialog = None;
            cx.notify();
            return;
        }
        if d.menu.is_some() {
            if let Some((_, _, win)) = self
                .state
                .volumes
                .active
                .iter()
                .find(|(_, b, _)| b.matches(&d.object))
            {
                win.focus();
                self.state.volumes.dialog = None;
                cx.notify();
                return;
            }
        } else if !d.enabled(cx) {
            return;
        }
        let Some(host) = self.state.host.clone() else {
            return;
        };
        let d = self.state.volumes.dialog.as_mut().unwrap();
        d.menu = None;
        d.busy = true;
        d.error = None;
        cx.notify();
        let ns = d.namespace(cx);
        let command = match &d.step {
            Step::Inspect => json!({"type":"inspectVolume","object":d.object}),
            Step::Priority => json!({"type":"createVolumePriority","object":d.object}),
            Step::Namespace { .. } => {
                json!({"type":"inspectReleasedVolume","object":d.object,"namespace":ns})
            }
            Step::Confirm(offer) => {
                let Some(cmd) = offer.start(d.trusted, d.consent) else {
                    return;
                };
                let binding = offer.binding();
                self.launch_volume(id, host, binding, cmd, cx);
                return;
            }
        };
        d.task = Some(cx.spawn(async move |weak, cx| {
            let result = host.operation(command).await;
            let _ = weak.update(cx, |this, cx| {
                if !this.current_volume(id) {
                    return;
                }
                let local = this.state.chooser.is_local();
                let d = this.state.volumes.dialog.as_mut().unwrap();
                d.busy = false;
                d.consent = false;
                d.trusted = false;
                match result {
                    Ok(mut v) if v["type"] == "volumeOffer" => {
                        match serde_json::from_value::<Offer>(v["offer"].take()) {
                            Ok(o) if o.valid(&d.object, !local, ns.as_deref()) => {
                                d.step = Step::Confirm(Box::new(o))
                            }
                            _ => d.error = Some(failure("changed")),
                        }
                    }
                    Err(code)
                        if local
                            && code == "volumePriorityMissing"
                            && matches!(d.step, Step::Inspect) =>
                    {
                        d.step = Step::Priority
                    }
                    Err(code)
                        if local
                            && code == "volumeNamespaceMissing"
                            && ns.is_none()
                            && d.object["namespace"].is_null() =>
                    {
                        this.volume_namespace(id, host, cx)
                    }
                    Err(code) => d.error = Some(failure(&code)),
                    _ => d.error = Some(failure("")),
                }
                cx.notify()
            });
        }));
    }
    fn volume_namespace(&mut self, id: usize, host: Host, cx: &mut Context<Self>) {
        let field = cx.new(Field::value);
        cx.observe(&field, |_, _, cx| cx.notify()).detach();
        let d = self.state.volumes.dialog.as_mut().unwrap();
        d.step = Step::Namespace {
            field: field.clone(),
            options: None,
            open: false,
        };
        let Some(kind) = self
            .state
            .catalog
            .kinds
            .iter()
            .find(|k| k.namespaces())
            .cloned()
        else {
            return;
        };
        let connection = self.state.connection.clone().unwrap();
        let generation = self.state.generation;
        d.busy = true;
        d.task = Some(cx.spawn(async move |weak, cx| {
            let names = namespaces::discover_names(host, &connection, kind, generation, true).await;
            let _ = weak.update(cx, |this, cx| {
                if !this.current_volume(id) {
                    return;
                }
                let d = this.state.volumes.dialog.as_mut().unwrap();
                if names
                    .as_ref()
                    .is_some_and(|names| names.iter().any(|n| n == "default"))
                {
                    field.update(cx, |f, cx| f.set("default", cx));
                }
                d.busy = false;
                d.step = Step::Namespace {
                    field,
                    options: names,
                    open: false,
                };
                cx.notify()
            });
        }));
    }
    fn launch_volume(
        &mut self,
        id: usize,
        host: Host,
        binding: Binding,
        cmd: Value,
        cx: &mut Context<Self>,
    ) {
        // The reservation is made before requesting a ticket. Close late reservations
        // even when the explorer has gone away during the platform handshake.
        cx.spawn(async move |weak, cx| {
            let window = Launcher::open(host.clone(), binding.info.clone(), cx).await;
            let Some(window) = window else {
                let _ = weak.update(cx, |this, cx| this.volume_failed(id, "window", cx));
                return;
            };
            if !weak
                .update(cx, |this, _| {
                    if !this.current_volume(id) {
                        return false;
                    }
                    this.state.volumes.dialog.as_mut().unwrap().pending = Some(window.clone());
                    true
                })
                .unwrap_or(false)
            {
                window.close();
                return;
            }
            let ticket = match host.operation(cmd).await {
                Ok(v) if v["type"] == "volumeStarted" => {
                    v["ticket"].as_str().unwrap_or_default().to_owned()
                }
                result => {
                    let _ = weak.update(cx, |this, cx| {
                        this.volume_failed(id, &result.err().unwrap_or_default(), cx)
                    });
                    return;
                }
            };
            if !weak
                .read_with(cx, |this, _| this.current_volume(id))
                .unwrap_or(false)
            {
                window.close();
                return;
            }
            if ticket.is_empty() || !window.deliver(ticket, &binding.info).await {
                let _ = weak.update(cx, |this, cx| this.volume_failed(id, "window", cx));
                return;
            }
            let info = binding.info.clone();
            let registered = weak
                .update(cx, |this, cx| {
                    if !this.current_volume(id) {
                        return false;
                    }
                    let m = &mut this.state.volumes;
                    m.dialog.take().unwrap().pending.take();
                    m.active.push((id, binding, window.clone()));
                    cx.notify();
                    true
                })
                .unwrap_or(false);
            if !registered {
                window.close()
            }
            let result = window.cleanup().await;
            let _ = weak.update(cx, |this, cx| {
                let m = &mut this.state.volumes;
                m.active.retain(|(active, _, _)| *active != id);
                if let Some(warning) = info.warning(result.as_ref()) {
                    m.notices.push(warning)
                }
                cx.notify()
            });
        })
        .detach();
    }
    fn volume_failed(&mut self, id: usize, code: &str, cx: &mut Context<Self>) {
        if let Some(d) = self.state.volumes.dialog.as_mut().filter(|d| d.id == id) {
            if let Some(window) = d.pending.take() {
                window.close()
            }
            d.busy = false;
            d.error = Some(failure(code));
            if code != "window" {
                d.step = Step::Inspect
            }
            cx.notify()
        }
    }
    pub(in crate::workspace) fn volume_notices(&self, cx: &mut Context<Self>) -> Vec<Div> {
        self.state
            .volumes
            .notices
            .iter()
            .enumerate()
            .map(|(i, text)| {
                line()
                    .bg(rgb(0xfff1ce))
                    .px_3()
                    .py_1()
                    .child(div().flex_1().child(text.clone()))
                    .child(
                        control(("dismiss-notice", i), "Dismiss")
                            .border_0()
                            .child(icon("X"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if i < this.state.volumes.notices.len() {
                                    this.state.volumes.notices.remove(i);
                                }
                                cx.notify()
                            })),
                    )
            })
            .collect()
    }

    pub(in crate::workspace) fn volume_overlay(&mut self, cx: &mut Context<Self>) -> Option<Div> {
        let d = self.state.volumes.dialog.as_ref()?;
        if !self.current_volume(d.id) {
            self.state.volumes.dialog = None;
            return None;
        }
        let backdrop = column().absolute().inset_0().occlude();
        if let Some(point) = d.menu {
            return Some(
                backdrop.child(
                    column()
                        .id("volume-menu")
                        .track_focus(&d.focus)
                        .absolute()
                        .left(px(
                            (f32::from(point.x) - 14.).clamp(0., (self.width - 151.).max(0.))
                        ))
                        .top(px((f32::from(point.y) + 14.).min(self.height - 45.)))
                        .bg(rgb(WHITE))
                        .border_1()
                        .border_color(rgb(LINE))
                        .rounded(px(8.))
                        .shadow_md()
                        .p_1()
                        .on_mouse_down_out(cx.listener(|this, _, w, cx| this.dismiss_volume(w, cx)))
                        .child(
                            control("browse-files", "Browse Files")
                                .border_0()
                                .px_3()
                                .gap_2()
                                .child(icon("FolderOpen").text_color(rgb(ACCENT)))
                                .child("Browse Files")
                                .on_click(cx.listener(|this, _, _, cx| this.volume_action(cx))),
                        ),
                ),
            );
        }
        let title = "Browse files read-only";
        let mut panel = column()
            .w(px((self.width * 0.96).min(540.) - 42.))
            .gap(px(12.))
            .flex_shrink_0()
            .child(
                line()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(18.))
                    .child(icon("ShieldCheck").text_color(rgb(ACCENT)).size(px(20.)))
                    .child(title),
            );
        let submit = match &d.step {
            Step::Inspect => {
                if d.busy {
                    panel = panel.child("Checking binding, consumers and permissions…")
                }
                None
            }
            Step::Priority => {
                panel = panel
                    .child(PRIORITY_REASON)
                    .child(facts(&[
                        ("Cluster", &self.state.cluster),
                        ("PriorityClass", "kubecmdr-volume-browser"),
                        ("Value", "-1"),
                        ("Preemption policy", "Never"),
                        ("Global default", "false"),
                    ]))
                    .child(check(PRIORITY_CONSENT, false, d, cx));
                if d.busy {
                    panel = panel.child("Creating the PriorityClass and checking the volume again…")
                }
                Some("Create PriorityClass")
            }
            Step::Namespace {
                field,
                options,
                open,
            } => {
                panel = panel
                    .child("The former namespace no longer exists.")
                    .child(facts(&[
                        ("Cluster", &self.state.cluster),
                        (
                            "Persistent volume",
                            d.object["name"].as_str().unwrap_or_default(),
                        ),
                    ]))
                    .child(risk(NAMESPACE_RISK))
                    .child("Target namespace");
                if let Some(options) = options {
                    let value = &field.read(cx).text;
                    let name = if value.is_empty() {
                        if options.is_empty() {
                            "No active namespaces"
                        } else {
                            "Choose a namespace"
                        }
                    } else {
                        value
                    };
                    panel = panel.child(
                        control("volume-namespace", "Target namespace")
                            .justify_between()
                            .child(name.to_owned())
                            .child(icon("ChevronDown"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(d) = &mut this.state.volumes.dialog
                                    && !d.busy
                                    && let Step::Namespace { open, .. } = &mut d.step
                                {
                                    *open = !*open;
                                    cx.notify()
                                }
                            })),
                    );
                    if *open {
                        panel = panel.child(
                            uniform_list(
                                "volume-namespaces",
                                options.len(),
                                cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                                    range
                                        .filter_map(|i| {
                                            let d = this.state.volumes.dialog.as_ref()?;
                                            let Step::Namespace {
                                                options: Some(names),
                                                ..
                                            } = &d.step
                                            else {
                                                return None;
                                            };
                                            let name = names.get(i)?.clone();
                                            Some(
                                                control(("volume-ns", i), name.clone())
                                                    .border_0()
                                                    .w_full()
                                                    .child(name.clone())
                                                    .on_click(cx.listener(
                                                        move |this, _, _, cx| {
                                                            if let Some(d) =
                                                                &mut this.state.volumes.dialog
                                                                && let Step::Namespace {
                                                                    field,
                                                                    open,
                                                                    ..
                                                                } = &mut d.step
                                                            {
                                                                field.update(cx, |f, cx| {
                                                                    f.set(&name, cx)
                                                                });
                                                                *open = false;
                                                                d.error = None;
                                                                cx.notify()
                                                            }
                                                        },
                                                    )),
                                            )
                                        })
                                        .collect::<Vec<_>>()
                                }),
                            )
                            .h(px((options.len().min(5) * 28) as f32))
                            .flex_shrink_0(),
                        );
                    }
                } else if d.busy {
                    panel = panel.child("Checking namespaces…")
                } else {
                    panel = panel
                        .child(div().h(px(32.)).child(field.clone()))
                        .child("Cannot list namespaces. Enter a trusted namespace name.")
                }
                Some(if d.busy {
                    "Checking…"
                } else {
                    "Check namespace"
                })
            }
            Step::Confirm(o) => {
                let temp = o.info.temporary_claim;
                let consumers = if o.consumers.is_empty() {
                    "None".to_string()
                } else {
                    o.consumers.join(", ")
                };
                let extension = if o.info.can_extend {
                    "Extending by 30 minutes requires Job patch permission."
                } else {
                    ""
                };
                panel = panel
                    .child(facts(&[
                        ("Cluster", &o.info.cluster),
                        (
                            if temp {
                                "Target namespace"
                            } else {
                                "Namespace"
                            },
                            &o.info.namespace,
                        ),
                        (
                            if temp {
                                "Temporary PVC and Job"
                            } else {
                                "Claim"
                            },
                            &o.info.claim,
                        ),
                        ("Persistent volume", &o.pv),
                        ("Access mode", &o.mode),
                        ("Active consumers", &consumers),
                        ("Helper image", &o.image),
                    ]))
                    .child(format!("{JOB} {extension}"))
                    .child(risk(MOUNT_RISK));
                if temp {
                    let label = format!(
                        "I authorize replacing this PV’s stale claimRef with the temporary PVC in {}.",
                        o.info.namespace
                    );
                    panel = panel
                        .child(risk(REBIND_RISK))
                        .child(check(&label, false, d, cx))
                }
                panel = if o.hosted {
                    panel.child(
                        "The operator approved this cluster and namespace for volume browsing.",
                    )
                } else {
                    panel.child(check(TRUST, true, d, cx))
                };
                Some(if d.busy { "Opening…" } else { "Open browser" })
            }
        };
        if let Some(error) = d.error {
            panel = panel.child(div().text_color(rgb(0xa22d1e)).child(error))
        }
        let mut buttons = line().justify_end().child(
            control("volume-cancel", "Cancel")
                .child(if d.error.is_some() { "Close" } else { "Cancel" })
                .on_click(cx.listener(|this, _, w, cx| this.dismiss_volume(w, cx))),
        );
        if let Some(label) = submit {
            let button = control("volume-submit", label)
                .bg(rgb(ACCENT))
                .border_color(rgb(ACCENT))
                .text_color(rgb(WHITE))
                .hover(|b| b.bg(rgb(0x923505)))
                .child(label);
            buttons = buttons.child(if d.enabled(cx) {
                button.on_click(cx.listener(|this, _, _, cx| this.volume_action(cx)))
            } else {
                inactive(button)
            })
        }
        Some(
            backdrop
                .items_center()
                .justify_center()
                .bg(rgba(0x30232a52))
                .child(
                    column()
                        .id("volume-confirm")
                        .track_focus(&d.focus)
                        .role(accesskit::Role::Dialog)
                        .aria_label(title)
                        .w(px((self.width * 0.96).min(540.)))
                        .max_h(px((self.height - 24.).max(100.)))
                        .p(px(20.))
                        .gap(px(12.))
                        .rounded(px(12.))
                        .border_1()
                        .border_color(rgb(LINE))
                        .shadow_lg()
                        .bg(rgb(WHITE))
                        .text_color(rgb(INK))
                        .text_size(px(13.))
                        .line_height(px(18.))
                        .child(
                            column()
                                .id("volume-confirm-scroll")
                                .overflow_y_scroll()
                                .child(panel),
                        )
                        .child(buttons),
                ),
        )
    }
}
const PRIORITY_REASON: &str = concat!(
    "The volume browser needs a PriorityClass that is missing from this cluster. It gives ",
    "the helper low priority and prevents it from evicting other Pods to make room."
);
const PRIORITY_CONSENT: &str = concat!(
    "I authorize creating this cluster-wide PriorityClass. It will remain available to ",
    "all namespaces after this session."
);
const NAMESPACE_RISK: &str = concat!(
    "Choose an existing trusted namespace for the temporary PVC and Job. Anyone who can ",
    "create Pods there could mount the claim and access the volume’s data."
);
const JOB: &str = concat!(
    "Your identity creates, watches and deletes a temporary Job with a 30-minute ",
    "deadline. Only its helper Pod receives exec requests."
);
const MOUNT_RISK: &str = concat!(
    "You can see the entire claim, including files outside application subpaths. Live ",
    "files can change between checks and reads. Reads compete for I/O and an exclusive ",
    "mount may delay relocation until cleanup finishes."
);
const REBIND_RISK: &str = concat!(
    "Only Released volumes with the Retain policy qualify. A temporary PVC in the target ",
    "namespace will replace the old binding. kubecmdr saves the original claim name and ",
    "namespace in PV annotations when known. Other users who can create Pods there could ",
    "mount the claim. Keep Retain in effect until cleanup finishes. kubecmdr removes the ",
    "Job and PVC. The PV returns to Released with the temporary claimRef. An interruption ",
    "may leave the PVC behind. Check both objects under the name above and verify Retain ",
    "before removing the PVC."
);
const TRUST: &str = concat!(
    "I trust the storage and writers and confirm that namespace admission enforces the ",
    "helper restrictions and prevents injected sidecars and credentials."
);

fn facts(pairs: &[(&str, &str)]) -> Div {
    column()
        .p_3()
        .bg(rgb(BG))
        .gap_1()
        .rounded(px(8.))
        .children(pairs.iter().map(|(key, value)| {
            line()
                .items_start()
                .gap(px(16.))
                .child(div().w(px(144.)).flex_shrink_0().child((*key).to_owned()))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_weight(FontWeight::MEDIUM)
                        .child((*value).to_owned()),
                )
        }))
}
fn risk(text: &'static str) -> Div {
    div()
        .border_l_3()
        .border_color(rgb(0xd39a43))
        .pl(px(10.))
        .text_color(rgb(0x794610))
        .child(text)
}
fn check(text: &str, trust: bool, d: &Dialog, cx: &mut Context<Explorer>) -> Stateful<Div> {
    let checked = if trust { d.trusted } else { d.consent };
    line()
        .id(if trust {
            "trust-storage"
        } else {
            "confirm-volume"
        })
        .role(accesskit::Role::CheckBox)
        .aria_label(text.to_owned())
        .focusable()
        .tab_index(0)
        .cursor_pointer()
        .items_start()
        .gap_2()
        .focus_visible(|b| b.bg(rgb(TINT)))
        .child(
            div()
                .mt(px(2.))
                .flex_shrink_0()
                .size(px(14.))
                .border_1()
                .border_color(rgb(BORDER))
                .rounded_sm()
                .when(checked, |b| {
                    b.bg(rgb(ACCENT))
                        .child(icon("Check").text_color(rgb(WHITE)).size(px(12.)))
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .whitespace_normal()
                .child(text.to_owned()),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            if let Some(d) = &mut this.state.volumes.dialog
                && !d.busy
            {
                let value = if trust {
                    &mut d.trusted
                } else {
                    &mut d.consent
                };
                *value = !*value;
                cx.notify()
            }
        }))
}

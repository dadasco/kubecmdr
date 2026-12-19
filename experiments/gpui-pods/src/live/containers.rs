//! Container disclosures and shortcuts into the existing UID-scoped inspector.
use super::*;
use gpui_pods::pod_containers::{Container, Variable, items, variable};

impl Explorer {
    pub(super) fn container_view(
        &self,
        mut body: Stateful<Div>,
        panel: &Panel,
        object: &Value,
        width: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let containers = items(object);
        if containers.is_empty() {
            return body.child("No containers declared.");
        }
        for (i, c) in containers.iter().enumerate() {
            let name = c.name.to_owned();
            let open = panel.opened.has(&name);
            let ready = match c.status["ready"].as_bool() {
                Some(true) => "Ready",
                Some(false) => "Not ready",
                None => "Readiness unknown",
            };
            let restarts = c.status["restartCount"].as_u64().map_or_else(
                || "— restarts".into(),
                |count| format!("{count} restart{}", if count == 1 { "" } else { "s" }),
            );
            let summary = control(("container-summary", i), format!("Toggle {name}"))
                .w_full()
                .h(px(36.))
                .border_0()
                .bg(rgb(BG))
                .child(icon(if open { "ChevronDown" } else { "ChevronRight" }))
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name.clone()),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(MUTED))
                        .child(c.role),
                )
                .child(
                    div()
                        .text_color(rgb(if c.failing() { 0xa22d1e } else { INK }))
                        .child(c.state()),
                )
                .child(div().flex_1())
                .when(width > 630., |el| {
                    el.child(
                        div()
                            .text_color(rgb(MUTED))
                            .child(format!("{ready} · {restarts}")),
                    )
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(panel) = this.state.panel.as_mut() {
                        panel.opened.toggle(&name);
                        cx.notify()
                    }
                }));
            let mut card = column()
                .flex_shrink_0()
                .border_1()
                .border_color(rgb(LINE))
                .rounded_md()
                .child(summary);
            if open {
                if width <= 630. {
                    card = card.child(
                        line()
                            .px_2()
                            .pt_1()
                            .text_color(rgb(MUTED))
                            .child(format!("{ready} · {restarts}")),
                    );
                }
                let mut actions = line().flex_wrap().p_2();
                for (label, tab, previous) in [
                    ("Current logs", "Logs", false),
                    ("Previous logs", "Logs", true),
                    ("View metrics", "Metrics", false),
                ] {
                    let name = c.name.to_owned();
                    actions = actions.child(
                        control((label, i), format!("{label} for {name}"))
                            .child(label)
                            .on_click(cx.listener(move |this, _, w, cx| {
                                this.open_tab(tab, Some((name.clone(), previous)), w, cx)
                            })),
                    )
                }
                #[cfg(feature = "pod-shells")]
                if self.state.host.as_ref().is_some_and(Host::shells) {
                    let expected = panel.data.command(Read::Details)["object"].take();
                    let name = c.name.to_owned();
                    let allowed = self.shell_available(panel, c, cx);
                    actions = actions
                        .child(
                            control(("start-shell", i), format!("Start Pod Shell for {name}"))
                                .child("Start Pod Shell")
                                .when(allowed.is_none(), |el| {
                                    el.on_click(cx.listener(
                                        move |this, event: &ClickEvent, w, cx| {
                                            if event.click_count() <= 1 {
                                                this.launch_shell(&expected, &name, w, cx)
                                            }
                                        },
                                    ))
                                })
                                .when(allowed.is_some(), inactive),
                        )
                        .when_some(allowed, |el, reason| {
                            el.child(div().text_color(rgb(MUTED)).child(reason))
                        });
                }
                card = card.child(actions);
                let mut fields = if width >= 900. {
                    line().items_start()
                } else {
                    column().flex_shrink_0()
                };
                for (title, entries) in groups(c) {
                    let mut group = column()
                        .px_2()
                        .pb_2()
                        .gap_1()
                        .when(width >= 900., |g| g.flex_1())
                        .child(section(title));
                    let labels = if width >= 900. { 104. } else { 140. };
                    for (label, value) in entries {
                        group = group.child(
                            div()
                                .flex()
                                .gap_1()
                                .child(
                                    div()
                                        .w(px(labels))
                                        .flex_shrink_0()
                                        .text_color(rgb(MUTED))
                                        .child(label),
                                )
                                .child(div().min_w_0().flex_1().child(value)),
                        )
                    }
                    if title == "Configuration" {
                        for (index, v) in c.spec["env"].as_array().into_iter().flatten().enumerate()
                        {
                            let name = c.name.to_owned();
                            let shown = panel.opened.visible(&name, index);
                            let key = text(&v["name"]);
                            let mut row = line().flex_wrap().child(key.clone());
                            match variable(v, shown) {
                                Variable::Reference(source) => row = row.child(source),
                                value => {
                                    let action = if shown { "Hide" } else { "Reveal" };
                                    row = row.child(
                                        control(
                                            SharedString::from(format!("env-{i}-{index}")),
                                            format!("{action} {key}"),
                                        )
                                        .child(action)
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                if let Some(p) = this.state.panel.as_mut() {
                                                    p.opened.toggle_variable(&name, index);
                                                    cx.notify()
                                                }
                                            }),
                                        ),
                                    );
                                    if let Variable::Shown(literal) = value {
                                        row = row.child(literal.to_owned())
                                    }
                                }
                            }
                            group = group.child(row);
                        }
                    }
                    fields = fields.child(group);
                }
                card = card.child(fields);
            }
            body = body.child(card)
        }
        body
    }
}
fn groups(c: &Container<'_>) -> [(&'static str, Fields); 3] {
    let mut runtime = selected_fields(
        c.spec,
        &[
            ("image", "Image"),
            ("imagePullPolicy", "Pull policy"),
            ("restartPolicy", "Restart policy"),
            ("targetContainerName", "Target"),
        ],
    );
    runtime.extend(selected_fields(
        c.status,
        &[
            ("imageID", "Image ID"),
            ("containerID", "Container ID"),
            ("started", "Started"),
        ],
    ));
    for (key, label) in [("state", "Current state"), ("lastState", "Previous state")] {
        for phase in ["waiting", "running", "terminated"] {
            let record = &c.status[key][phase];
            if record.is_object() {
                runtime.push((label.into(), phase.into()));
                for (field, title) in [
                    ("reason", "Reason"),
                    ("message", "Message"),
                    ("exitCode", "Exit code"),
                    ("signal", "Signal"),
                    ("startedAt", "Started at"),
                    ("finishedAt", "Finished at"),
                    ("containerID", "Container ID"),
                ] {
                    if !record[field].is_null() {
                        runtime.push((title.into(), formatted(&record[field])))
                    }
                }
            }
        }
    }
    let mut health = selected_fields(&c.spec["resources"], &[("claims", "Claims")]);
    for (key, label) in [("requests", "Requests"), ("limits", "Limits")] {
        if let Some(resources) = c.spec["resources"][key].as_object() {
            let description = resources
                .iter()
                .map(|(name, v)| format!("{name} {}", text(v)))
                .collect::<Vec<_>>()
                .join(" · ");
            if !description.is_empty() {
                health.push((label.into(), description))
            }
        }
    }
    health.extend(selected_fields(
        c.spec,
        &[
            ("resizePolicy", "Resize policy"),
            ("startupProbe", "Startup"),
            ("livenessProbe", "Liveness"),
            ("readinessProbe", "Readiness"),
            ("lifecycle", "Lifecycle"),
        ],
    ));
    let config = selected_fields(
        c.spec,
        &[
            ("command", "Command"),
            ("args", "Arguments"),
            ("workingDir", "Working directory"),
            ("ports", "Ports"),
            ("volumeMounts", "Mounts"),
            ("volumeDevices", "Devices"),
            ("securityContext", "Security context"),
            ("envFrom", "Environment sources"),
        ],
    );
    [
        ("Runtime", runtime),
        ("Resources and health", health),
        ("Configuration", config),
    ]
}

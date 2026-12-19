//! GKE discovery belongs to the account picker, separate from the active inventory.
use super::*;
use gpui_pods::live_protocol::gke::{Endpoint, Form, Project, projects};
use profile::{primary, warning};

pub(super) struct Picker {
    label: String,
    form: Form,
    project: Entity<Field>,
    location: Entity<Field>,
    cluster: Entity<Field>,
    projects: Vec<Project>,
    suggestions: Vec<usize>,
    show_projects: bool,
    show_endpoints: bool,
    project_error: bool,
    project_task: Option<Task<()>>,
    cluster_task: Option<Task<()>>,
    results_scroll: UniformListScrollHandle,
}

impl Picker {
    fn filter_projects(&mut self, cx: &App) {
        let q = self.project.read(cx).text.trim().to_lowercase();
        self.suggestions = self
            .projects
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                (q.is_empty()
                    || p.id.to_lowercase().contains(&q)
                    || p.name.to_lowercase().contains(&q))
                .then_some(i)
            })
            .collect();
    }

    fn set_fields(&self, cx: &mut App) {
        let (location, cluster) = self.form.details();
        self.location.update(cx, |f, cx| f.set(location, cx));
        self.cluster.update(cx, |f, cx| f.set(cluster, cx));
    }

    fn changed(&mut self, field: &Entity<Field>, cx: &mut App) {
        if field == &self.project {
            if self.form.project_changed(&field.read(cx).text) {
                self.cluster_task = None;
                self.set_fields(cx);
                self.filter_projects(cx);
                self.show_projects = !self.suggestions.is_empty();
                self.show_endpoints = false;
            }
        } else if field == &self.location || field == &self.cluster {
            self.form
                .details_changed(&self.location.read(cx).text, &self.cluster.read(cx).text);
        }
    }

    fn loading(&self) -> bool {
        self.cluster_task.is_some()
    }
}

impl Explorer {
    pub(in crate::workspace::connected) fn open_gke(
        &mut self,
        choice: Choice,
        cx: &mut Context<Self>,
    ) {
        if self.state.busy {
            return;
        }
        let Some(host) = self.state.host.clone() else {
            return;
        };
        let Some(account) = choice.command["account"].as_str() else {
            return;
        };
        let Some(entry) = self.state.chooser.directory.account(account) else {
            return;
        };
        let label = entry.title.clone();
        let form = Form::new(account);
        let project = cx.new(|cx| Field::form_input("Choose or enter a project ID", cx));
        let location = cx.new(|cx| Field::form_input("Location", cx));
        let cluster = cx.new(|cx| Field::form_input("Cluster name", cx));
        for field in [&project, &location, &cluster] {
            cx.observe(field, |this, field, cx| {
                if let Some(p) = this.state.chooser.cloud.as_mut() {
                    p.changed(&field, cx);
                    cx.notify();
                }
            })
            .detach();
        }
        let owner = project.clone();
        let task = cx.spawn(async move |weak, cx| {
            let result = host.call(choice.command).await.ok().and_then(projects);
            let _ = weak.update(cx, |this, cx| {
                let Some(p) = this
                    .state
                    .chooser
                    .cloud
                    .as_mut()
                    .filter(|p| p.project == owner)
                else {
                    return;
                };
                p.project_task = None;
                p.project_error = result.is_none() && !p.loading() && p.form.page.is_none();
                p.projects = result.unwrap_or_default();
                p.filter_projects(cx);
                cx.notify();
            });
        });
        self.state.notice = "";
        self.state.chooser.reset_panels();
        self.state.chooser.cloud = Some(Picker {
            label,
            form,
            project,
            location,
            cluster,
            projects: vec![],
            suggestions: vec![],
            show_projects: false,
            show_endpoints: false,
            project_error: false,
            project_task: Some(task),
            cluster_task: None,
            results_scroll: UniformListScrollHandle::new(),
        });
        cx.notify();
    }

    fn find_gke(&mut self, cx: &mut Context<Self>) {
        if self.state.busy {
            return;
        }
        let Some(host) = self.state.host.clone() else {
            return;
        };
        let Some(p) = self.state.chooser.cloud.as_mut() else {
            return;
        };
        if p.loading() {
            return;
        }
        let Some(request) = p.form.find() else { return };
        self.state.notice = "";
        p.project_error = false;
        p.show_projects = false;
        p.show_endpoints = false;
        p.set_fields(cx);
        p.results_scroll = UniformListScrollHandle::new();
        let owner = p.project.clone();
        p.cluster_task = Some(cx.spawn(async move |weak, cx| {
            let result = host.call(request.clone()).await.unwrap_or_default();
            let _ = weak.update(cx, |this, cx| {
                let Some(p) = this
                    .state
                    .chooser
                    .cloud
                    .as_mut()
                    .filter(|p| p.project == owner)
                else {
                    return;
                };
                p.cluster_task = None;
                p.form.finish(&request, result);
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn connect_gke(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.state.chooser.cloud.as_mut() else {
            return;
        };
        if !self.state.busy
            && !p.loading()
            && let Some(choice) = p.form.connect()
        {
            p.show_projects = false;
            p.show_endpoints = false;
            w.blur(cx);
            self.choose(choice, cx);
        }
    }

    fn gke_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.state.chooser.cloud.as_mut() else {
            return;
        };
        match e.keystroke.key.as_str() {
            "escape" if p.show_projects || p.show_endpoints => {
                p.show_projects = false;
                p.show_endpoints = false;
            }
            "down" if !p.projects.is_empty() && p.project.read(cx).focus.is_focused(w) => {
                p.show_projects = true;
            }
            "enter" if p.project.read(cx).focus.is_focused(w) => self.find_gke(cx),
            "enter"
                if p.location.read(cx).focus.is_focused(w)
                    || p.cluster.read(cx).focus.is_focused(w) =>
            {
                self.connect_gke(w, cx)
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn gke_rows(&self, suggestions: bool, count: usize, cx: &mut Context<Self>) -> Div {
        let id = if suggestions {
            "gke-projects"
        } else {
            "gke-clusters"
        };
        let list = uniform_list(
            id,
            count,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                let Some(p) = &this.state.chooser.cloud else {
                    return Vec::new();
                };
                range
                    .filter_map(|index| {
                        let (title, detail, symbol) = if suggestions {
                            let item = p.projects.get(*p.suggestions.get(index)?)?;
                            (&item.id, item.name.clone(), "Cloud")
                        } else {
                            let item = p.form.page.as_ref()?.clusters.get(index)?;
                            (
                                &item.name,
                                format!("{} · {}", item.location, item.status),
                                "Server",
                            )
                        };
                        let selected = !suggestions && p.form.selected == Some(index);
                        let button = row((id, index), title, &detail, Some(symbol), None)
                            .tab_stop(!this.state.busy)
                            .h(px(54.))
                            .overflow_hidden()
                            .when(selected, |el| el.bg(rgb(TINT)))
                            .on_click(cx.listener(move |this, _, w, cx| {
                                if this.state.busy {
                                    return;
                                }
                                let Some(p) = this.state.chooser.cloud.as_mut() else {
                                    return;
                                };
                                if suggestions {
                                    let Some(item) =
                                        p.suggestions.get(index).and_then(|i| p.projects.get(*i))
                                    else {
                                        return;
                                    };
                                    if p.form.project_changed(&item.id) {
                                        p.cluster_task = None;
                                    }
                                    p.project.update(cx, |f, cx| f.set(&item.id, cx));
                                    p.set_fields(cx);
                                    p.show_projects = false;
                                    w.focus(&p.project.read(cx).focus.clone(), cx);
                                } else {
                                    p.form.select(index);
                                    p.set_fields(cx);
                                }
                                p.show_endpoints = false;
                                cx.notify();
                            }));
                        Some(divider(div().h(px(55.)).overflow_hidden(), index).child(button))
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .size_full();
        let list = if let Some(p) = self.state.chooser.cloud.as_ref().filter(|_| !suggestions) {
            list.track_scroll(&p.results_scroll)
        } else {
            list
        };
        group()
            .mt_2()
            .h(px(2. + count.min(4) as f32 * 55.))
            .child(list)
    }

    pub(super) fn gke_form(&self, body: Div, p: &Picker, cx: &mut Context<Self>) -> Div {
        let busy = self.state.busy || p.loading();
        let back = control("back-connections", "Back to connections")
            .border_0()
            .bg(transparent_black())
            .text_color(rgb(ACCENT))
            .child(icon("ArrowLeft").text_color(rgb(ACCENT)))
            .child("Connections");
        let back = if self.state.busy {
            inactive(back)
        } else {
            back.on_click(cx.listener(|this, _, _, cx| {
                this.state.chooser.reset_panels();
                this.state.notice = "";
                cx.notify();
            }))
        };
        let mut content = column()
            .flex_shrink_0()
            .id("gke-form")
            .on_key_down(cx.listener(Self::gke_key))
            .child(line().child(back))
            .child(
                heading(div())
                    .mt_2()
                    .text_size(px(21.))
                    .line_height(px(29.))
                    .child("Google Kubernetes Engine"),
            )
            .child(
                div()
                    .mt(px(3.))
                    .mb(px(14.))
                    .text_color(rgb(MUTED))
                    .child(p.label.clone()),
            )
            .child(label("Project ID"));
        let find = control("gke-find", "Find clusters").child(if p.loading() {
            "Searching…"
        } else {
            "Find clusters"
        });
        let find = if busy || p.project.read(cx).text.trim().is_empty() {
            inactive(find)
        } else {
            find.on_click(cx.listener(|this, _, _, cx| this.find_gke(cx)))
        };
        // Unmount the input handlers too, including the field that submitted on Enter.
        let field = |input: &Entity<Field>, cx: &App| {
            if !self.state.busy {
                return input.clone().into_any_element();
            }
            line()
                .w_full()
                .h(px(28.))
                .px(px(8.))
                .border_1()
                .border_color(rgb(BORDER))
                .rounded(px(6.))
                .opacity(0.6)
                .child(div().truncate().child(input.read(cx).text.clone()))
                .into_any_element()
        };
        let mut project = line()
            .min_w_0()
            .flex_1()
            .gap_1()
            .child(div().min_w_0().flex_1().child(field(&p.project, cx)));
        if !p.projects.is_empty() {
            let toggle =
                control("project-list", "Choose project")
                    .px_1()
                    .child(icon(if p.show_projects {
                        "ChevronUp"
                    } else {
                        "ChevronDown"
                    }));
            project = project.child(if self.state.busy {
                inactive(toggle)
            } else {
                toggle.on_click(cx.listener(|this, _, _, cx| {
                    if let Some(p) = &mut this.state.chooser.cloud {
                        p.show_projects = !p.show_projects;
                        p.show_endpoints = false;
                        cx.notify();
                    }
                }))
            });
        }
        content = content.child(if self.width < 470. {
            column()
                .gap_1()
                .child(project.w_full().flex_none())
                .child(line().child(find))
        } else {
            line().child(project).child(find)
        });
        if p.show_projects {
            content = if p.suggestions.is_empty() {
                content.child(
                    div()
                        .mt_1()
                        .text_color(rgb(MUTED))
                        .child("No matching projects."),
                )
            } else {
                content.child(self.gke_rows(true, p.suggestions.len(), cx))
            };
        }
        if p.project_error || p.form.failed {
            let msg = if p.form.failed {
                "Could not list clusters."
            } else {
                "Could not list projects."
            };
            content = content.child(div().mt_2().child(warning(format!(
                "{msg} You can enter the project and cluster details manually."
            ))));
        }
        if let Some(page) = &p.form.page {
            if !page.unreachable.is_empty() {
                content = content.child(div().mt_2().child(warning(format!(
                    "Partial results. Unreachable locations include {}.",
                    page.unreachable.join(", ")
                ))));
            }
            content = if page.clusters.is_empty() {
                content.child(
                    div()
                        .mt_2()
                        .text_color(rgb(MUTED))
                        .child("No clusters found."),
                )
            } else {
                content.child(self.gke_rows(false, page.clusters.len(), cx))
            };
        }
        content = content.child(section(if p.form.selected.is_some() {
            "CLUSTER DETAILS"
        } else {
            "ENTER CLUSTER DETAILS"
        }));
        let inputs = line()
            .w_full()
            .gap_2()
            .child(
                column()
                    .flex_1()
                    .child(label("Location"))
                    .child(field(&p.location, cx)),
            )
            .child(
                column()
                    .flex_1()
                    .child(label("Cluster name"))
                    .child(field(&p.cluster, cx)),
            );
        let mut endpoint = column().flex_1().child(label("Endpoint"));
        let supported = p.form.endpoints();
        let name = |e| match e {
            Endpoint::Dns => "DNS",
            Endpoint::Ip => "IP",
        };
        let button = control("gke-endpoint", "Endpoint")
            .w_full()
            .justify_between()
            .child(if supported.is_empty() {
                "Unavailable"
            } else {
                name(p.form.endpoint())
            })
            .child(icon("ChevronDown"));
        endpoint = endpoint.child(if supported.len() < 2 || busy {
            inactive(button)
        } else {
            button.on_click(cx.listener(|this, _, _, cx| {
                if let Some(p) = &mut this.state.chooser.cloud {
                    p.show_endpoints = !p.show_endpoints;
                    p.show_projects = false;
                    cx.notify();
                }
            }))
        });
        let connect = primary("gke-connect", "Connect")
            .w_full()
            .justify_center()
            .child(icon("ArrowRight").text_color(rgb(WHITE)));
        let connect = if busy || !p.form.ready() {
            inactive(connect)
        } else {
            connect.on_click(cx.listener(|this, _, w, cx| this.connect_gke(w, cx)))
        };
        let mut manual = group().p_3().gap_2().child(inputs).child(
            line()
                .w_full()
                .gap_2()
                .items_end()
                .child(endpoint)
                .child(div().min_w_0().flex_1().child(connect)),
        );
        if supported.is_empty() {
            manual = manual.child(warning("No supported endpoint is enabled."));
        } else if p.show_endpoints {
            let mut options = group();
            for &ep in supported {
                options = options.child(
                    control(name(ep), name(ep))
                        .border_0()
                        .child(name(ep))
                        .when(p.form.endpoint() == ep, |el| el.child(icon("Check")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(p) = &mut this.state.chooser.cloud {
                                p.form.set_endpoint(ep);
                                p.show_endpoints = false;
                                cx.notify();
                            }
                        })),
                );
            }
            manual = manual.child(options);
        }
        body.child(content.child(manual))
    }
}

fn label(name: &'static str) -> Div {
    div()
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .mb(px(3.))
        .child(name)
}

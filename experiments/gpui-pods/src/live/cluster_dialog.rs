use super::*;
use gpui_pods::live_protocol::connections::Sharing;

fn target(entry: &Entry, id: impl Into<ElementId>) -> Stateful<Div> {
    let full = format!("{}\n{}", entry.title, entry.detail);
    column()
        .id(id)
        .tooltip(move |_, cx| cx.new(|_| Tip(full.clone())).into())
        .flex_1()
        .min_w_0()
        .child(
            heading(div())
                .truncate()
                .text_size(px(13.))
                .line_height(px(17.))
                .child(entry.title.clone()),
        )
        .when(!entry.detail.is_empty(), |el| {
            el.child(
                div()
                    .truncate()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(rgb(MUTED))
                    .child(entry.detail.clone()),
            )
        })
}

fn subtitle(title: &'static str) -> Div {
    heading(div())
        .text_size(px(11.))
        .line_height(px(16.))
        .text_color(rgb(MUTED))
        .child(title)
}

impl Explorer {
    pub(in crate::workspace) fn cluster_menu(
        &self,
        header: crate::WindowHeader,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let c = &self.state.clusters;
        let save = matches!(c.panel, Panel::Save);
        let width = (if save { 300_f32 } else { 346_f32 }).min((self.width - 24.).max(120.));
        let height = (self.height - 56.).clamp(90., 540.);
        let left = if self.width <= 680. {
            12.
        } else {
            header.cluster_left().min(self.width - width - 12.)
        };
        let mut panel = column()
            .id("cluster-popup")
            .track_focus(&c.focus)
            .absolute()
            .left(px(left))
            .top(px(crate::HEADER_HEIGHT - 2.))
            .w(px(width))
            .max_h(px(height))
            .bg(rgb(WHITE))
            .text_color(rgb(INK))
            .border_1()
            .border_color(rgb(LINE))
            .rounded(px(10.))
            .shadow_lg()
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.menu = None;
                this.state.clusters.contexts.clear();
                cx.notify()
            }));
        if save {
            let mut form = column().gap_2().child(self.name_field(cx));
            if !self.state.chooser.is_local() {
                form = form.child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(MUTED))
                        .child("Saved only in this tab until reload or sign out."),
                );
            }
            return panel
                .role(accesskit::Role::Dialog)
                .focus_label("Save connection", "dialog")
                .p(px(10.))
                .overflow_y_scroll()
                .child(self.form_footer(form, "Save connection", cx));
        }
        let directory = &self.state.chooser.directory;
        let current = directory.current(&c.active);
        let mut list = column()
            .id("cluster-options")
            .p_1()
            .overflow_y_scroll()
            .track_scroll(&c.scroll);
        let mut actions = column()
            .flex_shrink_0()
            .p_1()
            .border_t_1()
            .border_color(rgb(LINE));
        let mut first_saved = true;
        let mut first_context = true;
        for (i, item) in self.cluster_items().into_iter().enumerate() {
            let mut header = None;
            let entry = match item {
                Item::Current => Some(&current),
                Item::Saved(n) => {
                    if first_saved {
                        first_saved = false;
                        header = Some(if self.state.chooser.is_local() {
                            "SAVED CLUSTERS"
                        } else {
                            "SAVED IN THIS TAB"
                        });
                    }
                    Some(&directory.saved[n])
                }
                Item::Context(n) => {
                    if first_context {
                        first_context = false;
                        header = Some("KUBECONFIG CONTEXTS");
                    }
                    Some(&c.contexts[n])
                }
                _ => None,
            };
            let (symbol, label) = match item {
                Item::Save => ("Bookmark", "Save current cluster…"),
                Item::Manage => ("SlidersHorizontal", "Manage clusters…"),
                Item::Add => ("Plus", "Add cluster…"),
                Item::Disconnect => ("Unplug", "Disconnect"),
                _ => ("", ""),
            };
            let active = matches!(item, Item::Current);
            let name = entry
                .map(|e| format!("{} {}", e.title, e.detail))
                .unwrap_or_else(|| label.to_owned());
            if i == c.cursor {
                panel = panel.focus_label(name.clone(), "menu item");
            }
            let mut button = control(("cluster-item", i), name)
                .w_full()
                .border_0()
                .tab_stop(false)
                .role(if entry.is_some() {
                    accesskit::Role::MenuItemRadio
                } else {
                    accesskit::Role::MenuItem
                })
                .gap(px(7.))
                .when(i == c.cursor && !active, |el| el.bg(rgb(0xfff6ef)))
                .when(active, |el| el.bg(rgb(TINT)).text_color(rgb(ACCENT)));
            if let Some(entry) = entry {
                let icon_name = if entry.selection()["type"] == "local" {
                    "FileKey2"
                } else {
                    "Boxes"
                };
                button = button
                    .h(px(44.))
                    .child(icon(icon_name).text_color(rgb(if active { ACCENT } else { MUTED })))
                    .child(target(entry, ("cluster-option-label", i)))
                    .when(active, |el| el.child(icon("Check").text_color(rgb(ACCENT))));
            } else {
                button = button.child(icon(symbol)).child(label);
            }
            let button = if !active && c.pending.is_some() {
                inactive(button)
            } else {
                button
                    .on_click(cx.listener(move |this, _, _, cx| this.select_cluster_item(item, cx)))
            };
            if entry.is_some() {
                list = list.child(
                    column()
                        .flex_shrink_0()
                        .when_some(header, |el, h| {
                            el.child(subtitle(h).mt_2().ml_2().mb(px(3.)))
                        })
                        .child(button),
                );
            } else {
                actions = actions.child(button);
            }
        }
        panel
            .role(accesskit::Role::Menu)
            .aria_label("Clusters")
            .overflow_y_scroll()
            .child(list.min_h(px(52.)))
            .child(actions)
    }

    fn name_field(&self, cx: &App) -> Div {
        let c = &self.state.clusters;
        let mut field = column().flex_shrink_0().gap(px(3.)).child("Display name");
        if c.pending.is_some() {
            field = field.child(
                div()
                    .h(px(28.))
                    .px_2()
                    .truncate()
                    .text_color(rgb(MUTED))
                    .child(c.input.read(cx).text.clone()),
            );
        } else {
            field = field.child(c.input.clone());
        }
        field
    }

    fn form_footer(&self, mut form: Div, label: &'static str, cx: &mut Context<Self>) -> Div {
        let c = &self.state.clusters;
        if !c.error.is_empty() {
            form = form.child(warning(c.error));
        }
        let mut submit = if matches!(c.panel, Panel::Remove(_)) {
            control("cluster-submit", label)
                .text_color(rgb(0xa72935))
                .child(label)
        } else {
            primary("cluster-submit", label)
        };
        let mut cancel = control("cluster-cancel", "Cancel").child("Cancel");
        if c.pending.is_some() || self.state.busy {
            submit = inactive(submit);
        } else {
            submit = submit.on_click(cx.listener(|this, _, _, cx| this.submit_cluster(cx)));
        }
        if c.panel.modal() && (c.pending.is_some() || self.state.busy) {
            cancel = inactive(cancel);
        } else {
            cancel = cancel.on_click(cx.listener(|this, _, _, cx| this.dismiss_clusters(true, cx)));
        }
        form.child(line().flex_wrap().justify_end().child(cancel).child(submit))
    }

    fn manager_row(
        &self,
        entry: &Entry,
        index: usize,
        active: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let row = line()
            .px_2()
            .py(px(6.))
            .child(icon(if active { "Boxes" } else { "Bookmark" }).text_color(rgb(ACCENT)))
            .child(target(entry, ("cluster-row-label", index)));
        if active
            && self
                .state
                .chooser
                .directory
                .saved_entry(entry.selection())
                .is_none()
        {
            return row.child(
                control("save-current", "Save current cluster")
                    .child(icon("Bookmark"))
                    .child("Save")
                    .on_click(cx.listener(|this, _, _, cx| this.cluster_panel(Panel::Save, cx))),
            );
        }
        let edit = entry.clone();
        let remove = entry.clone();
        row.child(
            control(("edit-cluster", index), format!("Edit {}", entry.title))
                .border_0()
                .child(icon("Pencil"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.cluster_panel(Panel::Edit(edit.clone()), cx)
                })),
        )
        .child(
            control(("remove-cluster", index), format!("Remove {}", entry.title))
                .border_0()
                .child(icon("Trash2").text_color(rgb(0xa72935)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.cluster_panel(Panel::Remove(remove.clone()), cx)
                })),
        )
    }

    fn manager_list(&self, cx: &mut Context<Self>) -> Div {
        let active = &self.state.clusters.active;
        let directory = &self.state.chooser.directory;
        let current = directory.current(active);
        let mut list = column()
            .flex_shrink_0()
            .gap(px(5.))
            .child(subtitle("CURRENT CLUSTER"))
            .child(group().child(self.manager_row(&current, 0, true, cx)));
        let mut others = group();
        let mut count = 0;
        for entry in directory.saved.iter().filter(|e| e.selection() != active) {
            let row = self.manager_row(entry, count + 1, false, cx);
            others = others.child(divider(row, count));
            count += 1;
        }
        if count > 0 {
            list = list
                .child(subtitle("OTHER SAVED CLUSTERS").mt_2())
                .child(others);
        }
        let hint = if self.state.chooser.is_local() {
            "Changes apply only to your kubecmdr profile."
        } else {
            "Saved in this tab until reload or sign out."
        };
        list.child(
            line()
                .mt_2()
                .flex_wrap()
                .child(
                    div()
                        .flex_1()
                        .text_size(px(12.))
                        .text_color(rgb(MUTED))
                        .child(hint),
                )
                .child(
                    control("manager-add", "Add cluster")
                        .bg(rgb(ACCENT))
                        .border_color(rgb(ACCENT))
                        .text_color(rgb(WHITE))
                        .hover(|el| el.bg(rgb(0x883109)))
                        .child(icon("Plus").text_color(rgb(WHITE)))
                        .child("Add cluster")
                        .on_click(cx.listener(|this, _, _, cx| this.cluster_panel(Panel::Add, cx))),
                ),
        )
    }

    pub(in crate::workspace::connected::connections) fn check_edit_storage(
        &mut self,
        cx: &mut Context<Self>,
    ) {
        let c = &self.state.clusters;
        let Panel::Edit(entry) = &c.panel else {
            return;
        };
        let Some(source) = entry.selection()["source"].as_str().map(str::to_owned) else {
            return;
        };
        let Some(host) = self.state.host.clone() else {
            return;
        };
        let setup = &mut self.state.chooser.setup;
        setup.sharing.clear();
        let request = json!({"type":"oidcInfo","source":source,"context":c.context});
        setup.scan = Some(cx.spawn(async move |weak, cx| {
            let status = match host.operation(request).await {
                Ok(info) if info["type"] == "oidcInfo" && info["state"] == "none" => Ok(None),
                Ok(info) => Sharing::parse(&info).map(Some).ok_or(()),
                Err(code) if code == "unsupported_auth" => Ok(None),
                _ => Err(()),
            };
            let _ = weak.update(cx, |this, cx| {
                this.state.chooser.setup.sharing.insert(source, status);
                cx.notify()
            });
        }));
    }

    fn edit_form(&self, entry: &Entry, edit: bool, cx: &mut Context<Self>) -> Div {
        let mut form = column()
            .flex_shrink_0()
            .gap_2()
            .child(subtitle(if edit {
                "EDIT CLUSTER"
            } else {
                "REMOVE CLUSTER?"
            }))
            .child(
                line()
                    .rounded(px(8.))
                    .p_2()
                    .bg(rgb(BG))
                    .child(target(entry, "cluster-confirmation-label")),
            );
        if !edit {
            let text = "Only this saved entry will be removed. Your connection, credentials and files stay intact.";
            return self.form_footer(form.child(text), "Remove cluster", cx);
        }
        form = form.child(self.name_field(cx));
        let c = &self.state.clusters;
        let contexts = self.state.chooser.directory.contexts(entry.selection());
        if !contexts.is_empty() {
            form = form.child("Context").child(
                control("edit-context", "Context")
                    .w_full()
                    .child(div().flex_1().truncate().child(c.context.clone()))
                    .child(icon("ChevronDown"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.state.clusters.pending.is_none() && !this.state.busy {
                            this.state.clusters.expanded = !this.state.clusters.expanded;
                            cx.notify()
                        }
                    })),
            );
            if c.expanded {
                let mut options = column()
                    .id("edit-contexts")
                    .max_h(px(160.))
                    .overflow_y_scroll()
                    .border_1()
                    .border_color(rgb(LINE))
                    .rounded_md();
                // Keep the original value selectable when the file changed
                // since this entry was saved. Renaming alone must not retarget it.
                let original = entry.selection()["context"]
                    .as_str()
                    .filter(|name| !contexts.iter().any(|e| e.title == *name));
                let names = original
                    .into_iter()
                    .chain(contexts.iter().map(|e| e.title.as_str()));
                for (i, context) in names.enumerate() {
                    let name = context.to_owned();
                    options = options.child(
                        control(("change-context", i), name.clone())
                            .border_0()
                            .w_full()
                            .child(div().flex_1().truncate().child(name.clone()))
                            .when(name == c.context, |el| el.child(icon("Check")))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.state.busy || this.state.clusters.pending.is_some() {
                                    return;
                                }
                                this.state.clusters.context = name.clone();
                                this.state.clusters.expanded = false;
                                this.check_edit_storage(cx);
                                cx.notify()
                            })),
                    );
                }
                form = form.child(options);
            }
            form = form.child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(MUTED))
                    .child("Changing the saved context leaves the current connection open."),
            );
        }
        if let Some(source) = entry.selection()["source"].as_str() {
            form = self.storage(form, source, 0, cx);
        }
        self.form_footer(form, "Save changes", cx)
    }

    pub(in crate::workspace) fn cluster_dialog(&self, cx: &mut Context<Self>) -> Option<Div> {
        let c = &self.state.clusters;
        let mut content = match &c.panel {
            Panel::Manage => self.manager_list(cx),
            Panel::Edit(entry) => self.edit_form(entry, true, cx),
            Panel::Remove(entry) => self.edit_form(entry, false, cx),
            Panel::Add => {
                let body = column().flex_shrink_0();
                if let Some(list) = &self.state.chooser.cloud {
                    self.gke_form(body, list, cx)
                } else {
                    self.directory(body, cx)
                }
            }
            _ => return None,
        };
        if !self.state.notice.is_empty() {
            content = content.child(
                line()
                    .mt_2()
                    .flex_wrap()
                    .child(warning(self.state.notice))
                    .when(self.state.chooser.setup.attempt.is_some(), |el| {
                        el.child(
                            control("stop-login", "Cancel sign-in")
                                .child("Cancel sign-in")
                                .on_click(cx.listener(|this, _, _, cx| this.cancel_login(cx))),
                        )
                    }),
            );
        }
        let title = if self.adding_cluster() {
            "Add cluster"
        } else {
            "Manage clusters"
        };
        let dismiss = control("dismiss-manager", "Close")
            .border_0()
            .child(icon("X"));
        let dismiss = if self.state.busy || c.pending.is_some() {
            inactive(dismiss)
        } else {
            dismiss.on_click(cx.listener(|this, _, _, cx| this.dismiss_clusters(false, cx)))
        };
        let width = (self.width - 24.).clamp(170., 528.);
        let dialog = column()
            .id("cluster-manager")
            .track_focus(&c.focus)
            .role(accesskit::Role::Dialog)
            .aria_label(title)
            .w(px(width))
            .max_h(px((self.height - 32.).clamp(130., 780.)))
            .bg(rgb(WHITE))
            .rounded(px(12.))
            .border_1()
            .border_color(rgb(LINE))
            .shadow_lg()
            .px(px(16.))
            .pb(px(14.))
            .occlude()
            .child(
                line()
                    .pt(px(10.))
                    .pb(px(6.))
                    .justify_between()
                    .child(heading(div()).text_size(px(18.)).child(title))
                    .child(dismiss),
            )
            .child(
                column()
                    .id("manager-content")
                    .overflow_y_scroll()
                    .child(content),
            )
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.dismiss_clusters(true, cx)));
        Some(
            column()
                .absolute()
                .inset_0()
                .items_center()
                .justify_center()
                .bg(rgba(0x30232a55))
                .occlude()
                .child(dialog),
        )
    }
}

//! Clipboard feedback belongs to the displayed snapshot. The fallback selects
//! the original document, independent of filters and the virtualized rows.
use super::*;

#[derive(Default)]
pub(super) enum CopyStatus {
    #[default]
    Idle,
    #[cfg(target_family = "wasm")]
    Pending(Request),
    #[cfg(target_family = "wasm")]
    Selected,
    Copied,
}

impl CopyStatus {
    fn message(&self) -> Option<&'static str> {
        match self {
            Self::Idle => None,
            Self::Copied => Some("YAML copied"),
            #[cfg(target_family = "wasm")]
            Self::Pending(_) => Some("Copying…"),
            #[cfg(target_family = "wasm")]
            Self::Selected => Some("YAML selected. Use your keyboard to copy it."),
        }
    }

    pub(super) fn selected(&self) -> bool {
        #[cfg(target_family = "wasm")]
        if matches!(self, Self::Selected) {
            return true;
        }
        false
    }
}

impl Explorer {
    pub(in crate::workspace::connected) fn yaml_copy_focus(
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> FocusHandle {
        let focus = cx.focus_handle().tab_index(0).tab_stop(true);
        #[cfg(target_family = "wasm")]
        {
            cx.on_blur(&focus, w, |this, _, cx| this.clear_yaml_selection(cx))
                .detach();
            let window = w
                .window_handle()
                .downcast::<Self>()
                .expect("explorer window");
            let mut app = cx.to_async();
            crate::adapter::observe_copy(move || {
                window
                    .update(&mut app, |this, w, cx| {
                        let panel = this.state.panel.as_ref()?;
                        if this.state.editor.is_some() {
                            return None;
                        }
                        #[cfg(feature = "pod-files")]
                        if panel.tab == "Files" {
                            return panel.files.as_ref()?.read(cx).selected_text(w, cx);
                        }
                        #[cfg(not(feature = "pod-files"))]
                        let _ = cx;
                        if let Some(text) = this.selected_text(w) {
                            return Some(text);
                        }
                        if !panel.yaml_copy.selected()
                            || panel.tab != "YAML"
                            || !this.state.yaml_copy_focus.is_focused(w)
                            || !this.state.yaml_copy_focus.is_rendered(w)
                        {
                            return None;
                        }
                        Some(panel.data.details.value.as_ref()?.yaml().to_owned())
                    })
                    .ok()
                    .flatten()
            });
        }
        #[cfg(not(target_family = "wasm"))]
        let _ = w;
        focus
    }

    #[cfg(target_family = "wasm")]
    pub(in crate::workspace::connected) fn clear_yaml_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(panel) = &mut self.state.panel
            && matches!(
                panel.yaml_copy,
                CopyStatus::Pending(_) | CopyStatus::Selected
            )
        {
            panel.yaml_copy = CopyStatus::Idle;
            cx.notify();
        }
    }

    fn copy_yaml(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = self.state.panel.as_mut() else {
            return;
        };
        if panel.tab != "YAML" || self.state.editor.is_some() {
            return;
        }
        let Some(snapshot) = &panel.data.details.value else {
            return;
        };
        w.focus(&self.state.yaml_copy_focus, cx);
        #[cfg(not(target_family = "wasm"))]
        {
            cx.write_to_clipboard(ClipboardItem::new_string(snapshot.yaml().to_owned()));
            panel.yaml_copy = CopyStatus::Copied;
        }
        #[cfg(target_family = "wasm")]
        {
            // Start the write inside the user gesture. Retain only the promise
            // while permission is pending, never a second copy of the snapshot.
            let write = crate::adapter::copy_text(snapshot.yaml());
            let token = Rc::new(());
            let expected = token.clone();
            let task = cx.spawn(async move |weak, cx| {
                let copied = write.await.is_ok();
                let _ = weak.update(cx, |this, cx| {
                    let Some(panel) = this.state.panel.as_mut() else {
                        return;
                    };
                    if let CopyStatus::Pending(request) = &panel.yaml_copy
                        && Rc::ptr_eq(&request.token, &expected)
                    {
                        panel.yaml_copy = if copied {
                            CopyStatus::Copied
                        } else {
                            CopyStatus::Selected
                        };
                        cx.notify();
                    }
                });
            });
            panel.yaml_copy = CopyStatus::Pending(Request { token, _task: task });
        }
        cx.notify();
    }

    pub(super) fn yaml_actions(&self, panel: &Panel, cx: &mut Context<Self>) -> Div {
        let action = |id, label: &'static str, image| {
            control(id, label)
                .child(icon(image))
                .when(self.width > 680., |el| el.child(label))
        };
        let editable = self.can_edit_yaml();
        let tools = line()
            .flex_wrap()
            .gap(px(10.))
            .when(editable, |el| {
                el.child(
                    action("edit-yaml", "Edit YAML", "Pencil")
                        .track_focus(&panel.edit_trigger)
                        .on_click(cx.listener(|this, _, w, cx| this.open_editor(w, cx))),
                )
            })
            .child(
                action("copy-yaml", "Copy YAML", "Copy")
                    .track_focus(&self.state.yaml_copy_focus)
                    .on_click(cx.listener(|this, _, w, cx| this.copy_yaml(w, cx))),
            )
            .when_some(panel.yaml_copy.message(), |el, msg| {
                el.child(
                    div()
                        .id("yaml-copy-status")
                        .role(accesskit::Role::Status)
                        .aria_label(msg)
                        .min_w_0()
                        .child(msg),
                )
            });
        column()
            .flex_shrink_0()
            .px_3()
            .py_2()
            .gap(px(6.))
            .child(tools)
            .when(!self.state.editable, |el| {
                el.child(
                    div()
                        .text_color(rgb(MUTED))
                        .child("YAML editing is unavailable in this session."),
                )
            })
    }
}

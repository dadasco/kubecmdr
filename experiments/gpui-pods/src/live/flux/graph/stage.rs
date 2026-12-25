use super::*;
use gpui_pods::status::{Status, Tone};
#[path = "paint.rs"]
mod paint;

impl Explorer {
    pub(super) fn graph_stage(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let view = self.state.flux.as_ref().unwrap();
        let s = view.graph.as_ref().unwrap();
        let (width, height) = s.size;
        let visible = s.diagram.visible(&s.camera, width, height);
        let mut stage=div().id("graph-stage").track_focus(&view.focus).relative().w_full().h(px(height)).min_h_0()
            .overflow_hidden().bg(rgb(BG)).role(accesskit::Role::Group).aria_label("Resource graph. Arrow keys move, Enter inspects, Space expands, plus and minus zoom.")
            ;
        stage = stage.on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
            let Some(s) = this.graph_mut() else {
                return;
            };
            if s.picker.is_some() {
                return;
            }
            let p = e.position - s.bounds.get().origin;
            let delta = e.delta.pixel_delta(px(28.));
            s.zoom(
                (f32::from(delta.y) * 0.0025).clamp(-0.7, 0.7).exp(),
                f32::from(p.x),
                f32::from(p.y),
            );
            cx.stop_propagation();
            cx.notify();
        }));
        stage = stage
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                let Some(s) = this.graph_mut() else {
                    return;
                };
                if !e.dragging() {
                    s.drag = None;
                    return;
                }
                if let Some((origin, camera)) = s.drag {
                    s.fit = false;
                    s.camera.x = camera.x + f32::from(e.position.x - origin.x);
                    s.camera.y = camera.y + f32::from(e.position.y - origin.y);
                    s.camera.constrain(&s.diagram, s.size.0, s.size.1);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    if let Some(s) = this.graph_mut() {
                        s.drag = None;
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    if let Some(s) = this.graph_mut() {
                        s.drag = None;
                    }
                }),
            );
        stage = stage.child(
            div()
                .absolute()
                .size_full()
                .id("pan")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, e: &MouseDownEvent, w, cx| {
                        if let Some(view) = &mut this.state.flux
                            && let Some(s) = &mut view.graph
                        {
                            s.picker = None;
                            w.focus(&view.focus, cx);
                            s.drag = Some((e.position, s.camera));
                            cx.notify();
                        }
                    }),
                )
                .child(paint::connections(s, &visible)),
        );
        for i in visible {
            stage = stage.child(self.resource_card(s, i, cx));
        }
        let mut zoom = line().absolute().bottom(px(10.)).left(px(10.)).gap_1();
        for (id, name, factor) in [
            ("Zoom out", "Minus", 0.8),
            ("Zoom in", "Plus", 1.25),
            ("Fit view", "Maximize", 0.),
        ] {
            zoom = zoom.child(
                control(id, id)
                    .px_1()
                    .child(icon(name))
                    .tooltip(move |_, cx| cx.new(|_| Tip(id.into())).into())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(s) = this.graph_mut() {
                            s.picker = None;
                            if factor == 0. {
                                s.fit = true;
                            } else {
                                s.zoom(factor, s.size.0 / 2., s.size.1 / 2.);
                            }
                            cx.notify();
                        }
                    })),
            );
        }
        stage = stage.child(zoom);
        if width > 430. && height > 180. {
            stage = stage.child(paint::minimap(s, cx));
        }
        if let Some(choice) = s.picker {
            stage = stage.child(self.graph_options(s, choice, cx));
        }
        stage
    }

    fn resource_card(&self, s: &Session, index: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let card = &s.diagram.cards[index];
        let item = &s.graph.items[card.item];
        let row = &item.node.row;
        let uid = row.uid.clone();
        let group = card.group.map(|g| &s.graph.groups[g]);
        let current = s
            .cursor
            .as_ref()
            .and_then(|uid| s.graph.index(uid))
            .is_some_and(|i| s.diagram.positions[i] == index);
        let selected = self
            .inv
            .selected()
            .is_some_and(|i| self.inv.entry(i).row.uid == uid);
        let dimmed = s.filter.active() && !s.highlighted[index];
        let color = if current || selected {
            ACCENT
        } else if item.scope == Scope::External {
            0xa18f87
        } else {
            BORDER
        };
        let scale = s.camera.scale;
        let (left, top) = s.camera.screen(card.x(), card.y());
        let kind = group.map_or(item.kind.as_str(), |g| g.label);
        let label = group.map_or_else(|| row.name.clone(), |g| format!("× {}", g.members.len()));
        let status = group.map_or_else(|| item.status(), |g| g.summary.as_str());
        let tone = group.map_or_else(|| Status::phase(status).tone(), |g| g.tone);
        let scope = if group.is_some() {
            "Expand"
        } else if item.release.is_some() {
            "Release"
        } else {
            match item.scope {
                Scope::Descendant => "Descendant",
                Scope::External => "External",
                Scope::Applied => "Applied",
            }
        };
        let open = group.is_some() || item.inspectable;
        let mut el = column()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(CARD_W * scale))
            .h(px(CARD_H * scale))
            .justify_center()
            .gap(px(3. * scale))
            .px(px(12. * scale))
            .rounded(px(9. * scale))
            .overflow_hidden()
            .whitespace_nowrap()
            .bg(rgb(if group.is_some() { 0xfff6ee } else { WHITE }))
            .text_color(rgb(MUTED))
            .text_size(px(13. * scale))
            .border_color(rgb(color))
            .border(if current || selected { px(2.) } else { px(1.) })
            .when(scale >= 0.65, |el| el.shadow_sm())
            .id(SharedString::from(format!("graph-card:{uid}")))
            .role(accesskit::Role::Button)
            .aria_label(format!("{kind} {label} {status} {scope}"))
            .when(dimmed, |el| el.opacity(0.38))
            .when(open, |el| {
                let uid = uid.clone();
                el.cursor_pointer()
                    .hover(|el| el.border_color(rgb(ACCENT)).opacity(1.))
                    .on_click(
                        cx.listener(move |this, _, w, cx| this.graph_card(&uid, false, w, cx)),
                    )
            });
        let release = item.expandable;
        let mut title = line().w_full().child(
            clipped_label("kind", kind)
                .font_weight(FontWeight::SEMIBOLD)
                .flex_1()
                .text_color(rgb(INK)),
        );
        if group.is_some() {
            title = title.child(icon("ChevronRight").size(px(16. * scale)));
        } else if item.group.is_some() || release {
            let pending = s.pending.contains_key(&Some(uid.clone()))
                || (s.open.contains(&uid)
                    && !s.releases.contains_key(&uid)
                    && !s.errors.contains_key(&uid));
            let locked = s.selected_item().is_some_and(|it| {
                if release {
                    it.release.as_deref() == Some(&uid)
                } else {
                    it.group == item.group
                }
            });
            let expanded = item.group.is_some() || s.open.contains(&uid);
            let action = if locked {
                "Selected"
            } else if pending {
                "Cancel"
            } else if expanded {
                "Collapse"
            } else {
                "Expand"
            };
            let target = uid.clone();
            title = title.child(
                line()
                    .id("disclose")
                    .role(accesskit::Role::Button)
                    .aria_label(format!("{action} {label}"))
                    .rounded_sm()
                    .bg(rgb(TINT))
                    .px_1()
                    .text_color(rgb(ACCENT))
                    .cursor_pointer()
                    .when(locked, |el| el.cursor_default().opacity(0.65))
                    .child(action)
                    .child(
                        icon(if expanded {
                            "ChevronDown"
                        } else {
                            "ChevronRight"
                        })
                        .size(px(12. * scale)),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| {
                        cx.stop_propagation();
                        this.graph_card(&target, true, w, cx);
                    })),
            );
        } else {
            title = title.child(
                div()
                    .text_size(px(11. * scale))
                    .text_color(rgb(if item.scope == Scope::Applied {
                        ACCENT
                    } else {
                        MUTED
                    }))
                    .child(scope),
            );
        }
        let mut identity = row
            .namespace
            .as_deref()
            .unwrap_or("Cluster scope")
            .to_owned();
        if release
            && s.releases
                .get(&uid)
                .is_some_and(|r| r.is_empty() && r.issues.is_empty() && !r.truncated)
        {
            identity.push_str(" · Empty inventory");
        }
        if let Some(release) = item.release.as_deref().and_then(|id| s.graph.get(id)) {
            identity.push_str(" · ");
            identity.push_str(&release.node.row.name);
        }
        let mut health = line().min_w_0().w_full().overflow_hidden();
        if scale >= 0.78 && group.is_none() {
            health = health.child(colored_badge(status, tone, None)).when_some(
                item.node.reason.as_deref().filter(|r| *r != status),
                |el, r| el.child(clipped_label("reason", r)),
            );
        } else {
            health = health.child(
                clipped_label("health", status)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(paint::color(tone))),
            );
        }
        el = el
            .child(title)
            .child(
                clipped_label("label", &label)
                    .text_size(px(16. * scale))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(INK)),
            )
            .child(clipped_label("scope", &identity))
            .child(health);
        if scale < 0.7 || group.is_some() {
            let tooltip = format!("{kind} {label} · {identity} · {status}");
            el = el.tooltip(move |_, cx| cx.new(|_| Tip(tooltip.clone())).into());
        }
        el
    }
}

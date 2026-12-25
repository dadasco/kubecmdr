use super::*;

pub(super) fn color(tone: Tone) -> u32 {
    match tone {
        Tone::Bad => 0xa22d1e,
        Tone::Good => GREEN,
        Tone::Unknown => MUTED,
        Tone::Warning => 0x854900,
    }
}

// Keep drawing work proportional to the viewport. Dense inventories can
// contain thousands of coincident lines into the same visible Service.
pub(super) fn connections(s: &Session, visible: &[usize]) -> Div {
    let (width, height) = s.size;
    let camera = s.camera;
    let z = camera.scale;
    let geometry = s.bounds.clone();
    let mut paths = Vec::new();
    let mut labels = Vec::new();
    let mut seen = HashSet::new();
    let mut occupied = HashSet::new();
    let mut overflow = false;
    'cards: for &index in visible {
        for &id in &s.diagram.cards[index].links {
            if !seen.insert(id) {
                continue;
            }
            if paths.len() >= 2048 {
                overflow = true;
                break 'cards;
            }
            let edge = &s.diagram.links[id];
            let from = &s.diagram.cards[edge.from];
            let to = &s.diagram.cards[edge.to];
            // Keep selector and owner links distinct at a shared endpoint.
            let lane = match edge.relation {
                Relation::Owner => -13.,
                Relation::Selects => 13.,
                Relation::RoutesTo => 4.,
                Relation::Reads => 22.,
            };
            let port = CARD_H * 0.5 + lane;
            let (x1, y1) = camera.screen(from.x() + CARD_W, from.y() + port);
            let (x2, y2) = camera.screen(to.x(), to.y() + port);
            let dim = s.filter.active() && !s.highlighted[edge.from] && !s.highlighted[edge.to];
            let stroke = if dim {
                BORDER
            } else if edge.relation == Relation::Owner {
                ACCENT
            } else {
                0x779099
            };
            let bend = x1 + 52. * z;
            let x = (x1 + 27. * z).clamp(-width, 2. * width);
            let y = if (y1 - y2).abs() < 4. {
                y1 - 10. * z
            } else {
                (y1 + y2) * 0.5
            };
            let y1 = y1.clamp(-height, 2. * height);
            let y2 = y2.clamp(-height, 2. * height);
            if z >= 0.58
                && x >= 0.
                && x <= width
                && y >= 0.
                && y <= height
                && occupied.insert(((x / 68.) as i32, (y / 24.) as i32))
            {
                let label = edge.label();
                labels.push(
                    div()
                        .absolute()
                        .left(px(bend - 50. * z))
                        .top(px(y - 9. * z))
                        .w(px(100. * z))
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .px(px(3.))
                                .bg(rgb(BG))
                                .text_size(px(12. * z))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(if dim { MUTED } else { INK }))
                                .child(label),
                        ),
                );
            }
            paths.push((
                x1.clamp(-width, width * 2.),
                y1,
                x2.clamp(-width, width * 2.),
                y2,
                stroke,
                lane,
            ));
        }
    }
    let background = canvas(
        |_, _, _| (),
        move |bounds, _, w, _| {
            geometry.set(bounds);
            let point_at = |x: f32, y: f32| bounds.origin + point(px(x), px(y));
            for (x1, y1, x2, y2, stroke, lane) in paths {
                let mut path = PathBuilder::stroke(px((z * 1.65).max(1.)));
                let bend = x1 + (52. + lane) * z;
                path.move_to(point_at(x1, y1));
                path.line_to(point_at(bend, y1));
                if x1 >= x2 {
                    let middle = y1 + (CARD_H * 0.5 + 14. - lane) * z;
                    path.line_to(point_at(bend, middle));
                    path.line_to(point_at(x2 - 22. * z, middle));
                    path.line_to(point_at(x2 - 22. * z, y2));
                } else {
                    path.line_to(point_at(bend, y2));
                }
                path.line_to(point_at(x2, y2));
                path.move_to(point_at(x2 - 6. * z, y2 - 4. * z));
                path.line_to(point_at(x2, y2));
                path.line_to(point_at(x2 - 6. * z, y2 + 4. * z));
                if let Ok(path) = path.build() {
                    w.paint_path(path, rgb(stroke));
                }
            }
        },
    )
    .size_full();
    div()
        .relative()
        .size_full()
        .child(background)
        .children(labels)
        .when(overflow, |el| {
            el.child(
                div()
                    .absolute()
                    .top_0()
                    .bg(rgb(TINT))
                    .text_color(rgb(ACCENT))
                    .child("Some connections hidden at this scale"),
            )
        })
}

pub(super) fn minimap(s: &Session, cx: &mut Context<Explorer>) -> Stateful<Div> {
    let d = &s.diagram;
    let scale = (132. / d.width.max(1.)).min(74. / d.height.max(1.));
    let x = (144. - d.width * scale) * 0.5;
    let y = (86. - d.height * scale) * 0.5;
    let step = d.cards.len().div_ceil(1024).max(1);
    let points: Vec<_> = d
        .cards
        .iter()
        .step_by(step)
        .map(|c| {
            let tone = c.group.map_or_else(
                || Status::phase(s.graph.items[c.item].status()).tone(),
                |g| s.graph.groups[g].tone,
            );
            (x + c.x() * scale, y + c.y() * scale, color(tone))
        })
        .collect();
    let (width, height) = s.size;
    let (a, b) = s.camera.world(0., 0.);
    let (c, e) = s.camera.world(width, height);
    let left = (x + a * scale).clamp(0., 142.);
    let top = (y + b * scale).clamp(0., 84.);
    let right = (x + c * scale).clamp(left + 2., 144.);
    let bottom = (y + e * scale).clamp(top + 2., 86.);
    let bounds = s.bounds.clone();
    div()
        .absolute()
        .id("map")
        .bottom(px(10.))
        .right(px(10.))
        .w(px(144.))
        .h(px(86.))
        .bg(rgb(WHITE))
        .border_1()
        .border_color(rgb(LINE))
        .rounded_md()
        .overflow_hidden()
        .occlude()
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                let p = event.position - bounds.get().origin;
                if let Some(s) = this.graph_mut() {
                    s.fit = false;
                    s.camera.x =
                        width * 0.5 - (f32::from(p.x) - width + 154. - x) / scale * s.camera.scale;
                    s.camera.y =
                        height * 0.5 - (f32::from(p.y) - height + 96. - y) / scale * s.camera.scale;
                    s.camera.constrain(&s.diagram, width, height);
                    cx.notify();
                }
            }),
        )
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, w, _| {
                    for (x, y, color) in points {
                        w.paint_quad(fill(
                            Bounds::new(
                                bounds.origin + point(px(x), px(y)),
                                size(px((CARD_W * scale).max(2.)), px((CARD_H * scale).max(1.))),
                            ),
                            rgb(color),
                        ));
                    }
                    let view = Bounds::new(
                        bounds.origin + point(px(left), px(top)),
                        size(px(right - left), px(bottom - top)),
                    );
                    w.paint_quad(
                        fill(view, rgba(0xffcc882a))
                            .border_widths(px(1.))
                            .border_color(rgb(ACCENT)),
                    );
                },
            )
            .size_full(),
        )
}

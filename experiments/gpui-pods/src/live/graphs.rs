//! Pointer and keyboard inspection for both live and cloud trend lines.
use super::{cloud::Target, *};
use crate::adapter::timestamp;
use gpui_pods::inventory::usage::amount;
use std::rc::Rc;

pub(super) fn trend<const N: usize, V: Target<N>>(
    view: &V,
    focus: &FocusHandle,
    index: usize,
    base: Div,
    (label, unit, color): (&'static str, &'static str, u32),
    cx: &mut Context<Explorer>,
) -> Stateful<Div> {
    let data = view.chart_data();
    let segments = data.segments(index);
    let selected = view
        .source()
        .cursor
        .filter(|(i, _)| *i == index)
        .and_then(|(_, at)| data.history.iter().find(|p| p.checked == at));
    let marker = selected.map(|p| data.position(p.checked));
    let point_to_read = selected.copied().unwrap_or_else(|| data.latest());
    let amount_read = point_to_read.values[index]
        .map_or_else(|| "No data".to_owned(), |v| format!("{} {unit}", amount(v)));
    let caption = if segments.is_empty() {
        "No samples".to_string()
    } else if selected.is_some() {
        format!("{} · {amount_read}", timestamp(point_to_read.checked))
    } else if data.history.len() == 1 {
        "First reading".to_string()
    } else {
        let peak = data
            .history
            .iter()
            .filter_map(|p| p.values[index])
            .fold(0., f64::max);
        format!("Peak · {} {unit}", amount(peak))
    };
    let geometry = Rc::new(std::cell::Cell::new(None::<Bounds<Pixels>>));
    let bounds_for_mouse = geometry.clone();
    let card = base
        .id(("metric-trend", index))
        .role(accesskit::Role::Group)
        .aria_label(format!("{label} · {caption}"));
    if segments.is_empty() {
        return card;
    }
    let card = card
        .track_focus(focus)
        .tab_index(0)
        .on_mouse_down_out(cx.listener(move |this, _, _, cx| {
            if V::active(this).is_some_and(|v| v.clear_chart(index)) {
                cx.notify();
            }
        }))
        .focus_visible(|e| e.border_color(rgb(ACCENT)))
        .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
            let Some(view) = V::active(this) else {
                return;
            };
            let Some(b) = bounds_for_mouse.get() else {
                return;
            };
            let fraction = f32::from(event.position.x - b.left() - px(3.))
                / f32::from((b.size.width - px(6.)).max(px(1.)));
            let cursor = view
                .chart_data()
                .nearest(fraction)
                .map(|p| (index, p.checked));
            view.source_mut().keyboard_cursor = false;
            if cursor != view.source().cursor {
                view.source_mut().cursor = cursor;
                cx.notify()
            }
        }))
        .on_hover(cx.listener(move |this, hover: &bool, _, cx| {
            if !*hover
                && let Some(view) = V::active(this)
                // GPUI ends hover when a key activates keyboard focus.
                && !view.source().keyboard_cursor
                && view.source().cursor.is_some_and(|(i, _)| i == index)
            {
                view.source_mut().cursor = None;
                cx.notify()
            }
        }))
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
            let Some(view) = V::active(this) else {
                return;
            };
            let history = &view.chart_data().history;
            let Some(last) = history.len().checked_sub(1) else {
                return;
            };
            let selection = view
                .source()
                .cursor
                .filter(|(i, _)| *i == index)
                .and_then(|(_, at)| history.iter().position(|p| p.checked == at));
            let current = selection.unwrap_or(last);
            let next = match event.keystroke.key.as_str() {
                "escape" | "tab" => {
                    if selection.is_none() {
                        return;
                    }
                    view.clear_chart(index);
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation()
                    }
                    cx.notify();
                    return;
                }
                "left" | "down" => current.saturating_sub(1),
                "right" | "up" => (current + 1).min(last),
                "home" => 0,
                "end" => last,
                _ => return,
            };
            let time = history[next].checked;
            view.source_mut().cursor = Some((index, time));
            view.source_mut().keyboard_cursor = true;
            cx.stop_propagation();
            cx.notify()
        }));
    card.child(
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                geometry.set(Some(bounds));
                if let Some(at) = marker {
                    let top = point(
                        bounds.left() + px(3.) + (bounds.size.width - px(6.)) * at,
                        bounds.top(),
                    );
                    window.paint_quad(fill(
                        Bounds::new(top, size(px(1.), bounds.size.height)),
                        rgb(MUTED),
                    ));
                }
                for n in 0..=2 {
                    let origin = point(
                        bounds.left(),
                        bounds.top() + (bounds.size.height - px(1.)) * (n as f32 / 2.),
                    );
                    window.paint_quad(fill(
                        Bounds::new(origin, size(bounds.size.width, px(1.))),
                        rgb(LINE),
                    ));
                }
                for segment in segments {
                    let mut path = PathBuilder::stroke(px(2.));
                    for (i, (x, y)) in segment.iter().enumerate() {
                        let at = point(
                            bounds.left() + px(3.) + (bounds.size.width - px(6.)) * *x,
                            bounds.bottom() - px(4.) - (bounds.size.height - px(8.)) * *y,
                        );
                        if i == 0 {
                            path.move_to(at);
                        } else {
                            path.line_to(at);
                        }
                        if i + 1 == segment.len() {
                            window.paint_quad(
                                fill(
                                    Bounds::new(at - point(px(2.5), px(2.5)), size(px(5.), px(5.))),
                                    rgb(color),
                                )
                                .corner_radii(px(2.5)),
                            );
                        }
                    }
                    if segment.len() > 1
                        && let Ok(path) = path.build()
                    {
                        window.paint_path(path, rgb(color))
                    }
                }
            },
        )
        .w_full()
        .h(px(54.)),
    )
    .child(
        div()
            .text_size(px(11.))
            .text_color(rgb(MUTED))
            .child(caption),
    )
}

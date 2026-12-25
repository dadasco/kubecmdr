//! Pointer and keyboard inspection for both live and cloud trend lines.
use super::{cloud::Target, *};
use crate::adapter::timestamp;
use gpui_pods::{inventory::usage::amount, trends::CursorMove};
use std::{rc::Rc, sync::LazyLock};

// Keep labels the same width when the seconds change during a refresh.
static TABULAR: LazyLock<FontFeatures> =
    LazyLock::new(|| FontFeatures(vec![("tnum".into(), 1)].into()));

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
    let card = base.id(("metric-card", index));
    let Some((start, end)) = data.range().filter(|_| !segments.is_empty()) else {
        return card;
    };
    let selected = view
        .source()
        .cursor
        .filter(|(i, _)| *i == index)
        .and_then(|(_, at)| data.cursor_index(at));
    let last = data.history.len() - 1;
    let current = selected.unwrap_or(last);
    let sample = data.history[current];
    let x = data.position(sample.checked);
    let format_value = |v| {
        let suffix = match (v, unit) {
            (1., "nodes") => "node",
            (1., "cores") => "core",
            _ => unit,
        };
        format!("{} {suffix}", amount(v))
    };
    let value = sample.values[index].map_or_else(|| "No data".to_owned(), format_value);
    let reading = format!("{} · {value}", timestamp(sample.checked));
    let caption = if selected.is_some() {
        reading.clone()
    } else if last == 0 {
        "First reading".to_string()
    } else {
        let peak = data
            .history
            .iter()
            .filter_map(|p| p.values[index])
            .fold(0., f64::max);
        format!("Peak · {}", format_value(peak))
    };
    let geometry = Rc::new(std::cell::Cell::new(None::<Bounds<Pixels>>));
    let bounds_for_mouse = geometry.clone();
    let bounds_for_click = geometry.clone();
    let scroll = view.source().chart_scroll.clone();
    let focused = focus.clone();
    let mut figure = column()
        .on_children_prepainted(move |children, w, _| {
            if focused.is_focused(w) && w.last_input_was_keyboard() {
                reveal_chart(&children, &scroll, w);
            }
        })
        .id(("metric-trend", index))
        .role(accesskit::Role::Slider)
        .aria_label(format!("{label} history"))
        .aria_min_numeric_value(0.)
        .aria_max_numeric_value(last as f64)
        .aria_numeric_value(current as f64)
        .aria_numeric_value_step(1.)
        .aria_value(reading)
        .cursor(CursorStyle::Crosshair)
        .font_features(TABULAR.clone())
        .text_size(px(11.))
        .text_color(rgb(MUTED))
        .flex_shrink_0()
        .rounded(px(4.))
        .px(px(3.))
        .border_1()
        .border_color(transparent_black())
        .track_focus(focus)
        .on_mouse_down_out(cx.listener(move |this, _, _, cx| {
            if V::active(this).is_some_and(|v| v.clear_chart(index)) {
                cx.notify();
            }
        }))
        .focus_visible(|e| e.border_color(rgb(ACCENT)))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                inspect::<N, V>(this, index, event.position.x, bounds_for_click.get(), cx);
            }),
        )
        .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
            inspect::<N, V>(this, index, event.position.x, bounds_for_mouse.get(), cx);
        }))
        .on_hover(cx.listener(move |this, hover: &bool, w, cx| {
            if !*hover && !w.last_input_was_touch()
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
            let movement = match event.keystroke.key.as_str() {
                "escape" | "tab" => {
                    if view.clear_chart(index) {
                        if event.keystroke.key == "escape" {
                            cx.stop_propagation();
                        }
                        cx.notify();
                    }
                    return;
                }
                "left" | "down" => CursorMove::Previous,
                "right" | "up" => CursorMove::Next,
                "home" => CursorMove::Select(0),
                "end" => CursorMove::Select(usize::MAX),
                _ => return,
            };
            adjust(view, index, movement, cx);
            cx.stop_propagation();
        }));
    use accesskit::{Action, ActionData};
    for action in [Action::Increment, Action::Decrement, Action::SetValue] {
        let weak = cx.weak_entity();
        figure = figure.on_a11y_action(action, move |data, _, cx| {
            let movement = match (action, data) {
                (Action::Increment, _) => CursorMove::Next,
                (Action::Decrement, _) => CursorMove::Previous,
                (Action::SetValue, Some(ActionData::NumericValue(n))) if n.is_finite() => {
                    CursorMove::Select(n.round() as usize)
                }
                _ => return,
            };
            let _ = weak.update(cx, |this, cx| {
                if let Some(view) = V::active(this) {
                    adjust(view, index, movement, cx);
                }
            });
        });
    }
    card.child(
        figure
            .child(div().text_right().w_full().child(caption))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        geometry.set(Some(bounds));
                        paint_trend(window, bounds, &segments, color, x, selected.is_some());
                    },
                )
                .w_full()
                .h(px(60.))
                .flex_shrink_0(),
            )
            .child(
                line()
                    .justify_between()
                    .flex_wrap()
                    .gap_x_2()
                    .gap_y_0()
                    .child(timestamp(start))
                    .child(timestamp(end)),
            ),
    )
}

// Reveal the caption and plot on focus entry or resize, without trapping
// subsequent wheel gestures inside the dashboard.
fn reveal_chart(children: &[Bounds<Pixels>], scroll: &ScrollHandle, w: &mut Window) {
    let (Some(first), Some(last)) = (children.first(), children.last()) else {
        return;
    };
    let viewport = scroll.bounds();
    let changed = w.with_global_id("chart-reveal".into(), |id, w| {
        w.with_element_state(id, |previous: Option<Size<Pixels>>, _| {
            (previous != Some(viewport.size), viewport.size)
        })
    });
    if !changed {
        return;
    }
    let top = first.top() - px(3.);
    let bottom = (last.bottom() + px(3.)).min(top + viewport.size.height);
    let delta = if top < viewport.top() {
        viewport.top() - top
    } else {
        (viewport.bottom() - bottom).min(px(0.))
    };
    if delta != px(0.) {
        let mut offset = scroll.offset();
        offset.y += delta;
        scroll.set_offset(offset);
        w.request_animation_frame();
    }
}

fn adjust<const N: usize, V: Target<N>>(
    view: &mut V,
    index: usize,
    movement: CursorMove,
    cx: &mut Context<Explorer>,
) {
    let at = view
        .source()
        .cursor
        .filter(|(i, _)| *i == index)
        .map(|(_, time)| time);
    if let Some(time) = view.chart_data().move_cursor(at, movement) {
        view.source_mut().cursor = Some((index, time));
        view.source_mut().keyboard_cursor = true;
        cx.notify();
    }
}

fn inspect<const N: usize, V: Target<N>>(
    this: &mut Explorer,
    index: usize,
    x: Pixels,
    bounds: Option<Bounds<Pixels>>,
    cx: &mut Context<Explorer>,
) {
    let (Some(view), Some(bounds)) = (V::active(this), bounds) else {
        return;
    };
    let fraction = f32::from(x - bounds.left()) / f32::from(bounds.size.width.max(px(1.)));
    let cursor = view
        .chart_data()
        .nearest(fraction)
        .map(|p| (index, p.checked));
    view.source_mut().keyboard_cursor = false;
    if cursor != view.source().cursor {
        view.source_mut().cursor = cursor;
        cx.notify();
    }
}

fn paint_trend(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    segments: &[Vec<(f32, f32)>],
    color: u32,
    current: f32,
    inspecting: bool,
) {
    let x = |v: f32| bounds.left() + bounds.size.width * v;
    let y = |v: f32| bounds.top() + px(55. - 48. * v);
    let ink = rgb(color);
    let dashed = |from, to, length: f32| {
        let mut path = PathBuilder::stroke(px(1.)).dash_array(&[px(length), px(length)]);
        path.move_to(from);
        path.line_to(to);
        path.build()
    };
    for height in [7., 31.] {
        let at = bounds.top() + px(height);
        if let Ok(path) = dashed(point(bounds.left(), at), point(bounds.right(), at), 3.) {
            window.paint_path(path, rgb(LINE));
        }
    }
    window.paint_quad(fill(
        Bounds::new(point(bounds.left(), y(0.)), size(bounds.size.width, px(1.))),
        rgb(LINE),
    ));
    // Close each area independently so missing samples interrupt both the line and fill.
    for segment in segments.iter().filter(|s| s.len() > 1) {
        let mut area = PathBuilder::fill();
        let mut stroke = PathBuilder::stroke(px(2.));
        area.move_to(point(x(segment[0].0), y(0.)));
        for (i, &(t, value)) in segment.iter().enumerate() {
            let at = point(x(t), y(value));
            area.line_to(at);
            if i == 0 {
                stroke.move_to(at)
            } else {
                stroke.line_to(at)
            }
        }
        area.line_to(point(x(segment[segment.len() - 1].0), y(0.)));
        area.close();
        if let Ok(path) = area.build() {
            window.paint_path(
                path,
                linear_gradient(
                    180.,
                    linear_color_stop(ink.alpha(0.22), 0.),
                    linear_color_stop(ink.alpha(0.03), 1.),
                ),
            );
        }
        if let Ok(path) = stroke.build() {
            window.paint_path(path, ink);
        }
    }
    if inspecting
        && let Ok(path) = dashed(
            point(x(current), bounds.top() + px(2.)),
            point(x(current), bounds.bottom() - px(2.)),
            2.,
        )
    {
        window.paint_path(path, ink);
    }
    for &(t, value) in segments.iter().flatten() {
        let at = point(x(t), y(value));
        let dot = |r: f32, color| {
            let r = px(r);
            fill(Bounds::new(at - point(r, r), size(r * 2., r * 2.)), color).corner_radii(r)
        };
        if t == current {
            window.paint_quad(dot(4., rgb(WHITE)));
            window.paint_quad(dot(3., ink));
        } else {
            window.paint_quad(dot(1.75, ink));
        }
    }
}

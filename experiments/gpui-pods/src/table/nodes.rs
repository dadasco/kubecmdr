use super::*;
use gpui_pods::status::{Status, Tone};

pub(super) fn schedule(e: &Entry) -> AnyElement {
    match e.row.node.as_ref() {
        Some(n) if n.fields.schedulable => colored_badge("Yes", Tone::Good, None),
        Some(_) => colored_badge("No", Tone::Warning, None),
        None => div().child("—").into_any_element(),
    }
}

pub(super) fn conditions(e: &Entry) -> AnyElement {
    let Some(node) = e.row.node.as_ref() else {
        return badge(e.list_status());
    };
    let mut group = div()
        .flex()
        .gap(px(4.))
        .items_center()
        .min_w_0()
        .child(badge(Status::phase(&node.fields.readiness)));
    if e.row.status == "Terminating" {
        group = group.child(badge(e.list_status()));
    }
    // Keep the virtual row height and number of elements bounded even on
    // clusters with custom health checks. Hover for all active conditions.
    let warnings = &node.fields.warnings;
    if let Some(first) = warnings.first() {
        let label = if warnings.len() > 1 {
            format!("{first} +{}", warnings.len() - 1)
        } else {
            first.clone()
        };
        group = group.child(colored_badge(
            &label,
            Tone::Warning,
            Some(node.conditions.clone()),
        ));
    }
    group.into_any_element()
}

fn track([fill, request, limit]: [Option<f32>; 3]) -> Div {
    const WIDTH: f32 = 76.;
    let split = matches!((request,limit),(Some(a),Some(b)) if (a-b).abs()<=0.02);
    let mut bar = div()
        .relative()
        .flex_shrink_0()
        .h(px(8.))
        .w(px(WIDTH))
        .rounded_full()
        .bg(rgb(LINE))
        .when_some(fill, |el, value| {
            el.child(
                div()
                    .rounded_full()
                    .h_full()
                    .w(relative(value))
                    .bg(rgb(0x169879)),
            )
        });
    for (position, color, lower) in [(request, 0x69469b, false), (limit, 0xdf8200, true)] {
        if let Some(position) = position {
            bar = bar.child(
                div()
                    .absolute()
                    .top(px(if split && lower { 4. } else { -4. }))
                    .left(px(position * WIDTH - 1.5))
                    .h(px(if split { 8. } else { 16. }))
                    .w(px(3.))
                    .rounded(px(2.))
                    .bg(rgb(color)),
            );
        }
    }
    bar
}

pub(super) fn usage(e: &Entry, key: Column) -> AnyElement {
    let Some(cell) = e.node_cell(key) else {
        return div().text_color(rgb(MUTED)).child("—").into_any_element();
    };
    allocation(cell, key)
}
pub(crate) fn allocation(cell: gpui_pods::inventory::nodes::Cell, key: Column) -> AnyElement {
    let tip = SharedString::from(cell.description);
    line()
        .id(SharedString::from(format!("{key:?}:{tip}")))
        .role(accesskit::Role::Group)
        .aria_label(tip.clone())
        .gap(px(9.))
        .w_full()
        .when_some(cell.track, |el, values| el.child(track(values)))
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(cell.label),
        )
        .tooltip(move |_, cx| cx.new(|_| Tip(tip.to_string())).into())
        .into_any_element()
}

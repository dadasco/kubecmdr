//! Shared Find, Filter and match navigation for the two read-only text views.
use super::*;
use logs::toggle;
type Mark = (std::ops::Range<usize>, bool);

// Reserve room for wide glyphs (Inter W at 13 px exceeds 12 px). Rows
// are capped at 4096 characters. Only the active row needs shaping here.
pub(super) fn scroll_width(viewport: f32, columns: usize, left: f32) -> f32 {
    viewport.max(left + 24. + 16. * columns as f32)
}

pub(super) fn reveal(scroll: &ScrollHandle, text: &str, hits: &[Mark], left: f32, w: &mut Window) {
    let Some((span, _)) = hits.iter().find(|(_, active)| *active) else {
        return;
    };
    let run = w.text_style().to_run(text.len());
    reveal_runs(scroll, text, span, left, w, &[run]);
}
fn reveal_runs(
    scroll: &ScrollHandle,
    text: &str,
    span: &std::ops::Range<usize>,
    left: f32,
    w: &mut Window,
    runs: &[TextRun],
) {
    let shaped = w
        .text_system()
        .shape_line(text.to_owned().into(), px(13.), runs, None);
    let width = scroll.bounds().size.width;
    let x = shaped.x_for_index(span.start);
    let right = shaped.x_for_index(span.end) + px(left + 12.);
    let mut offset = scroll.offset();
    if x + offset.x < px(0.) || right + offset.x > width {
        offset.x = -x.min((right - width).max(px(0.)));
        scroll.set_offset(offset);
        w.request_animation_frame();
    }
}
fn grouped(hits: Vec<Mark>) -> Vec<Mark> {
    let mut groups: Vec<Mark> = Vec::new();
    for (range, active) in hits {
        if !active
            && let Some((last, false)) = groups.last_mut()
            && last.end == range.start
        {
            last.end = range.end;
        } else {
            groups.push((range, active))
        }
    }
    groups
}
fn hit_style(active: bool) -> HighlightStyle {
    HighlightStyle {
        background_color: Some(rgb(if active { 0xff953c } else { 0xffe486 }).into()),
        color: Some(rgb(if active { 0x241407 } else { 0x362800 }).into()),
        ..Default::default()
    }
}
pub(super) fn marked(text: &str, hits: Vec<Mark>) -> StyledText {
    let marks = grouped(hits)
        .into_iter()
        .map(|(range, active)| (range, hit_style(active)));
    StyledText::new(text.to_owned()).with_highlights(marks)
}
pub(super) fn yaml_line(
    snap: &Snapshot,
    pos: usize,
    text: &str,
    hits: Vec<Mark>,
    reveal: Option<&ScrollHandle>,
    w: &mut Window,
) -> StyledText {
    use gpui_pods::inspection::{Token, YamlStyle};
    let active = reveal.and_then(|scroll| {
        hits.iter()
            .find(|(_, active)| *active)
            .map(|(range, _)| (scroll, range.clone()))
    });
    let marks = snap
        .paint(pos, grouped(hits))
        .into_iter()
        .map(|(range, style)| {
            let color = match style {
                YamlStyle::Match(active) => hit_style(active),
                YamlStyle::Syntax(token) => HighlightStyle {
                    color: Some(
                        rgb(match token {
                            Token::Key => ACCENT,
                            Token::String => 0x0a624f,
                            Token::Number => 0x884069,
                            Token::Literal => 0x753bb5,
                            Token::Marker => 0xa42a5d,
                            Token::Comment => MUTED,
                        })
                        .into(),
                    ),
                    font_weight: match token {
                        Token::Key => Some(FontWeight::SEMIBOLD),
                        Token::Marker => Some(FontWeight::BOLD),
                        _ => None,
                    },
                    font_style: (token == Token::Comment).then_some(FontStyle::Italic),
                    ..Default::default()
                },
            };
            (range, color)
        });
    let line = StyledText::new(text.to_owned());
    let Some((scroll, span)) = active else {
        return line.with_highlights(marks);
    };
    // Measure and render the selected line with the exact same font runs.
    let base = w.text_style();
    let mut runs = Vec::new();
    let mut cursor = 0;
    for (range, style) in marks {
        if cursor < range.start {
            runs.push(base.to_run(range.start - cursor));
        }
        runs.push(base.clone().highlight(style).to_run(range.len()));
        cursor = range.end;
    }
    if cursor < text.len() {
        runs.push(base.to_run(text.len() - cursor));
    }
    reveal_runs(scroll, text, &span, 56., w, &runs);
    line.with_runs(runs)
}
impl Explorer {
    pub(in crate::workspace) fn search_shortcut(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(p) = self.state.panel.as_ref() else {
            return false;
        };
        let field = if let Some(logs) = &p.logs {
            &logs.search
        } else if p.tab == "YAML" && p.data.details.value.is_some() {
            &self.state.find
        } else {
            return false;
        };
        let m = e.keystroke.modifiers;
        if e.keystroke.key == "f" && (m.control || m.platform) && !m.alt && !m.shift {
            field.update(cx, |field, cx| field.focus_search(w, cx));
            return true;
        }
        if !field.read(cx).focus.is_focused(w) {
            return false;
        }
        match e.keystroke.key.as_str() {
            "enter" => self.move_match(m.shift, cx),
            "escape" => field.update(cx, |field, cx| field.clear(cx)),
            _ => return false,
        }
        true
    }
    fn move_match(&mut self, previous: bool, cx: &mut Context<Self>) {
        let Some(p) = self.state.panel.as_mut() else {
            return;
        };
        if let Some(logs) = p.logs.as_mut()
            && logs.tail.active_row().is_some()
        {
            logs.tail.advance(previous);
            logs.show_tail();
        } else if p.tab == "YAML"
            && let Some(s) = p.data.details.value.as_mut()
            && s.active_row().is_some()
        {
            s.advance(previous);
            p.show_yaml_match()
        } else {
            return;
        }
        cx.notify()
    }
    fn change_search(&mut self, filter: bool, sensitive: bool, cx: &mut Context<Self>) {
        let Some(p) = self.state.panel.as_mut() else {
            return;
        };
        if let Some(logs) = p.logs.as_mut() {
            logs.filter = filter;
            logs.sensitive = sensitive;
            logs.search_changed(cx)
        } else if p.tab == "YAML" {
            p.yaml_filter = filter;
            p.yaml_sensitive = sensitive;
            p.filter(&self.state.find.read(cx).text)
        }
        cx.notify()
    }
    pub(super) fn search_bar(&self, p: &Panel, cx: &mut Context<Self>) -> Div {
        let (field, filtered, sensitive, status, active, copy) = if let Some(logs) = &p.logs {
            let copy = if logs.filter && !logs.search.read(cx).text.is_empty() {
                "Copy matching lines"
            } else {
                "Copy all lines"
            };
            (
                logs.search.clone(),
                logs.filter,
                logs.sensitive,
                logs.tail.status(),
                logs.tail.active_row(),
                copy,
            )
        } else if let Some(s) = p.data.details.value.as_ref() {
            (
                self.state.find.clone(),
                p.yaml_filter,
                p.yaml_sensitive,
                s.status(),
                s.active_row(),
                "Copy YAML",
            )
        } else {
            return div();
        };
        let mut tools = line().flex_wrap().gap(px(4.)).px_3().pb_1().child(
            div()
                .min_w(px(96.))
                .max_w(px(360.))
                .flex_1()
                .child(field.clone()),
        );
        for (name, filter) in [("Find", false), ("Filter", true)] {
            tools = tools.child(toggle(name, filtered == filter).on_click(
                cx.listener(move |this, _, _, cx| this.change_search(filter, sensitive, cx)),
            ))
        }
        tools = tools
            .child(toggle("Aa", sensitive).aria_label("Match case").on_click(
                cx.listener(move |this, _, _, cx| this.change_search(filtered, !sensitive, cx)),
            ))
            .child(
                div()
                    .text_size(px(12.))
                    .whitespace_nowrap()
                    .text_color(rgb(MUTED))
                    .child(status),
            );
        if !filtered {
            for (name, icon, prev) in [
                ("Previous match", "ChevronUp", true),
                ("Next match", "ChevronDown", false),
            ] {
                tools = tools.child(
                    button(name, icon)
                        .when(active.is_none(), |el| el.opacity(0.45))
                        .on_click(cx.listener(move |this, _, _, cx| this.move_match(prev, cx))),
                )
            }
        }
        tools
            .child(button("Clear search", "X").on_click(
                cx.listener(move |_, _, _, cx| field.update(cx, |field, cx| field.clear(cx))),
            ))
            .child(
                button(copy, "Copy")
                    .when(p.tab == "YAML", |el| el.ml(Length::Auto))
                    .child(copy)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let Some(p) = this.state.panel.as_ref() else {
                            return;
                        };
                        let text = if let Some(logs) = &p.logs {
                            logs.tail.text()
                        } else if p.tab == "YAML"
                            && let Some(s) = &p.data.details.value
                        {
                            s.yaml().to_owned()
                        } else {
                            return;
                        };
                        if !text.is_empty() {
                            cx.write_to_clipboard(ClipboardItem::new_string(text))
                        }
                    })),
            )
    }
}

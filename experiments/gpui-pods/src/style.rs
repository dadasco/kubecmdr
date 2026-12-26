use gpui::{prelude::*, *};
include!(concat!(env!("OUT_DIR"), "/icons.rs"));
#[cfg(feature = "live")]
pub mod console {
    use super::{Div, column, div, line, prelude::*, px, rgb};
    pub const CELL: f32 = 7.;
    pub const FONT: &str = if cfg!(target_family = "wasm") {
        "Fira Mono"
    } else if cfg!(target_os = "macos") {
        "Menlo"
    } else if cfg!(target_os = "windows") {
        "Consolas"
    } else {
        "monospace"
    };
    pub const BACK: u32 = 0x211e27;
    pub const FOREGROUND: u32 = 0xfff4ea;
    pub const SIZE: f32 = 11.;
    pub const ROW: f32 = 17.;
    pub const RADIUS: f32 = 7.;
    pub const MARGIN: f32 = 12.;
    pub const GAP: f32 = 7.;
    pub const PAD: f32 = 9.;
    pub const GUTTER: u32 = 0xb7afbe;
    pub const SELECTED: u32 = 0x375983;
    pub const REMOVED: u32 = 0x502e3a;
    pub const ADDED: u32 = 0x183f38;

    pub fn surface() -> Div {
        column()
            .rounded(px(RADIUS))
            .py(px(6.))
            .overflow_hidden()
            .bg(rgb(BACK))
            .text_color(rgb(FOREGROUND))
            .font_family(FONT)
            .text_size(px(SIZE))
            .line_height(px(ROW))
    }

    pub fn inspector() -> Div {
        surface().flex_1().mx(px(MARGIN)).mt(px(6.)).mb(px(10.))
    }

    pub fn gutter_width(last_line: usize) -> f32 {
        let digits = last_line.max(1).ilog10() + 1;
        2. * PAD + CELL * digits as f32
    }

    pub fn numbered(n: impl ToString, gutter: f32) -> Div {
        line().h(px(ROW)).gap(px(GAP)).whitespace_nowrap().child(
            div()
                .w(px(gutter))
                .flex_shrink_0()
                .pr(px(PAD))
                .text_right()
                .text_color(rgb(GUTTER))
                .child(n.to_string()),
        )
    }

    #[test]
    fn gutter_grows_only_when_the_line_number_needs_another_digit() {
        assert_eq!(gutter_width(0), gutter_width(9));
        assert_eq!(gutter_width(9), 25.);
        assert_eq!(gutter_width(10), gutter_width(9) + CELL);
        assert_eq!(gutter_width(999_999), 2. * PAD + 6. * CELL);
    }

    #[test]
    fn console_matches_react_terminal_theme() {
        let css = include_str!("../../../src/app.css");
        assert!(css.contains(&format!("--terminal-bg: #{BACK:06x};")));
        assert!(css.contains(&format!("--terminal-fg: #{FOREGROUND:06x};")));
        assert!(css.contains(&format!("--terminal-font-size: {SIZE}px;")));
    }
}

pub const CHROME: u32 = 0x29252f;
pub const PEACH: u32 = 0xffbc7a;
pub const LIGHT: u32 = 0xf7f1ed;
pub const INK: u32 = 0x302931;
pub const MUTED: u32 = 0x6d6060;
pub const LINE: u32 = 0xe6ded9;
pub const BORDER: u32 = 0xd7cac4;
pub const ACCENT: u32 = 0xac400f;
pub const TINT: u32 = 0xffebdb;
pub const BG: u32 = 0xfaf8f7;
pub const RAISED: u32 = 0x39333e;
pub const WHITE: u32 = 0xffffff;
pub const GREEN: u32 = 0x096846;
pub fn icon(name: &str) -> Svg {
    svg()
        .text_color(rgb(MUTED))
        .data(artwork(name).as_bytes())
        .size(px(16.))
        .flex_shrink_0()
}
pub fn line() -> Div {
    div().flex().items_center().flex_shrink_0().gap(px(6.))
}
pub fn column() -> Div {
    div().flex().flex_col().min_h_0().min_w_0()
}
pub trait FocusLabel: StatefulInteractiveElement + Sized {
    fn focus_label(self, label: impl Into<SharedString>, _role: &'static str) -> Self {
        let label = label.into();
        #[cfg(all(feature = "live", target_family = "wasm"))]
        let element = {
            let name = label.clone();
            self.on_action(move |query: &crate::web_focus::DescribeFocus, _, _| {
                query.label(&name, _role);
            })
        };
        #[cfg(not(all(feature = "live", target_family = "wasm")))]
        let element = self;
        element.aria_label(label)
    }
}
impl<T: StatefulInteractiveElement> FocusLabel for T {}

pub fn control(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    line()
        .id(id)
        .role(accesskit::Role::Button)
        .focus_label(label, "button")
        .focusable()
        .tab_index(0)
        .cursor_pointer()
        .rounded(px(6.))
        .h(px(28.))
        .px(px(8.))
        .border_1()
        .border_color(rgb(BORDER))
        .bg(rgb(WHITE))
        .text_color(rgb(INK))
        .hover(|el| el.bg(rgb(0xfff6ef)).border_color(rgb(0xba9f90)))
        .focus_visible(|el| el.border_color(rgb(ACCENT)))
}
#[cfg(feature = "live")]
pub fn notice_bar(
    id: SharedString,
    text: String,
    error: bool,
    dismiss: Stateful<Div>,
) -> Stateful<Div> {
    let (role, foreground, background) = if error {
        (accesskit::Role::Alert, 0x794610, 0xfff8ed)
    } else {
        (accesskit::Role::Status, 0x12604c, 0xebfaf5)
    };
    line()
        .id(id)
        .role(role)
        .aria_label(text.clone())
        .justify_between()
        .mx(px(12.))
        .mb(px(6.))
        .py(px(6.))
        .px(px(10.))
        .rounded(px(6.))
        .text_size(px(13.))
        .text_color(rgb(foreground))
        .bg(rgb(background))
        .child(div().min_w_0().flex_1().whitespace_normal().child(text))
        .child(
            dismiss
                .h(px(23.))
                .px(px(6.))
                .border_0()
                .bg(transparent_black())
                .focus_visible(|el| el.bg(rgb(PEACH)))
                .child(icon("X")),
        )
}

#[cfg(feature = "live")]
pub fn inactive(button: Stateful<Div>) -> Stateful<Div> {
    button
        .opacity(0.5)
        .cursor_default()
        .tab_stop(false)
        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
}

pub fn badge(status: gpui_pods::status::Status<'_>) -> AnyElement {
    colored_badge(status.label, status.tone(), status.description())
}

pub fn colored_badge(
    text: &str,
    tone: gpui_pods::status::Tone,
    description: Option<String>,
) -> AnyElement {
    use gpui_pods::status::Tone::*;
    let (ink, bg) = match tone {
        Good => (GREEN, 0xdef6eb),
        Warning => (0x854900, 0xfff1ce),
        Bad => (0xa22d1e, 0xffebe8),
        Unknown => (MUTED, 0xf3efed),
    };
    let label = div()
        .flex()
        .items_center()
        .min_w_0()
        .max_w(px(180.))
        .px(px(7.))
        .h(px(20.))
        .rounded(px(5.))
        .bg(rgb(bg))
        .text_color(rgb(ink))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(text.to_owned()),
        );
    if let Some(description) = description.or_else(|| (text.len() > 20).then(|| text.to_owned())) {
        let tip = SharedString::from(description);
        label
            .id(tip.clone())
            .role(accesskit::Role::Image)
            .aria_label(tip.clone())
            .tooltip(move |_, cx| cx.new(|_| Tip(tip.to_string())).into())
            .into_any_element()
    } else {
        label.into_any_element()
    }
}
pub struct Tip(pub String);
impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        tip_label(self.0.clone())
    }
}
pub fn tip_label(text: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id("tip")
        .role(accesskit::Role::Tooltip)
        // Hover cards are rendered outside the explorer's font scope.
        .when(cfg!(target_family = "wasm"), |el| el.font_family("Inter"))
        .max_w(px(390.))
        .whitespace_normal()
        .bg(rgb(CHROME))
        .text_color(rgb(WHITE))
        .px(px(9.))
        .py(px(6.))
        .rounded(px(5.))
        .text_size(px(12.))
        .child(text.into())
}

#[cfg(feature = "live")]
pub fn clipped_label(id: &'static str, value: &str) -> Stateful<Div> {
    let value = SharedString::from(value.to_owned());
    let styled = StyledText::new(value.clone());
    let layout = styled.layout().clone();
    div()
        .id(id)
        .min_w_0()
        .overflow_hidden()
        .text_ellipsis()
        .child(
            InteractiveText::new(value.clone(), styled).tooltip(move |_, _, cx| {
                (layout.text() != value.as_str()).then(|| cx.new(|_| Tip(value.to_string())).into())
            }),
        )
}

#[cfg(feature = "live")]
pub fn yaml_token(token: gpui_pods::inspection::Token) -> HighlightStyle {
    use gpui_pods::inspection::Token;
    HighlightStyle {
        color: Some(
            rgb(match token {
                Token::Key => PEACH,
                Token::String => 0x84e3c2,
                Token::Number => 0xffabd6,
                Token::Literal => 0xc9acff,
                Token::Marker => 0xff90a4,
                Token::Comment => console::GUTTER,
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
    }
}

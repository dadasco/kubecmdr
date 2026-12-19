//! Keyboard access for separately scrollable regions.
use super::*;

#[derive(Clone)]
pub(super) enum Scroll {
    List(ListState),
    Block(ScrollHandle),
}
impl Scroll {
    pub(super) const PAGE_STEP: f32 = 140.;

    pub(super) fn with_keys(
        &self,
        element: Stateful<Div>,
        cx: &mut Context<Explorer>,
    ) -> Stateful<Div> {
        let scroll = self.clone();
        element.focusable().tab_index(0).on_key_down(cx.listener(
            move |_, event: &KeyDownEvent, _, cx| {
                let key = event.keystroke.key.as_str();
                let step = match key {
                    "up" => -36.,
                    "down" => 36.,
                    "pageup" => -Self::PAGE_STEP,
                    "pagedown" => Self::PAGE_STEP,
                    "home" | "end" => 0.,
                    _ => return,
                };
                match &scroll {
                    Scroll::List(state) => match key {
                        "home" => state.scroll_to(Default::default()),
                        "end" => state.scroll_to_end(),
                        _ => state.scroll_by(px(step)),
                    },
                    Scroll::Block(handle) => {
                        let mut pos = handle.offset();
                        pos.y = match key {
                            "home" => px(0.),
                            "end" => -handle.max_offset().y,
                            _ => pos.y - px(step),
                        };
                        handle.set_offset(pos);
                    }
                }
                cx.stop_propagation();
                cx.notify();
            },
        ))
    }
}

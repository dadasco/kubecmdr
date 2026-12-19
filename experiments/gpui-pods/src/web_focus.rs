//! GPUI 0.3 initializes AccessKit on native targets only. Ask just the focused
//! element for its label after paint, including changes within a virtual list.
use gpui::*;
use std::cell::RefCell;
use wasm_bindgen::prelude::*;

#[derive(Clone, PartialEq, Action)]
#[action(no_json)]
pub struct DescribeFocus(RefCell<String>);

impl DescribeFocus {
    pub fn label(&self, name: &str, role: &str) {
        let mut text = self.0.borrow_mut();
        text.push_str(name);
        if !role.is_empty() {
            text.push_str(", ");
            text.push_str(role);
        }
    }
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = gpuiAnnounceFocus)]
    fn announce(name: &str);
}

pub fn after_render(w: &Window, cx: &mut App) {
    w.defer(cx, |w, cx| {
        let query = DescribeFocus(RefCell::default());
        if let Some(focus) = w.focused(cx) {
            focus.dispatch_action(&query, w, cx);
        }
        // The bridge updates the live region only when the text changes.
        announce(&query.0.into_inner());
    });
}

#![cfg_attr(target_family = "wasm", no_main)]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#[cfg(not(target_family = "wasm"))]
#[path = "live/native.rs"]
mod adapter;
#[cfg(target_family = "wasm")]
#[path = "live/web.rs"]
mod adapter;
include!("app.rs");

#[cfg(not(target_family = "wasm"))]
fn main() {
    launch(gpui_platform::application(), String::new())
}

#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    gpui_platform::web_init();
    launch(gpui_platform::single_threaded_web(), String::new())
}

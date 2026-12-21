#![cfg_attr(target_family = "wasm", no_main)]
#[cfg(not(feature = "live"))]
mod bench;
#[cfg(not(feature = "live"))]
mod panel;
#[cfg(not(feature = "live"))]
include!("app.rs");

// Never let an all-features build give the fixture binary access to a profile.
#[cfg(all(feature = "live", not(target_family = "wasm")))]
fn main() {
    eprintln!("Build gpui-pods without the live feature to run the synthetic preview.");
}
#[cfg(all(not(feature = "live"), not(target_family = "wasm")))]
fn main() {
    launch(
        gpui_platform::application(),
        std::env::args()
            .skip(1)
            .map(|s| s.trim_start_matches('-').to_string())
            .collect::<Vec<_>>()
            .join("&"),
    )
}
#[cfg(all(not(feature = "live"), target_family = "wasm"))]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    gpui_platform::web_init();
    launch(
        gpui_platform::single_threaded_web(),
        web_sys::window()
            .unwrap()
            .location()
            .search()
            .unwrap_or_default()
            .trim_start_matches('?')
            .into(),
    )
}

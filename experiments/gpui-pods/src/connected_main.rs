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
    // Give standalone macOS builds the product name before AppKit creates its menu.
    #[cfg(target_os = "macos")]
    objc2_foundation::NSProcessInfo::processInfo()
        .setProcessName(&objc2_foundation::NSString::from_str("kubecmdr"));
    launch(gpui_platform::application(), String::new())
}

#[cfg(target_family = "wasm")]
// The bridge must read the compiled capabilities before the first window opens.
#[wasm_bindgen::prelude::wasm_bindgen(js_name = launchBrowser)]
pub fn start() {
    gpui_platform::web_init();
    use gpui_platform_web::{CanvasFontFallback, WebBackendPreference, WebPlatform};
    // Keep single-threaded rendering and use local browser fonts for missing
    // ideographs as well as emoji. No remote font requests are needed.
    let platform = WebPlatform::new_with_backend_and_font_fallback(
        false,
        WebBackendPreference::Auto,
        CanvasFontFallback::EmojiAndCjk,
    );
    launch(
        Application::with_platform(std::rc::Rc::new(platform)),
        String::new(),
    )
}

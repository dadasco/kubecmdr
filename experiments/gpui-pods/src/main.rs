#![cfg_attr(target_family = "wasm", no_main)]
mod bench;
mod input;
mod panel;
mod style;
mod table;
mod workspace;
use gpui::{prelude::*, *};
use workspace::Explorer;
fn launch(app: Application, args: String) {
    app.with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            #[cfg(target_family = "wasm")]
            cx.text_system()
                .add_fonts(vec![std::borrow::Cow::Borrowed(
                    include_bytes!(env!("POD_FONT")).as_slice(),
                )])
                .expect("Inter font");
            let bounds = Bounds::centered(None, size(px(1200.), px(800.)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                move |w, cx| {
                    w.set_window_title("kubecmdr · Synthetic Pods");
                    cx.new(|cx| Explorer::new(&args, w, cx))
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true)
        });
}
#[cfg(not(target_family = "wasm"))]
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
#[cfg(target_family = "wasm")]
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

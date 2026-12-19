#[cfg(feature = "live")]
mod about;
#[cfg(any(feature = "volume-browser", feature = "pod-files"))]
mod file_browser;
mod input;
mod style;
mod table;
#[cfg(feature = "volume-browser")]
mod volume_session;
#[cfg(feature = "volume-browser")]
mod volume_window;
mod workspace;
use gpui::{prelude::*, *};
use workspace::Explorer;
fn launch(app: Application, args: String) {
    app.with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            #[cfg(target_family = "wasm")]
            cx.text_system()
                .add_fonts(vec![
                    std::borrow::Cow::Borrowed(include_bytes!(env!("POD_FONT")).as_slice()),
                    #[cfg(feature = "live")]
                    std::borrow::Cow::Borrowed(
                        include_bytes!("../fonts/ConnectionsSans-SemiBold.ttf").as_slice(),
                    ),
                    #[cfg(feature = "live")]
                    std::borrow::Cow::Borrowed(include_bytes!(env!("POD_MONO_FONT")).as_slice()),
                ])
                .expect("bundled explorer fonts");
            #[cfg(all(feature = "volume-browser", target_family = "wasm"))]
            if volume_session::launch_child(cx) {
                return;
            }
            let bounds = Bounds::centered(None, size(px(1200.), px(800.)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                move |w, cx| {
                    w.set_window_title(if cfg!(feature = "live") {
                        "kubecmdr · Resources"
                    } else {
                        "kubecmdr · Synthetic Pods"
                    });
                    cx.new(|cx| Explorer::new(&args, w, cx))
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true)
        });
}

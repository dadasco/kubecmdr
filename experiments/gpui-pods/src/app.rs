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
const HEADER_HEIGHT: f32 = if cfg!(target_family = "wasm") {
    44.
} else {
    42.
};
const HEADER_INSET: f32 = if cfg!(target_os = "macos") { 92. } else { 12. };
const CLUSTER_LEFT: f32 = if cfg!(target_family = "wasm") {
    220.
} else {
    HEADER_INSET + 128.
};

fn explorer_options() -> WindowOptions {
    WindowOptions {
        #[cfg(not(target_family = "wasm"))]
        window_min_size: Some(size(px(740.), px(540.))),
        #[cfg(target_os = "macos")]
        titlebar: Some(TitlebarOptions {
            appears_transparent: true,
            // GPUI measures from the top edge of the button, not its center.
            traffic_light_position: Some(point(px(16.), px((HEADER_HEIGHT - 14.) / 2.))),
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod window_tests {
    use super::explorer_options;
    use gpui::{px, size};
    #[test]
    fn desktop_window_matches_main_window_configuration() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../../../src-tauri/tauri.conf.json")).unwrap();
        let main = &config["app"]["windows"][0];
        let dimension = |name: &str| px(main[name].as_f64().unwrap() as f32);
        let options = explorer_options();
        assert_eq!(
            options.window_min_size,
            Some(size(dimension("minWidth"), dimension("minHeight")))
        );
        assert!(options.is_resizable && options.is_movable && options.is_minimizable);
        let titlebar = options.titlebar.unwrap();
        if cfg!(target_os = "macos") {
            assert!(titlebar.appears_transparent);
            assert_eq!(main["titleBarStyle"], "Overlay");
            let buttons = titlebar.traffic_light_position.unwrap();
            assert_eq!(
                buttons.x,
                px(main["trafficLightPosition"]["x"].as_f64().unwrap() as f32)
            );
        } else {
            assert!(!titlebar.appears_transparent);
            assert!(titlebar.traffic_light_position.is_none());
        }
    }
}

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
                    ..explorer_options()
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

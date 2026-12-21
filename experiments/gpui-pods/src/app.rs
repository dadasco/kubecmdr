#[cfg(feature = "live")]
mod about;
#[cfg(feature = "live")]
mod console_selection;
#[cfg(any(feature = "volume-browser", feature = "pod-files"))]
mod file_browser;
mod input;
#[cfg(all(feature = "live", target_os = "macos"))]
mod mac_menu;
mod style;
mod table;
#[cfg(feature = "volume-browser")]
mod volume_session;
#[cfg(feature = "volume-browser")]
mod volume_window;
#[cfg(all(feature = "live", target_family = "wasm"))]
mod web_focus;
mod workspace;
use gpui::{prelude::*, *};
use workspace::Explorer;
const HEADER_HEIGHT: f32 = if cfg!(target_family = "wasm") {
    44.
} else {
    42.
};

#[derive(Clone, Copy)]
struct WindowHeader {
    fullscreen: bool,
}

impl WindowHeader {
    fn new(fullscreen: bool) -> Self {
        Self { fullscreen }
    }

    fn inset(self) -> f32 {
        if cfg!(target_os = "macos") && !self.fullscreen {
            92.
        } else {
            12.
        }
    }

    fn cluster_left(self) -> f32 {
        if cfg!(target_family = "wasm") {
            220.
        } else {
            self.inset() + 128.
        }
    }

    #[cfg(target_os = "macos")]
    fn should_zoom(self, event: &ClickEvent) -> bool {
        !self.fullscreen
            && matches!(event, ClickEvent::Mouse(click)
            if click.up.button == MouseButton::Left && click.up.click_count == 2)
    }

    fn titlebar_space(self) -> impl IntoElement {
        let space = div().flex_1();
        // Keep the zoom target separate from header buttons and the native controls.
        #[cfg(target_os = "macos")]
        let space = space
            .id("titlebar-space")
            .h_full()
            .on_click(move |event, w, cx| {
                if self.should_zoom(event) {
                    w.zoom_window();
                    cx.stop_propagation();
                }
            });
        space
    }

    fn exit_button(self) -> Option<Stateful<Div>> {
        self.fullscreen.then(|| {
            const LABEL: &str = "Exit Full Screen";
            style::control("exit-fullscreen", LABEL)
                .bg(rgb(style::RAISED))
                .border_color(rgb(0x514853))
                .hover(|el| el.bg(rgb(0x514853)))
                .child(style::icon("Minimize2").text_color(rgb(style::LIGHT)))
                .tooltip(|_, cx| cx.new(|_| style::Tip(LABEL.into())).into())
                .on_click(|_, w, _| {
                    if w.is_simple_fullscreen() {
                        w.toggle_simple_fullscreen();
                    } else if w.is_fullscreen() {
                        w.toggle_fullscreen();
                    }
                })
        })
    }
}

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
    use super::{WindowHeader, explorer_options};
    use gpui::{px, size};

    #[test]
    fn fullscreen_reclaims_the_controls_inset_and_moves_the_cluster_menu() {
        let normal = WindowHeader::new(false);
        let full = WindowHeader::new(true);
        assert_eq!(
            normal.inset(),
            if cfg!(target_os = "macos") { 92. } else { 12. }
        );
        assert_eq!(full.inset(), 12.);
        assert_eq!(full.cluster_left(), 140.);
        assert_eq!(
            normal.cluster_left() - full.cluster_left(),
            normal.inset() - full.inset()
        );
        assert!(!normal.fullscreen && full.fullscreen);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_titlebar_zooms_only_on_a_windowed_primary_double_click() {
        use gpui::{ClickEvent, MouseButton, MouseClickEvent, MouseDownEvent, MouseUpEvent};
        let click = |button, click_count| {
            ClickEvent::Mouse(MouseClickEvent {
                down: MouseDownEvent {
                    button,
                    click_count,
                    ..Default::default()
                },
                up: MouseUpEvent {
                    button,
                    click_count,
                    ..Default::default()
                },
            })
        };
        let windowed = WindowHeader::new(false);
        let double = click(MouseButton::Left, 2);
        assert!(windowed.should_zoom(&double));
        assert!(!WindowHeader::new(true).should_zoom(&double));
        assert!(!windowed.should_zoom(&click(MouseButton::Left, 1)));
        assert!(!windowed.should_zoom(&click(MouseButton::Left, 3)));
        assert!(!windowed.should_zoom(&click(MouseButton::Right, 2)));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_decodes_the_desktop_icon() {
        let icon = super::desktop_icon().expect("bundled kubecmdr icon");
        assert!(icon.isValid());
        assert_eq!(icon.size().width, icon.size().height);
        assert!(icon.size().width >= 128.);
    }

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

#[cfg(target_os = "macos")]
fn desktop_icon() -> Option<objc2::rc::Retained<objc2_app_kit::NSImage>> {
    use objc2::AnyThread;
    use objc2_app_kit::NSImage;
    let data =
        objc2_foundation::NSData::with_bytes(include_bytes!("../../../src-tauri/icons/icon.icns"));
    NSImage::initWithData(NSImage::alloc(), &data)
}

#[cfg(target_os = "macos")]
fn install_dock_icon() {
    // A standalone executable has no app bundle to supply CFBundleIconFile.
    let main = objc2::MainThreadMarker::new().expect("GPUI runs on the main thread");
    let app = objc2_app_kit::NSApplication::sharedApplication(main);
    if let Some(icon) = desktop_icon() {
        // SAFETY: AppKit requires a non-null NSImage on the main thread.
        unsafe { app.setApplicationIconImage(Some(&icon)) };
    }
}

fn launch(app: Application, args: String) {
    app.with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            #[cfg(target_os = "macos")]
            install_dock_icon();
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

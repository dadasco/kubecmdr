//! Local, build-time information. Opening this view never creates a host.
use crate::style::*;
use gpui::{prelude::*, *};
use std::sync::Arc;

pub const TITLE: &str = "About kubecmdr";
const VERSION: &str = concat!("Version ", env!("KUBECMDR_VERSION"));
const TERMS: &str = concat!(
    include_str!("../../../LICENSE"),
    "\n\nLucide 1.91.0\n",
    include_str!("../assets/Lucide-LICENSE"),
);
const MONO: &str = if cfg!(target_family = "wasm") {
    "Fira Mono"
} else if cfg!(target_os = "macos") {
    "Menlo"
} else if cfg!(target_os = "windows") {
    "Consolas"
} else {
    "monospace"
};

pub struct About {
    logo: Arc<Image>,
    terms: FocusHandle,
    scroll: ScrollHandle,
    #[cfg(target_family = "wasm")]
    close: FocusHandle,
}

#[cfg(target_family = "wasm")]
pub struct Dismiss;
#[cfg(target_family = "wasm")]
impl EventEmitter<Dismiss> for About {}

impl About {
    pub fn new(w: &mut Window, cx: &mut Context<Self>) -> Self {
        let terms = cx.focus_handle().tab_index(0).tab_stop(true);
        #[cfg(target_family = "wasm")]
        let close = cx.focus_handle().tab_index(0).tab_stop(true);
        #[cfg(target_family = "wasm")]
        w.focus(&close, cx);
        #[cfg(not(target_family = "wasm"))]
        w.focus(&terms, cx);
        Self {
            logo: Arc::new(Image::from_bytes(
                ImageFormat::Svg,
                include_bytes!("../../../src/port-side.svg").to_vec(),
            )),
            terms,
            scroll: ScrollHandle::new(),
            #[cfg(target_family = "wasm")]
            close,
        }
    }

    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let mut offset = self.scroll.offset();
        let bottom = -self.scroll.max_offset().y;
        let step = (self.scroll.bounds().size.height - px(19.)).max(px(19.));
        match e.keystroke.key.as_str() {
            "escape" => {
                #[cfg(target_family = "wasm")]
                cx.emit(Dismiss);
                #[cfg(not(target_family = "wasm"))]
                w.remove_window();
            }
            "tab" => {
                #[cfg(target_family = "wasm")]
                if self.terms.is_focused(w) {
                    w.focus(&self.close, cx)
                } else {
                    w.focus(&self.terms, cx)
                }
                #[cfg(not(target_family = "wasm"))]
                w.focus(&self.terms, cx)
            }
            "up" => offset.y += px(38.),
            "down" => offset.y -= px(38.),
            "pageup" => offset.y += step,
            "pagedown" => offset.y -= step,
            "home" => offset.y = px(0.),
            "end" => offset.y = bottom,
            _ => return,
        }
        offset.y = offset.y.clamp(bottom, px(0.));
        self.scroll.set_offset(offset);
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for About {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let web = cfg!(target_family = "wasm");
        let width = f32::from(w.viewport_size().width);
        let height = f32::from(w.viewport_size().height);
        let heading = line()
            .py(px(16.))
            .gap(px(14.))
            .child(img(self.logo.clone()).w(px(52.)).h(px(56.)).flex_shrink_0())
            .child(
                column()
                    .flex_1()
                    .child(
                        div()
                            .text_size(px(22.))
                            .line_height(px(29.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .when(web, |el| el.font_family("Connections Sans"))
                            .child(if web { TITLE } else { "kubecmdr" }),
                    )
                    .child(VERSION)
                    .child("© 2026 Dadasco sp. z o.o."),
            );
        #[cfg(target_family = "wasm")]
        let heading = heading.child(
            control("close-about", "Close")
                .track_focus(&self.close)
                .self_start()
                .border_0()
                .child(icon("X"))
                .on_click(cx.listener(|_, _, _, cx| cx.emit(Dismiss))),
        );
        let terms = column()
            .id("about-license")
            .track_focus(&self.terms)
            .focus_label("License and third-party notices", "")
            .border_t_1()
            .border_color(rgb(LINE))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .when(web, |el| el.max_h(px(height * 0.72)))
            .child(
                div()
                    .flex_shrink_0()
                    .w_full()
                    .pt(px(14.))
                    .font_family(MONO)
                    .text_size(px(12.))
                    .line_height(px(18.6))
                    .child(TERMS),
            );
        let content = column()
            .bg(rgb(WHITE))
            .text_color(rgb(INK))
            .px(px((width * 0.04).clamp(12., 22.)))
            .pb(px(16.))
            .text_size(px(13.))
            .line_height(px(19.))
            .on_key_down(cx.listener(Self::key))
            .child(heading)
            .child(terms);
        #[cfg(target_family = "wasm")]
        return column()
            .absolute()
            .inset_0()
            .items_center()
            .justify_center()
            .bg(rgba(0x30232a55))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .child(
                content
                    .id("about-dialog")
                    .role(accesskit::Role::Dialog)
                    .aria_label(TITLE)
                    .font_family("Inter")
                    .w(px((width - 24.).clamp(0., 720.)))
                    .max_h(px((height - 24.).max(0.)))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(rgb(LINE))
                    .shadow_lg(),
            );
        #[cfg(not(target_family = "wasm"))]
        content.size_full()
    }
}

#[cfg(not(target_family = "wasm"))]
pub use desktop::install_menu;

#[cfg(not(target_family = "wasm"))]
pub(crate) mod desktop {
    use super::{About, TITLE};
    use crate::workspace::Explorer;
    use gpui::*;

    actions!(kubecmdr, [ShowAbout, Quit]);

    fn window(cx: &App) -> Option<WindowHandle<About>> {
        cx.windows()
            .iter()
            .find_map(|handle| handle.downcast::<About>())
    }

    impl Explorer {
        pub(crate) fn show_about(&mut self, _w: &mut Window, cx: &mut Context<Self>) {
            if self.opening_about.is_some() {
                return;
            }
            // The explorer owns the request, so closing it cancels pending opens.
            self.opening_about = Some(cx.spawn(async move |weak, cx| {
                let existing = cx.update(|cx| window(cx));
                if let Some(window) = existing {
                    let _ = window.update(cx, |_, w, _| w.activate_window());
                } else {
                    let bounds =
                        cx.update(|cx| Bounds::centered(None, size(px(800.), px(700.)), cx));
                    let result = cx
                        .open_window(
                            WindowOptions {
                                window_bounds: Some(WindowBounds::Windowed(bounds)),
                                window_min_size: Some(size(px(340.), px(300.))),
                                ..Default::default()
                            },
                            |w, cx| {
                                w.set_window_title(TITLE);
                                cx.new(|cx| About::new(w, cx))
                            },
                        )
                        .await;
                    if result.is_err() {
                        eprintln!("Could not open About kubecmdr");
                    }
                }
                let _ = weak.update(cx, |this, _| this.opening_about = None);
            }));
        }
    }

    pub fn install_menu(w: &Window, cx: &mut Context<Explorer>) {
        let owner = w
            .window_handle()
            .downcast::<Explorer>()
            .expect("explorer window");
        cx.on_release(|_, cx| {
            cx.defer(|cx| {
                if let Some(about) = window(cx) {
                    let _ = about.update(cx, |_, w, _| w.remove_window());
                }
            });
        })
        .detach();
        let app: &mut App = cx;
        app.on_action(move |_: &ShowAbout, cx| {
            cx.defer(move |cx| {
                let _ = owner.update(cx, Explorer::show_about);
            });
        });
        app.on_action(move |_: &Quit, cx| {
            cx.defer(move |cx| {
                let _ = owner.update(cx, |this, w, cx| {
                    if this.can_quit(w, cx) {
                        cx.quit()
                    } else {
                        w.activate_window()
                    }
                });
            });
        });
        app.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
        #[cfg(target_os = "macos")]
        crate::mac_menu::install(app);
        app.set_menus(menus());
    }
    #[cfg(target_os = "macos")]
    fn menus() -> Vec<Menu> {
        crate::mac_menu::menus()
    }
    #[cfg(not(target_os = "macos"))]
    fn menus() -> Vec<Menu> {
        vec![Menu::new("kubecmdr").items([
            MenuItem::action(TITLE, ShowAbout),
            MenuItem::Separator,
            MenuItem::action("Quit kubecmdr", Quit),
        ])]
    }
    #[cfg(all(test, target_os = "macos"))]
    mod tests {
        use super::{MenuItem, Quit, menus};
        #[test]
        fn macos_menu_matches_the_desktop_sections_and_protected_actions() {
            let sections = menus();
            assert_eq!(
                sections
                    .iter()
                    .map(|m| m.name.as_ref())
                    .collect::<Vec<&str>>(),
                ["kubecmdr", "File", "Edit", "View", "Window", "Help"]
            );
            let actions = |index: usize| {
                sections[index]
                    .items
                    .iter()
                    .filter_map(|item| match item {
                        MenuItem::Action { name, .. } => Some(name.to_string()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                actions(2),
                ["Undo", "Redo", "Cut", "Copy", "Paste", "Select All"]
            );
            assert!(
                matches!(sections[0].items.last(),Some(MenuItem::Action {action,..}) if action.as_any().is::<Quit>())
            );
            for index in [1, 4] {
                assert_eq!(actions(index).last().unwrap(), "Close Window");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{TERMS, VERSION};
    #[test]
    fn about_matches_application_version_and_complete_license_notices() {
        let manifest: serde_json::Value =
            serde_json::from_str(include_str!("../../../package.json")).unwrap();
        assert_eq!(
            VERSION,
            format!("Version {}", manifest["version"].as_str().unwrap())
        );
        assert!(TERMS.starts_with(include_str!("../../../LICENSE")));
        assert!(TERMS.contains("Lucide 1.91.0"));
        assert!(TERMS.contains("2026 Lucide Icons and Contributors"));
        assert!(TERMS.contains("2013-present Cole Bemis"));
    }
}

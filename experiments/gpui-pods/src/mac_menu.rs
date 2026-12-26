//! Native commands for the connected macOS desktop window.
use crate::{
    about::{
        About, TITLE,
        desktop::{Quit, ShowAbout},
    },
    workspace::Explorer,
};
use gpui::{prelude::*, *};

actions!(
    kubecmdr,
    [
        HideApp,
        HideOthers,
        ShowAll,
        CloseWindow,
        Minimize,
        Zoom,
        FullScreen,
        Undo,
        Redo,
        Cut,
        CopyText,
        Paste,
        SelectAll
    ]
);

pub fn menus() -> Vec<Menu> {
    use MenuItem::Separator;
    let close = || MenuItem::action("Close Window", CloseWindow);
    vec![
        Menu::new("kubecmdr").items([
            MenuItem::action(TITLE, ShowAbout),
            Separator,
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            Separator,
            MenuItem::action("Hide kubecmdr", HideApp),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            Separator,
            MenuItem::action("Quit kubecmdr", Quit),
        ]),
        Menu::new("File").items([close()]),
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", Undo, OsAction::Undo),
            MenuItem::os_action("Redo", Redo, OsAction::Redo),
            Separator,
            MenuItem::os_action("Cut", Cut, OsAction::Cut),
            MenuItem::os_action("Copy", CopyText, OsAction::Copy),
            MenuItem::os_action("Paste", Paste, OsAction::Paste),
            MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
        ]),
        Menu::new("View").items([MenuItem::action("Toggle Full Screen", FullScreen)]),
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action("Zoom", Zoom),
            Separator,
            close(),
        ]),
        Menu::new("Help").items([MenuItem::action(TITLE, ShowAbout)]),
    ]
}

fn with_window(cx: &mut App, command: fn(&mut Window)) {
    if let Some(window) = cx.active_window() {
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, w, _| command(w));
        });
    }
}

pub fn install(app: &mut App) {
    app.on_action(|_: &HideApp, cx| cx.hide());
    app.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    app.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    app.on_action(|_: &CloseWindow, cx| {
        let Some(active) = cx.active_window() else {
            return;
        };
        cx.defer(move |cx| {
            if let Some(owner) = active.downcast::<Explorer>() {
                let _ = owner.update(cx, Explorer::close_from_menu);
            } else if let Some(about) = active.downcast::<About>() {
                let _ = about.update(cx, |_, w, _| w.remove_window());
            }
            #[cfg(feature = "volume-browser")]
            if let Some(browser) = active.downcast::<crate::volume_window::Browser>() {
                // Removing the browser releases its session through the normal cleanup hook.
                let _ = browser.update(cx, |_, w, _| w.remove_window());
            }
        });
    });
    app.on_action(|_: &Minimize, cx| with_window(cx, |w| w.minimize_window()));
    app.on_action(|_: &Zoom, cx| {
        with_window(cx, |w| {
            if !w.is_fullscreen() && !w.is_simple_fullscreen() {
                w.zoom_window();
            }
        })
    });
    app.on_action(|_: &FullScreen, cx| {
        with_window(cx, |w| {
            if w.is_simple_fullscreen() {
                w.toggle_simple_fullscreen()
            } else {
                w.toggle_fullscreen()
            }
        })
    });
    let field = Some("KubecmdrField");
    let clipboard = Some("KubecmdrField || KubecmdrTerminal");
    let document = Some("KubecmdrDocument");
    app.bind_keys([
        KeyBinding::new("cmd-h", HideApp, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-w", CloseWindow, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new("ctrl-cmd-f", FullScreen, None),
        KeyBinding::new("cmd-z", Undo, document),
        KeyBinding::new("cmd-shift-z", Redo, document),
        KeyBinding::new("cmd-x", Cut, field),
        KeyBinding::new(
            "cmd-c",
            CopyText,
            Some("KubecmdrField || KubecmdrTerminal || KubecmdrReadOnly"),
        ),
        KeyBinding::new("cmd-v", Paste, clipboard),
        KeyBinding::new(
            "cmd-a",
            SelectAll,
            Some("KubecmdrField || KubecmdrReadOnly"),
        ),
    ]);
}

#[derive(Clone, Copy, PartialEq)]
pub enum Target {
    ReadOnly,
    Field,
    Document,
    #[cfg(feature = "pod-shells")]
    Terminal,
}

// Route menu clicks through the same editing and clipboard rules as physical keys.
// Action listeners on the focused element also drive native menu validation.
pub fn edit_target<V: 'static>(
    el: Stateful<Div>,
    target: Target,
    key: impl Fn(&mut V, &KeyDownEvent, &mut Window, &mut Context<V>) + Copy + 'static,
    cx: &Context<V>,
) -> Stateful<Div> {
    let dispatch = move |name| KeyDownEvent {
        keystroke: Keystroke::parse(name).expect("static Edit shortcut"),
        is_held: false,
        prefer_character_input: false,
    };
    let el = el.on_action(
        cx.listener(move |view, _: &CopyText, w, cx| key(view, &dispatch("cmd-c"), w, cx)),
    );
    if target == Target::ReadOnly {
        return el.key_context("KubecmdrReadOnly").on_action(
            cx.listener(move |view, _: &SelectAll, w, cx| key(view, &dispatch("cmd-a"), w, cx)),
        );
    }
    let el = el
        .on_action(cx.listener(move |view, _: &Paste, w, cx| key(view, &dispatch("cmd-v"), w, cx)));
    #[cfg(feature = "pod-shells")]
    if target == Target::Terminal {
        return el.key_context("KubecmdrTerminal");
    }
    let el = el
        .on_action(cx.listener(move |view, _: &Cut, w, cx| key(view, &dispatch("cmd-x"), w, cx)))
        .on_action(
            cx.listener(move |view, _: &SelectAll, w, cx| key(view, &dispatch("cmd-a"), w, cx)),
        );
    if target == Target::Document {
        el.key_context("KubecmdrField KubecmdrDocument")
            .on_action(
                cx.listener(move |view, _: &Undo, w, cx| key(view, &dispatch("cmd-z"), w, cx)),
            )
            .on_action(
                cx.listener(move |view, _: &Redo, w, cx| {
                    key(view, &dispatch("cmd-shift-z"), w, cx)
                }),
            )
    } else {
        el.key_context("KubecmdrField")
    }
}

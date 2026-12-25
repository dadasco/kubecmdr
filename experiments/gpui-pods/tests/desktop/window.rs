//! Exercise the real preview in a disposable profile. Only the two synthetic
//! windows are eligible for capture. No global input or desktop capture.
#[path = "../../src/live/native.rs"]
mod adapter;
include!("../../src/app.rs");

use std::{env, fs, path::PathBuf, process::Command, time::Duration};

const TITLE: &str = "kubecmdr UI fixture";
const CONFIG: &str = include_str!("../../../../fixtures/local/mixed.yaml");

fn main() {
    // Set the profile before initializing GPUI or any worker threads.
    if env::args_os().nth(1).is_none() {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join(".kube")).unwrap();
        fs::write(home.path().join(".kube/config"), CONFIG).unwrap();
        let status = Command::new(env::current_exe().unwrap())
            .arg(home.path())
            .env("HOME", home.path())
            .env("USERPROFILE", home.path())
            .env_remove("GOOGLE_APPLICATION_CREDENTIALS")
            .env_remove("KUBECONFIG")
            .status()
            .unwrap();
        assert!(status.success(), "desktop UI check failed");
        assert!(home.path().join("passed").is_file(), "incomplete UI check");
        return;
    }
    let home = PathBuf::from(env::args_os().nth(1).unwrap());
    assert_eq!(env::home_dir().as_ref(), Some(&home));
    assert_eq!(
        fs::read_to_string(home.join(".kube/config")).unwrap(),
        CONFIG
    );
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(90));
        eprintln!("desktop UI check timed out");
        std::process::exit(1)
    });
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            let open = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                        None,
                        size(px(940.), px(670.)),
                        cx,
                    ))),
                    ..Default::default()
                },
                |w, cx| {
                    w.set_window_title(TITLE);
                    cx.new(|cx| Explorer::new("", w, cx))
                },
            );
            cx.activate(true);
            cx.spawn(async move |cx| {
                let main = AnyWindowHandle::from(open.await.expect("interactive desktop required"));
                let exec = cx.background_executor().clone();
                let pause = || exec.timer(Duration::from_millis(500));
                pause().await;
                capture(main, "connections", cx).await;
                main.update(cx, |_, w, cx| {
                    let first = w.focused(cx).unwrap();
                    key("tab", w, cx);
                    assert_ne!(w.focused(cx).unwrap(), first);
                })
                .unwrap();
                pause().await;
                main.update(cx, |_, w, cx| key("enter", w, cx)).unwrap();
                let mut about = None;
                for _ in 0..20 {
                    pause().await;
                    about = cx.update(|cx| {
                        cx.windows()
                            .into_iter()
                            .find(|h| h.downcast::<about::About>().is_some())
                    });
                    if about.is_some() {
                        break;
                    }
                }
                let about = about.expect("Enter after Tab opens About");
                capture(about, "about", cx).await;
                for k in ["end", "home", "pagedown", "pageup", "tab", "escape"] {
                    about.update(cx, |_, w, cx| key(k, w, cx)).unwrap();
                }
                pause().await;
                cx.update(|cx| assert_eq!(cx.windows().len(), 1));
                main.update(cx, |_, w, cx| {
                    key("shift-tab", w, cx);
                    w.resize(size(px(400.), px(620.)));
                })
                .unwrap();
                pause().await;
                capture(main, "compact", cx).await;
                fs::write(home.join("passed"), b"ok").unwrap();
                main.update(cx, |_, w, _| w.remove_window()).unwrap();
                println!("Desktop UI keyboard and resize check passed");
            })
            .detach();
        });
}

fn key(name: &'static str, w: &mut Window, cx: &mut App) {
    let keystroke = Keystroke::parse(name).unwrap();
    let handled = w.dispatch_keystroke(keystroke.clone(), cx);
    if name == "enter" {
        w.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
    } else {
        assert!(handled, "unhandled {name}");
    }
}

async fn capture(handle: AnyWindowHandle, name: &'static str, cx: &mut AsyncApp) {
    let title = if name == "about" { about::TITLE } else { TITLE };
    handle
        .update(cx, |_, w, _| {
            // The capture programs check the native title and owner PID.
            // GPUI 0.3's Windows backend inherits the empty get_title default.
            let size = w.viewport_size();
            assert!(size.height > px(0.) && size.width > px(0.));
            println!("{name} client {size:?}");
            if name == "compact" {
                assert!(size.width <= px(420.));
            } else {
                assert!(size.width > px(540.));
            }
        })
        .unwrap();
    let Some(dir) = env::var_os("GPUI_UI_OUTPUT") else {
        return;
    };
    let path = PathBuf::from(dir).join(format!("{name}.png"));
    cx.background_executor()
        .spawn(async move {
            let scripts = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/desktop");
            let mut cmd = if cfg!(windows) {
                let mut cmd = Command::new("pwsh");
                cmd.args(["-NoProfile", "-File"])
                    .arg(scripts.join("capture.ps1"));
                cmd
            } else {
                let mut cmd = Command::new("swift");
                cmd.arg(scripts.join("capture.swift"));
                cmd
            };
            let status = cmd
                .arg(std::process::id().to_string())
                .arg(title)
                .arg(&path)
                .status()
                .unwrap();
            assert!(
                status.success() && fs::metadata(path).unwrap().len() > 1024,
                "failed to capture {name}"
            );
        })
        .await;
}

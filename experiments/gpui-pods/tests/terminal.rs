#![cfg(feature = "pod-shells")]
use base64::{Engine as _, engine::general_purpose::STANDARD};
use gpui_pods::terminal::{MAX_INPUT, Phase, Terminal, key};
use serde_json::{Value, json};

fn frame(n: u64, payload: Value) -> Value {
    json!({"subscription":"stream","generation":7,"sequence":n,"payload":payload})
}
fn output(n: u64, bytes: &[u8]) -> Value {
    frame(
        n,
        json!({"type":"shellOutput","data":STANDARD.encode(bytes)}),
    )
}
fn ready() -> Terminal {
    let mut t = Terminal::new("one".into(), 7);
    t.accept(frame(1, json!({"type":"shellReady"})));
    assert_eq!(t.phase(), Phase::Active);
    t
}

#[test]
fn no_input_before_ready_or_after_exit_and_only_one_close() {
    let mut t = Terminal::new("one".into(), 7);
    t.input(b"ignored");
    t.resize(100, 33);
    assert!(t.next_control().is_none());
    t.accept(frame(1, json!({"type":"shellReady"})));
    assert_eq!(
        t.next_control().unwrap(),
        json!({"type":"shellResize","shell":"stream","connection":"one","cols":100,"rows":33})
    );
    t.ack(Ok(json!({"type":"shellAck"})));
    assert!(t.next_control().is_none());
    t.input(b"abc");
    assert_eq!(t.next_control().unwrap()["data"], "YWJj");
    t.accept(frame(2, json!({"type":"shellExit","code":0})));
    t.input(b"ignored");
    t.ack(Err("shellUnavailable".into()));
    assert!(t.next_control().is_none());
    t.accept(frame(3, json!({"type":"end"})));
    assert_eq!(t.phase(), Phase::Exited(Some(0)));
    assert!(t.close().is_none());
    let mut t = ready();
    assert_eq!(
        t.close().unwrap(),
        json!({"type":"shellClose","shell":"stream","connection":"one"})
    );
    assert!(t.close().is_none());
}
#[test]
fn invalid_receipts_and_unrelated_frames_fail_closed() {
    for bad in [
        frame(2, json!({"type":"shellReady"})),
        output(3, b"data"),
        frame(2, json!({"type":"end"})),
        frame(2, json!({"type":"shellOutput","data":"!"})),
        frame(2, json!({"type":"shellExit"})),
        output(2, &vec![0; 16385]),
        {
            let mut v = output(2, b"data");
            v["subscription"] = json!("other");
            v
        },
        {
            let mut v = output(2, b"data");
            v["generation"] = json!(9);
            v
        },
    ] {
        let mut t = ready();
        t.accept(bad);
        assert!(matches!(t.phase(), Phase::Failed(_)));
        assert_eq!(t.screen().contents(), "");
        t.input(b"no");
        assert!(t.next_control().is_none());
    }
    let mut t = ready();
    t.input(b"text");
    t.next_control().unwrap();
    t.ack(Ok(json!({"type":"wrong"})));
    assert!(matches!(t.phase(), Phase::Failed(_)));
}
#[test]
fn ordered_chunks_resize_and_pending_limit() {
    let mut t = ready();
    t.input(&vec![65; MAX_INPUT]);
    let first = t.next_control().unwrap();
    assert_eq!(
        STANDARD
            .decode(first["data"].as_str().unwrap())
            .unwrap()
            .len(),
        16384
    );
    t.input(b"more");
    assert!(t.overflow());
    assert!(t.next_control().is_none());
    t.resize(40, 12);
    t.resize(50, 13);
    t.ack(Ok(json!({"type":"shellAck"})));
    assert_eq!(t.next_control().unwrap()["cols"], 50);
    for _ in 1..32 {
        t.ack(Ok(json!({"type":"shellAck"})));
        assert_eq!(t.next_control().unwrap()["type"], "shellInput");
    }
    t.ack(Ok(json!({"type":"shellAck"})));
    assert!(t.next_control().is_none());
}
#[test]
fn ansi_split_utf8_cursor_queries_and_paste_modes() {
    let mut t = ready();
    t.accept(output(2, b"\x1b[31mA\xc3"));
    t.accept(output(3, b"\xa9\x1b[0m\x1b[6n\x1b[?2004h\x1b[?1h"));
    assert_eq!(t.screen().contents(), "Aé");
    assert_eq!(
        t.screen().cell(0, 0).unwrap().fgcolor(),
        vt100::Color::Idx(1)
    );
    assert_eq!(
        t.next_control().unwrap()["data"],
        STANDARD.encode(b"\x1b[1;3R")
    );
    t.ack(Ok(json!({"type":"shellAck"})));
    t.paste("line1\nline2");
    assert_eq!(
        t.next_control().unwrap()["data"],
        STANDARD.encode(b"\x1b[200~line1\rline2\x1b[201~")
    );
    assert_eq!(
        key("up", false, false, t.screen().application_cursor()),
        Some("\x1bOA".into())
    );
    assert_eq!(key("c", true, false, false), Some("\x03".into()));
    assert_eq!(key("tab", false, true, false), None);
    assert_eq!(key("backspace", false, false, false), Some("\x7f".into()));
}

#[test]
fn clipboard_gestures_follow_host_shortcuts() {
    use gpui_pods::terminal::clipboard_modifier;
    assert!(clipboard_modifier(true, true, false, false));
    assert!(!clipboard_modifier(true, false, true, false));
    assert_eq!(key("v", true, false, false).as_deref(), Some("\x16"));
    assert!(clipboard_modifier(false, false, true, false));
    assert!(!clipboard_modifier(false, false, true, true));
    assert!(!clipboard_modifier(true, true, false, true));
}

#[test]
fn split_and_unterminated_osc_do_not_reach_the_screen_or_input() {
    let mut t = ready();
    t.accept(output(2, b"A\x1b"));
    t.accept(output(3, b"]52;c;"));
    for seq in 4..68 {
        t.accept(output(seq, &[b'x'; 16384]));
    }
    assert_eq!(t.screen().contents(), "A");
    t.accept(output(68, b"\x07B\x1b]8;;url\x1b"));
    t.accept(output(69, b"\\C\x1b\x00]ignored\x18D\x1b[32mE"));
    assert_eq!(t.screen().contents(), "ABCDE");
    assert!(t.next_control().is_none());
}

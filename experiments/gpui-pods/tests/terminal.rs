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

use gpui_pods::terminal::{Button::*, Mouse::*};

fn captured(t: &mut Terminal) -> Vec<u8> {
    let v = t.next_control().unwrap();
    assert_eq!(v["type"], "shellInput");
    assert_eq!(v["shell"], "stream");
    t.ack(Ok(json!({"type":"shellAck"})));
    STANDARD.decode(v["data"].as_str().unwrap()).unwrap()
}

#[test]
fn shell_mouse_reports_follow_the_active_protocol_and_grid() {
    let mut t = ready();
    t.mouse(Down(Left), 0, 0, false, false);
    assert!(t.next_control().is_none());
    t.accept(output(2, b"\x1b[?1002h\x1b[?10"));
    t.accept(output(3, b"06h"));
    t.mouse(Move(None), 3, 4, false, false);
    t.mouse(Move(Some(Left)), 3, 4, false, false);
    t.mouse(Up(Left), 3, 4, false, false);
    assert!(t.next_control().is_none(), "no orphan gestures");
    t.mouse(Down(Left), 0, 0, false, false);
    t.mouse(Move(Some(Left)), 3, 4, false, false);
    t.mouse(Move(Some(Left)), 3, 4, false, false);
    t.mouse(Up(Left), 3, 4, false, false);
    t.mouse(WheelUp, 79, 23, true, true);
    t.mouse(WheelDown, 80, 24, false, false);
    assert_eq!(
        captured(&mut t),
        b"\x1b[<0;1;1M\x1b[<32;4;5M\x1b[<0;4;5m\x1b[<88;80;24M"
    );
    t.accept(output(4, b"\x1b[?1003h"));
    t.mouse(Move(None), 3, 4, false, false);
    t.mouse(Move(None), 3, 4, false, false);
    assert_eq!(captured(&mut t), b"\x1b[<35;4;5M");
    t.accept(output(5, b"\x1b[?1003l"));
    assert!(!t.tracking_mouse());
    t.mouse(Down(Left), 0, 0, false, false);
    assert!(t.next_control().is_none());
}

#[test]
fn legacy_mouse_reports_are_binary_bounded_and_stop_at_exit() {
    let mut t = ready();
    t.resize(300, 24);
    assert_eq!(t.next_control().unwrap()["type"], "shellResize");
    t.ack(Ok(json!({"type":"shellAck"})));
    t.accept(output(2, b"\x1b[?9h"));
    t.mouse(Down(Right), 222, 0, true, true);
    t.mouse(Up(Right), 222, 0, false, false);
    t.mouse(Down(Left), 223, 0, false, false);
    t.mouse(WheelDown, 1, 1, false, false);
    assert_eq!(captured(&mut t), b"\x1b[M\"\xff!");
    t.accept(output(3, b"\x1b[?1000h"));
    t.mouse(Down(Middle), 0, 0, false, false);
    t.mouse(Move(Some(Middle)), 2, 3, false, false);
    t.mouse(Up(Middle), 1, 0, false, false);
    assert_eq!(captured(&mut t), b"\x1b[M!!!\x1b[M#\"!");
    t.accept(frame(4, json!({"type":"shellExit","code":0})));
    assert!(!t.tracking_mouse());
    t.mouse(Down(Left), 0, 0, false, false);
    assert!(t.next_control().is_none());
}

#[test]
fn legacy_mouse_release_at_a_wide_column_ends_the_original_drag() {
    let mut t = ready();
    t.resize(300, 24);
    assert_eq!(t.next_control().unwrap()["type"], "shellResize");
    t.ack(Ok(json!({"type":"shellAck"})));
    t.accept(output(2, b"\x1b[?1002h"));
    t.mouse(Down(Left), 0, 1, false, false);
    t.mouse(Up(Left), 250, 1, false, false);
    t.mouse(Move(Some(Left)), 1, 1, false, false);
    assert_eq!(captured(&mut t), b"\x1b[M !\"\x1b[M#\xff\"");
}

#[test]
fn scrollback_is_local_and_preserves_the_live_prompt() {
    let mut t = ready();
    t.accept(output(2, "row\r\n".repeat(2200).as_bytes()));
    t.accept(output(3, b"latest $ \x1b[?1003h\x1b[?1006h"));
    t.mouse(Down(Left), 1, 0, false, false);
    assert_eq!(captured(&mut t), b"\x1b[<0;2;1M");
    t.scroll(3000);
    assert_eq!(t.screen().scrollback(), 2000);
    assert!(!t.tracking_mouse());
    t.mouse(Move(None), 1, 0, false, false);
    t.scroll(-3000);
    assert!(t.screen().contents().contains("latest $"));
    t.mouse(Move(Some(Left)), 1, 0, false, false);
    assert!(t.next_control().is_none());
    assert!(t.tracking_mouse());
}

#[test]
fn focus_reports_are_negotiated_per_tab_and_reset_with_the_terminal() {
    let mut t = ready();
    let mut other = ready();
    t.set_focused(true);
    assert!(t.next_control().is_none());
    t.accept(output(2, b"\x1b[?10"));
    t.accept(output(3, b"04h\x1b[5n"));
    assert_eq!(captured(&mut t), b"\x1b[I\x1b[0n");
    t.set_focused(true);
    t.set_focused(false);
    t.set_focused(false);
    other.set_focused(true);
    assert_eq!(captured(&mut t), b"\x1b[O");
    assert!(other.next_control().is_none());
    t.accept(output(4, b"\x1b[?1004l"));
    t.set_focused(true);
    t.set_focused(false);
    assert!(t.next_control().is_none());
    t.accept(output(5, b"\x1b[?1004;1002h"));
    assert_eq!(captured(&mut t), b"\x1b[O");
    t.accept(output(6, b"\x1b"));
    t.accept(output(7, b"c"));
    t.set_focused(true);
    assert!(t.next_control().is_none());
    t.accept(output(8, b"\x1b[?1004h"));
    t.accept(frame(9, json!({"type":"shellExit","code":0})));
    t.set_focused(false);
    assert!(t.next_control().is_none());
}

#[test]
fn shell_keyboard_encodes_modifiers_and_reserves_local_history() {
    for (name, ctrl, shift, expected) in [
        ("backspace", true, false, "\x08"),
        ("delete", true, false, "\x1b[3;5~"),
        ("f2", false, true, "\x1b[1;2Q"),
        ("f12", true, true, "\x1b[24;6~"),
        ("f7", false, false, "\x1b[18~"),
        ("pageup", true, false, "\x1b[5;5~"),
        ("pagedown", true, false, "\x1b[6;5~"),
        ("3", true, false, "\x1b"),
        ("7", true, false, "\x1f"),
        ("8", true, false, "\x7f"),
    ] {
        assert_eq!(
            key(name, ctrl, shift, true).as_deref(),
            Some(expected),
            "{name}"
        );
    }
    for name in ["pageup", "pagedown", "insert"] {
        assert_eq!(key(name, false, true, false), None);
    }
    assert_eq!(key("insert", true, false, false), None);
}

#[test]
fn pixel_mode_distinguishes_motion_inside_one_cell_and_resets() {
    let mut t = ready();
    t.accept(output(2, b"\x1b[?1002;1006h\x1b[?10"));
    t.accept(output(3, b"16h\x1b[?1005l"));
    t.mouse_at(Down(Left), (1, 0), (7, 0), false, false);
    t.mouse_at(Move(Some(Left)), (1, 0), (8, 1), false, false);
    t.mouse_at(Move(Some(Left)), (1, 0), (9, 1), false, false);
    t.mouse_at(Move(Some(Left)), (1, 0), (9, 1), false, false);
    t.mouse_at(Up(Left), (1, 0), (9, 1), false, false);
    assert_eq!(
        captured(&mut t),
        b"\x1b[<0;7;0M\x1b[<32;8;1M\x1b[<32;9;1M\x1b[<0;9;1m"
    );

    t.accept(output(4, b"\x1b[?1006h\x1b[?1005l"));
    t.mouse_at(Down(Left), (1, 0), (10, 0), false, false);
    assert_eq!(captured(&mut t), b"\x1b[<0;2;1M");
    t.accept(output(5, b"\x1b[?1016h"));
    t.mouse_at(Up(Left), (1, 0), (10, 0), false, false);
    assert!(t.next_control().is_none());
    t.accept(output(6, b"\x1b[?1016l"));
    t.mouse_at(Down(Left), (1, 0), (10, 0), false, false);
    assert_eq!(captured(&mut t), b"\x1b[M\x20\x22\x21");
}

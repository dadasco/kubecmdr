use gpui_pods::layout::*;
#[test]
fn overlay_is_independent() {
    let mut layout = Layout::default();
    layout.overlay = Some(180.);
    assert_eq!(layout.sidebar(1200.), 220.);
    assert_eq!(layout.sidebar(390.), 180.);
    assert_eq!(layout.details(800.), 344.);
    layout.width = Some(490.);
    assert_eq!(layout.sidebar(920.), 260.);
    assert_eq!(layout.sidebar(1440.), 490.);
    assert_eq!(layout.details(260.), 100.);
}
#[test]
fn persisted_layout_is_bounded() {
    let l = Layout::decode("1,300,200,401");
    assert_eq!(l.width, Some(300.));
    assert!(l.closed);
    let bad = Layout::decode("0,NaN,-1,inf");
    assert_eq!(bad.sidebar(1200.), 220.);
    assert_eq!(bad.details(800.), 344.);
}
#[test]
fn log_wrap_defaults_on_and_round_trips_alongside_old_layouts() {
    for old in ["", "1,300,200,401", "1,300,200,401,invalid"] {
        assert!(!Layout::decode(old).unwrapped_logs);
    }
    let mut layout = Layout::decode("1,300,200,401");
    layout.unwrapped_logs = true;
    let read = Layout::decode(&layout.encode());
    assert!(read.unwrapped_logs);
    assert_eq!(read.height, Some(401.));
}

use gpui_pods::pod_logs::Tail;

#[test]
fn joins_partial_chunks_and_counts_a_partial_line() {
    let mut tail = Tail::default();
    tail.append("one\nт");
    tail.append("wo\r\n\nthree");
    assert_eq!(tail.text(), "one\nтwo\r\n\nthree");
    assert_eq!(tail.row(1), Some("тwo"));
    assert_eq!(tail.row(2), Some(""));
    assert_eq!(tail.len(), 4);
    tail.append("\n");
    assert_eq!(tail.len(), 4);
    assert_eq!(tail.row(3), Some("three"));
}
#[test]
fn drops_oldest_lines_and_keeps_unicode_tail_at_one_mib() {
    let mut tail = Tail::default();
    for i in 0..2010 {
        tail.append(&format!("row-{i}\n"));
    }
    assert_eq!(tail.len(), 2000);
    assert_eq!(tail.row(0), Some("row-10"));
    tail.append("last");
    assert_eq!(tail.row(0), Some("row-11"));
    tail.append(&"🌱".repeat(262145));
    tail.append("x");
    assert_eq!(tail.len(), 64);
    assert_eq!(tail.text().len(), 1048573);
    assert!(tail.text().ends_with("🌱x"));
}
#[test]
fn wraps_at_character_boundaries_and_filters_across_chunks() {
    let mut tail = Tail::default();
    tail.append("a🌱b\nwarning: bo");
    tail.filter("BOOM");
    assert!(tail.is_empty());
    tail.append("om");
    assert_eq!(tail.row(0), Some("warning: boom"));
    tail.filter("");
    tail.wrap(Some(2));
    assert_eq!(tail.row(0), Some("a🌱"));
    assert_eq!(tail.row(1), Some("b"));
    tail.wrap(None);
    assert_eq!(tail.row(1), Some("warning: boom"));
}

#[test]
fn copy_does_not_expose_filtered_lines_or_insert_display_breaks() {
    let mut tail = Tail::default();
    tail.append("hidden\nvisible entry\r\nanother visible");
    tail.wrap(Some(3));
    tail.filter("VISIBLE");
    assert_eq!(tail.text(), "visible entry\r\nanother visible");
    tail.filter("missing");
    assert!(tail.text().is_empty());
}
#[test]
fn unwrapped_lines_are_safe_to_shape() {
    let mut tail = Tail::default();
    let line = "X".repeat(9000);
    tail.append(&line);
    assert_eq!(tail.len(), 3);
    assert_eq!(tail.row(0).unwrap().len(), 4096);
    assert_eq!(tail.text(), line);
}

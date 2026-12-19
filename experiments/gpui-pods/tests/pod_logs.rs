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

#[test]
fn wrapped_rows_match_retained_text_after_repeated_utf8_evictions() {
    let mut tail = Tail::default();
    let mut reference = String::new();
    for i in 0..750 {
        let chunk = match i % 5 {
            0 => "a".repeat(8192),
            1 => "🌱b".repeat(1600),
            2 => "क".repeat(2100),
            3 => "c".repeat(128),
            _ => {
                if i % 61 == 0 {
                    "\r\n\nend\n".to_string()
                } else {
                    "Ω".repeat(2900)
                }
            }
        };
        tail.append(&chunk);
        reference.push_str(&chunk);
        let trim = reference.ceil_char_boundary(reference.len().saturating_sub(1024 * 1024));
        reference.drain(..trim);
        if i % 71 == 0 || i == 749 {
            let width = if i % 2 == 0 { 81 } else { 128 };
            tail.wrap(Some(width));
            assert_eq!(tail.text(), reference);
            let mut rows = 0;
            for line in reference.split_inclusive('\n') {
                let visible = line.trim_end_matches(['\n', '\r']);
                let count = visible.chars().count().div_ceil(width).max(1);
                let mut actual = String::new();
                for n in 0..count {
                    let row = tail.row(rows + n).unwrap();
                    if n + 1 < count {
                        assert_eq!(row.chars().count(), width)
                    }
                    actual.push_str(row);
                }
                assert_eq!(actual, visible);
                rows += count;
            }
            assert_eq!(tail.len(), rows);
            assert!(tail.row(rows).is_none());
        }
    }
}

#[test]
fn filters_keep_correct_offsets_across_line_limit_and_rewrapping() {
    let mut tail = Tail::default();
    tail.wrap(Some(4));
    tail.filter("match");
    for i in 0..6100 {
        if i % 2 == 0 {
            tail.append(&format!("match-{i}\n"))
        } else {
            tail.append("other\n")
        }
    }
    assert_eq!(tail.row(0), Some("matc"));
    assert_eq!(tail.row(1), Some("h-41"));
    assert_eq!(tail.len(), 3000);
    tail.wrap(None);
    assert_eq!(tail.row(999), Some("match-6098"));
    tail.filter("");
    assert_eq!(tail.row(1999), Some("other"));
}

#[test]
fn filter_reacts_to_utf8_prefix_eviction_and_reuse() {
    let mut tail = Tail::default();
    tail.append("🌱");
    tail.append(&"a".repeat(1024 * 1024 - 4));
    tail.filter("🌱");
    assert!(!tail.is_empty());
    tail.append("x");
    assert!(tail.is_empty());
    tail.append("🌱\n");
    assert!(tail.text().ends_with("x🌱\n"));
    tail.append(&"none\n".repeat(2000));
    assert!(tail.is_empty());
    tail.filter("NONE");
    assert_eq!(tail.len(), 2000);
    tail.append("new\n");
    assert_eq!(tail.len(), 1999);
}

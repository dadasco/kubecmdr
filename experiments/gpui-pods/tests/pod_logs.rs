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
    assert_eq!(tail.row(0), Some("a"));
    assert_eq!(tail.row(1), Some("🌱"));
    assert_eq!(tail.row(2), Some("b"));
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
                let mut actual = String::new();
                loop {
                    let row = tail.row(rows).unwrap();
                    let cells = unicode_width::UnicodeWidthStr::width(row);
                    assert!(cells <= width);
                    rows += 1;
                    actual.push_str(row);
                    if actual.len() >= visible.len() {
                        break;
                    }
                    assert!(cells >= width - 1);
                }
                assert_eq!(actual, visible);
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
            tail.append(&format!("match-{i}\n"));
        } else {
            tail.append("other\n");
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

#[test]
fn find_shows_context_and_navigates_non_overlapping_literal_hits() {
    let mut t = Tail::default();
    t.append("before\nA.*a.* after\nend");
    t.search("a.*", false, false);
    assert_eq!(t.text(), "before\nA.*a.* after\nend");
    assert_eq!(t.status(), "1 of 2");
    assert_eq!(t.active_row(), Some(1));
    assert_eq!(t.highlights(1), vec![(0..3, true), (3..6, false)]);
    t.advance(true);
    assert_eq!(t.status(), "2 of 2");
    assert_eq!(t.highlights(1), vec![(0..3, false), (3..6, true)]);
    t.advance(false);
    assert_eq!(t.status(), "1 of 2");
    t.search("a.*", true, false);
    assert_eq!(t.status(), "1 of 1");
    assert_eq!(t.highlights(1), vec![(3..6, true)]);
    t.search("a.*", false, true);
    assert_eq!(t.status(), "1 matching line");
    assert_eq!(t.active_row(), None);
    assert_eq!(t.text(), "A.*a.* after\n");
    assert_eq!(t.highlights(0), vec![(0..3, false), (3..6, false)]);
    t.search("no", true, true);
    assert_eq!(t.status(), "No matches");
    assert!(t.text().is_empty());
    t.search("", false, false);
    assert_eq!(t.status(), "");
    assert_eq!(t.len(), 3);
}
#[test]
fn highlight_across_wraps_uses_original_utf8_offsets_and_partial_chunks() {
    let mut t = Tail::default();
    t.wrap(Some(3));
    t.append("🌱ΨK");
    t.search("ψk🌱", false, false);
    assert_eq!(t.status(), "No matches");
    t.append("🌱!\nΨk🌱");
    assert_eq!(t.status(), "1 of 2");
    assert_eq!(t.highlights(0), vec![(4..6, true)]);
    assert_eq!(t.highlights(1), vec![(0..7, true)]);
    assert_eq!(t.highlights(3), vec![(0..3, false)]);
    assert_eq!(t.highlights(4), vec![(0..4, false)]);
    t.advance(false);
    assert_eq!(t.active_row(), Some(3));
    t.wrap(None);
    assert_eq!(t.active_row(), Some(1));
}
#[test]
fn active_match_survives_identical_lines_sliding_and_partial_eviction() {
    let mut t = Tail::default();
    t.append(&"x\n".repeat(2000));
    t.search("x", false, false);
    t.advance(false);
    t.append("x\n");
    assert_eq!(t.status(), "1 of 2000");
    t.advance(false);
    t.append("x\nx\n");
    assert_eq!(t.status(), "1 of 2000");
    let mut t = Tail::default();
    t.append("abxx");
    t.append(&" ".repeat(1048572));
    t.search("x", false, false);
    t.advance(false);
    t.append("   ");
    assert_eq!(t.status(), "1 of 1");
    assert_eq!(t.highlights(0), vec![(0..1, true)]);
    t.append(" ");
    assert_eq!(t.status(), "No matches");
    assert_eq!(t.active_row(), None);
}
#[test]
fn dense_search_navigates_across_blocks_and_line_boundaries() {
    let mut t = Tail::default();
    t.append(&"A".repeat(12001));
    t.append("\nAa");
    t.wrap(Some(128));
    t.search("aa", false, false);
    assert_eq!(t.status(), "1 of 6001");
    t.advance(true);
    assert_eq!(t.active_row(), Some(94));
    t.advance(true);
    assert_eq!(t.active_row(), Some(93));
    assert_eq!(t.highlights(93).last(), Some(&(94..96, true)));
    assert_eq!(t.highlights(0).len(), 64);
}
#[test]
fn follow_preserves_context_in_find_and_filter_limits_horizontal_scroll() {
    let mut t = Tail::default();
    t.search("hit", false, false);
    assert!(!t.append(&"x".repeat(4000)));
    assert!(t.append("\nhit\n"));
    assert!(!t.append("hit\n"));
    assert_eq!(t.longest(), 4001);
    t.filter("hit");
    assert_eq!(t.longest(), 4);
    assert!(t.append("hit\n"));
    t.search(&"x".repeat(4097), false, true);
    assert_eq!(t.status(), "Search too long");
    assert_eq!(t.text(), "");
}
#[test]
fn rechecks_boundaries_when_appending_and_trimming_multi_byte_hits() {
    let mut t = Tail::default();
    t.append(&"b".repeat(1048576 - 13));
    t.append("K🌱k🌱k");
    t.search("k🌱", false, false);
    assert_eq!(t.status(), "1 of 2");
    t.append("🌱");
    assert_eq!(t.status(), "1 of 3");
    t.append(&"b".repeat(1048576 - 14));
    assert_eq!(t.status(), "1 of 2");
    assert_eq!(t.highlights(0), vec![(4..9, true), (9..14, false)]);
    let mut t = Tail::default();
    t.append("aaaaa");
    t.append(&" ".repeat(1048576 - 5));
    t.search("aa", false, false);
    t.append(" ");
    assert_eq!(t.highlights(0), vec![(0..2, true), (2..4, false)]);
    t.append("  ");
    assert_eq!(t.highlights(0), vec![(0..2, true)]);
}

#[test]
fn batched_lines_trim_once_and_retain_the_correct_number_of_hits() {
    let mut t = Tail::default();
    t.append(&"a".repeat(1048576));
    t.search("a", false, false);
    t.advance(true);
    t.append(&"\n".repeat(1000));
    assert_eq!(t.status(), "1047576 of 1047576");
    assert_eq!(t.active_row(), Some(255));
    t.append(&"🌱a".repeat(300000));
    assert_eq!(t.status(), "1 of 209716");
    assert!(t.text().starts_with("a🌱"));
}

#[test]
fn wrap_keeps_wide_characters_and_the_active_match_in_view() {
    let mut tail = Tail::default();
    tail.wrap(Some(49));
    tail.append(&"界".repeat(47));
    tail.append("終!\n");
    assert_eq!(tail.row(0), Some("界".repeat(24).as_str()));
    assert_eq!(
        tail.row(1),
        Some(format!("{}終!", "界".repeat(23)).as_str())
    );
    tail.search("終!", true, false);
    assert_eq!(tail.active_row(), Some(1));
    assert_eq!(tail.highlights(1), vec![(69..73, true)]);
    tail.wrap(Some(48));
    assert_eq!(tail.highlights(2), vec![(0..1, true)]);
    tail.wrap(None);
    assert_eq!(tail.active_row(), Some(0));
    assert_eq!(tail.text(), format!("{}終!\n", "界".repeat(47)));
}

#[test]
fn streaming_evictions_keep_complete_unicode_rows_in_place() {
    for wrap in [Some(77), None] {
        let mut tail = Tail::default();
        tail.wrap(wrap);
        let mut text = "a".repeat(1024 * 1024 - 4);
        text.push('🌱');
        tail.append(&text);
        let second = tail.row(1).unwrap().to_owned();
        let original = tail.row(0).unwrap().len();
        for _ in 0..128 {
            tail.append("b");
        }
        let trimmed = if wrap.is_some() { 128 % original } else { 0 };
        assert_eq!(tail.row(0).unwrap().len(), original - trimmed);
        assert_eq!(tail.row(1), Some(second.as_str()));
        tail.search("🌱b", true, false);
        assert_eq!(tail.status(), "1 of 1");
        assert!(tail.row(tail.active_row().unwrap()).unwrap().contains('🌱'));
        let retained = text[128..].to_owned() + &"b".repeat(128);
        assert_eq!(tail.text(), retained);
        let mut displayed = String::new();
        for i in 0..tail.len() {
            displayed.push_str(tail.row(i).unwrap());
        }
        assert_eq!(displayed, retained);
    }
}

#[test]
fn copy_selection_rejoins_wraps_and_skips_filtered_lines() {
    use gpui_pods::selection::Span;
    let mut tail = Tail::default();
    tail.append("key🌱a\r\nhidden\nkey-b\n");
    tail.search("key", false, true);
    tail.wrap(Some(3));
    let copy = |s: Span| s.text(tail.len(), |row| tail.raw_row(row));
    assert_eq!(
        copy(Span::all(tail.len(), |row| tail.raw_row(row)).unwrap()).unwrap(),
        "key🌱a\r\nkey-b\n"
    );
    assert_eq!(copy(Span::new((2, 2), (0, 3))).unwrap(), "🌱a\r\nke");
    assert_eq!(copy(Span::new((1, 1), (2, 1))), None);
    assert_eq!(copy(Span::new((2, 0), (2, 0))), None);
    let offset = tail.offset();
    let selected = Span::all(tail.len(), |row| tail.raw_row(row)).unwrap();
    tail.append("key-more\n");
    assert_eq!(
        selected.text(tail.len(), |row| tail.raw_row(row)).unwrap(),
        "key🌱a\r\nkey-b\n"
    );
    assert_eq!(tail.offset(), offset);
    tail.append(&"x".repeat(1024 * 1024));
    assert!(tail.offset() > offset);
}

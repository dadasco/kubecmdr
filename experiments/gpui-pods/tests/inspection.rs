use gpui_pods::{
    inspection::{Inspection, Read, Snapshot},
    inventory::Inventory,
    resources::Kind,
};
use kubecmdr_model::Change;
use serde_json::{Value, json};

fn pod() -> Value {
    json!({"apiVersion":"v1","kind":"Pod","metadata":{"uid":"u","name":"demo","namespace":"blue"}})
}
fn selected(secret: bool) -> Inventory {
    if secret {
        selected_kind("Secret", "secrets")
    } else {
        selected_kind("Pod", "pods")
    }
}
fn selected_kind(name: &str, plural: &str) -> Inventory {
    let mut o = pod();
    o["kind"] = name.into();
    if name == "Secret" {
        o["keys"] = json!(["key"])
    }
    let kind:Kind=serde_json::from_value(json!({"group":"","kind":name,"version":"v1","plural":plural,"id":"resource","namespaced":true,"section":"Workloads"})).unwrap();
    let mut inv = Inventory::connected(7, kind, vec!["blue".into(), "red".into()]);
    inv.apply(
        1,
        Change::Snapshot {
            generation: 7,
            resource_version: "1".into(),
            objects: vec![o],
        },
    );
    inv.select(inv.visible[0]);
    inv
}
fn reply() -> Value {
    json!({"type":"details","object":pod(),"yaml":"one\n  two: α\nthree\n"})
}
#[test]
fn targets_follow_view_and_row_identity_and_exclude_secrets() {
    assert!(Inspection::selected(&selected(true), "c", 7).is_none());
    let mut inv = selected(false);
    let panel = Inspection::selected(&inv, "c", 7).unwrap();
    let command = panel.command(Read::Details);
    assert_eq!(
        command,
        json!({"type":"details","object":{"view":{"connection":"c","namespace":null,"resource":"resource","generation":7},"name":"demo","uid":"u","namespace":"blue"}})
    );
    assert!(!panel.matches(&inv, "other", 7));
    assert!(!panel.matches(&inv, "c", 8));
    inv.deselect();
    assert!(!panel.matches(&inv, "c", 7));
}
#[test]
fn a_failed_or_mismatched_refresh_retains_only_the_prior_snapshot() {
    let mut p = Inspection::selected(&selected(false), "c", 7).unwrap();
    p.finish(Read::Details, Some(reply()));
    assert!(!p.details.failed);
    for path in [
        "/object/metadata/name",
        "/object/metadata/namespace",
        "/object/metadata/uid",
        "/object/kind",
        "/object/apiVersion",
    ] {
        let mut wrong = reply();
        *wrong.pointer_mut(path).unwrap() = "wrong".into();
        wrong["yaml"] = "unexpected".into();
        p.finish(Read::Details, Some(wrong));
        assert!(p.details.failed);
        assert_eq!(
            p.details.value.as_ref().unwrap().yaml(),
            "one\n  two: α\nthree\n"
        );
    }
    p.finish(Read::Details, None);
    assert!(p.details.failed);
    p.finish(Read::Details, Some(reply()));
    assert!(!p.details.failed);
}
#[test]
fn events_are_uid_scoped_and_sorted_and_do_not_replace_details() {
    let mut p = Inspection::selected(&selected(false), "c", 7).unwrap();
    p.finish(Read::Details, Some(reply()));
    p.finish(Read::Events,Some(json!({"type":"events","events":[
 {"involvedObject":{"uid":"u"},"reason":"old","lastTimestamp":"2026-01-01T04:05:06Z"},
 {"regarding":{"uid":"other"},"reason":"wrong"},
 {"regarding":{"uid":"u"},"reason":"new","note":"abc","series":{"lastObservedTime":"2026-02-01T04:05:06Z","count":3}}
 ]})));
    let events = p.events.value.as_ref().unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].reason, "new");
    assert_eq!(events[0].message, "abc");
    assert_eq!(events[0].count, 3);
    p.finish(Read::Events, None);
    assert!(p.events.failed && !p.details.failed);
}
#[test]
fn resource_events_preserve_host_order_and_exclude_replaced_objects() {
    let inv = selected_kind("Service", "services");
    let mut p = Inspection::selected(&inv, "c", 7).unwrap();
    p.finish(
        Read::Events,
        Some(json!({"type":"events","events":[
            {"regarding":{"uid":"u"},"reason":"first","eventTime":"2026-01-01T04:05:06Z"},
            {"involvedObject":{"uid":"other"},"regarding":{"uid":"u"},"reason":"replaced"},
            {"involvedObject":{"uid":"u"},"reason":"second","eventTime":"2026-01-02T04:05:06Z"}
        ]})),
    );
    let rows = p.events.value.as_ref().unwrap();
    assert_eq!(
        rows.iter().map(|e| e.reason.as_str()).collect::<Vec<_>>(),
        ["first", "second"]
    );
}

#[test]
fn pod_events_use_legacy_fields_and_stable_order_for_equal_times() {
    let mut p = Inspection::selected(&selected(false), "c", 7).unwrap();
    p.finish(Read::Events, Some(json!({"type":"events","events":[
        {"regarding":{"uid":"u"},"reason":"first","series":{"lastObservedTime":"invalid"},
        "reportingController":"","deprecatedSource":{"component":"scheduler"},
        "deprecatedCount":4,"deprecatedLastTimestamp":"2026-01-01T04:05:06Z","note":"pending"},
        {"involvedObject":{"uid":"u"},"reason":"second","eventTime":"2026-01-01T04:05:06Z",
         "source":{"component":"legacy"},"reportingController":"kubelet","message":"ready","note":"unused"}
    ]})));
    let rows = p.events.value.as_ref().unwrap();
    assert_eq!(rows[0].reason, "first");
    assert_eq!(rows[0].source, "scheduler");
    assert_eq!(rows[0].count, 4);
    assert_eq!(rows[0].message, "pending");
    assert_eq!(rows[1].source, "kubelet");
    assert_eq!(rows[1].message, "ready");
    assert!(rows[0].time_ms.is_some());
    assert_eq!(rows[0].time_ms, rows[1].time_ms);
}

#[test]
fn yaml_search_preserves_original_line_numbers_and_unicode() {
    let mut p = Inspection::selected(&selected(false), "c", 7).unwrap();
    p.finish(Read::Details, Some(reply()));
    let s: &mut Snapshot = p.details.value.as_mut().unwrap();
    assert_eq!(s.len(), 3);
    s.filter("TWO");
    assert_eq!(s.len(), 1);
    assert_eq!(s.line(0), Some((2, "  two: α")));
    s.filter("missing");
    assert!(s.is_empty());
    s.filter("");
    assert_eq!(s.line(2), Some((3, "three")));
}

#[test]
fn retry_rebinds_only_the_same_selection_and_preserves_yaml_filter() {
    let mut inv = selected(false);
    let mut p = Inspection::selected(&inv, "c", 7).unwrap();
    p.finish(Read::Details, Some(reply()));
    p.details.value.as_mut().unwrap().filter("two");
    assert!(!p.rebind(&inv, "other", 8));
    assert!(p.rebind(&inv, "c", 8));
    assert!(!p.matches(&inv, "c", 7));
    assert!(p.matches(&inv, "c", 8));
    assert_eq!(p.details.value.as_ref().unwrap().len(), 1);
    inv.set_scope(vec!["blue".into()]);
    inv.select(inv.visible[0]);
    assert!(!p.rebind(&inv, "c", 9));
}

#[test]
fn log_stream_requires_an_existing_container_and_an_explicit_mode() {
    let mut p = Inspection::selected(&selected(false), "c", 7).unwrap();
    assert!(p.logs("app", false, false).is_none());
    let mut data = reply();
    data["object"]["spec"] = json!({"containers":[{"name":"app"}],"initContainers":[{"name":"start"}],"ephemeralContainers":[{"name":"debug"}]});
    p.finish(Read::Details, Some(data));
    assert_eq!(
        p.containers().collect::<Vec<_>>(),
        ["app", "start", "debug"]
    );
    assert!(p.logs("unknown", false, false).is_none());
    assert!(p.logs("app", true, true).is_none());
    let r = p.logs("start", false, true).unwrap();
    assert_eq!(r["object"]["uid"], "u");
    assert_eq!(r["previous"], true);
    assert_eq!(r["object"]["view"]["generation"], 7);
}

fn with_yaml(doc: &str) -> Snapshot {
    let mut p = Inspection::selected(&selected(false), "c", 7).unwrap();
    let mut data = reply();
    data["yaml"] = json!(doc);
    p.finish(Read::Details, Some(data));
    p.details.value.unwrap()
}
#[test]
fn find_yaml_highlights_utf8_byte_ranges_keeps_context_and_wraps() {
    let doc = "α: K.x K.X\r\nother: value\nkey: k.x\n";
    let mut s = with_yaml(doc);
    assert!(s.search("k.x", false, false));
    assert_eq!(s.len(), 3);
    assert_eq!(s.status(), "1 of 3");
    assert_eq!(s.highlights(0), vec![(4..9, true), (10..13, false)]);
    s.advance(true);
    assert_eq!(s.active_row(), Some(2));
    assert_eq!(s.status(), "3 of 3");
    assert!(!s.search("k.x", false, false));
    assert_eq!(s.active_row(), Some(2));
    s.advance(false);
    assert_eq!(s.active_row(), Some(0));
    s.search("k.x", true, false);
    assert_eq!(s.active_row(), Some(2));
    assert_eq!(s.status(), "1 of 1");
    s.search("k.x", true, true);
    assert_eq!(s.active_row(), None);
    assert_eq!(s.status(), "1 matching line");
    assert_eq!(s.line(0), Some((3, "key: k.x")));
    assert_eq!(s.highlights(0), vec![(5..8, false)]);
    assert_eq!(s.yaml(), doc);
    s.search("absent", false, false);
    assert_eq!(s.status(), "No matches");
    assert_eq!(s.len(), 3);
    assert_eq!(s.active_row(), None);
}
#[test]
fn long_yaml_fields_are_bounded_and_matches_cross_display_breaks() {
    let doc = format!("{}a🌱b\nend: 1\n", "z".repeat(4095));
    let mut s = with_yaml(&doc);
    assert_eq!(s.len(), 3);
    s.search("a🌱b", false, false);
    assert_eq!(s.highlights(0), vec![(4095..4096, true)]);
    assert_eq!(s.highlights(1), vec![(0..5, true)]);
    assert_eq!(s.line(2), Some((2, "end: 1")));
    s.filter("a🌱b");
    assert_eq!(s.len(), 2);
    assert_eq!(s.status(), "1 matching line");
    assert_eq!(s.yaml(), doc);
}

fn colors(s: &Snapshot, row: usize) -> Vec<(&str, gpui_pods::inspection::Token)> {
    let line = s.line(row).unwrap().1;
    s.syntax(row)
        .map(|(range, token)| (&line[range], token))
        .collect()
}

#[test]
fn yaml_colors_preserve_source_and_distinguish_quoted_and_plain_scalars() {
    use gpui_pods::inspection::Token::*;
    let doc = concat!(
        "  - image: registry.test:5000/api:v1.2  # stable\r\n",
        "    'url: #1': https://example.test/a#section\n",
        "    \"a\\\"b\": 'it''s # literal'\n",
        "    args: [true, \"false\", null, -2.5e+4, 0, {port: 80, ready: False}, ~, 200m]\n",
        "    例: 🌼\n",
    );
    let mut s = with_yaml(doc);
    assert_eq!(
        colors(&s, 0),
        [
            ("-", Marker),
            ("image", Key),
            ("registry.test:5000/api:v1.2", String),
            ("# stable", Comment)
        ]
    );
    assert_eq!(
        colors(&s, 1),
        [
            ("'url: #1'", Key),
            ("https://example.test/a#section", String)
        ]
    );
    assert_eq!(
        colors(&s, 2),
        [("\"a\\\"b\"", Key), ("'it''s # literal'", String)]
    );
    assert_eq!(
        colors(&s, 3),
        [
            ("args", Key),
            ("true", Literal),
            ("\"false\"", String),
            ("null", Literal),
            ("-2.5e+4", Number),
            ("0", Number),
            ("port", Key),
            ("80", Number),
            ("ready", Key),
            ("False", Literal),
            ("~", Literal),
            ("200m", String)
        ]
    );
    s.filter("🌼");
    assert_eq!(colors(&s, 0), [("例", Key), ("🌼", String)]);
    assert_eq!(s.yaml(), doc);
}

#[test]
fn yaml_block_context_survives_filtering_and_continuations() {
    use gpui_pods::inspection::Token::*;
    let doc = format!(
        "- script: |- # shell\n    #!/bin/sh\n\n    nested: true\n  message: >\n    count: 42\n- end: 3\nkey: {}🌱\n",
        "x".repeat(4091)
    );
    let mut s = with_yaml(&doc);
    assert_eq!(colors(&s, 1), [("#!/bin/sh", String)]);
    assert_eq!(colors(&s, 5), [("count: 42", String)]);
    assert_eq!(colors(&s, 6), [("-", Marker), ("end", Key), ("3", Number)]);
    assert_eq!(colors(&s, 8), [("🌱", String)]);
    s.filter("nested");
    assert_eq!(colors(&s, 0), [("nested: true", String)]);
}

#[test]
fn dense_or_large_yaml_falls_back_to_searchable_plain_text() {
    for doc in [
        "k: 1\n".repeat(10000),
        format!("k: {}", "x".repeat(256 * 1024)),
    ] {
        let mut s = with_yaml(&doc);
        assert!(colors(&s, 0).is_empty());
        s.search("k:", true, false);
        assert_eq!(s.highlights(0), [(0..2, true)]);
        assert_eq!(s.yaml(), doc);
    }
}

#[test]
fn find_marks_override_syntax_across_token_boundaries() {
    use gpui_pods::inspection::{Token, YamlStyle};
    let mut s = with_yaml("ready: true # ok\n");
    s.search("dy: tr", true, false);
    assert_eq!(
        s.paint(0, s.highlights(0)),
        [
            (0..3, YamlStyle::Syntax(Token::Key)),
            (3..9, YamlStyle::Match(true)),
            (9..11, YamlStyle::Syntax(Token::Literal)),
            (12..16, YamlStyle::Syntax(Token::Comment)),
        ]
    );
    s.search("e", true, false);
    assert_eq!(
        s.paint(0, s.highlights(0)),
        [
            (0..1, YamlStyle::Syntax(Token::Key)),
            (1..2, YamlStyle::Match(true)),
            (2..5, YamlStyle::Syntax(Token::Key)),
            (7..10, YamlStyle::Syntax(Token::Literal)),
            (10..11, YamlStyle::Match(false)),
            (12..16, YamlStyle::Syntax(Token::Comment)),
        ]
    );
    s.search(" ", true, false);
    let spans = s.paint(0, s.highlights(0));
    assert!(
        spans
            .windows(2)
            .all(|pair| pair[0].0.end <= pair[1].0.start)
    );
    assert!(spans.iter().all(|(range, _)| !range.is_empty()));
}

#[test]
fn syntax_limit_counts_utf16_units_like_react() {
    let doc = format!("k: {}\n", "好🌱".repeat((256 * 1024 - 4) / 3));
    let s = with_yaml(&doc);
    assert!(!colors(&s, 0).is_empty());
    let large = with_yaml(&(doc + "🌱"));
    assert!(colors(&large, 0).is_empty());
}

#[test]
fn copy_yaml_selection_retains_raw_breaks_and_original_indent() {
    use gpui_pods::selection::Span;
    let mut doc = with_yaml("one: 界\r\nother: 2\n  one: next\n");
    doc.search("one", false, true);
    let copy = |s: Span| s.text(doc.len(), |row| doc.raw_row(row));
    assert_eq!(
        copy(Span::all(doc.len(), |row| doc.raw_row(row)).unwrap()).unwrap(),
        "one: 界\r\n  one: next\n"
    );
    assert_eq!(copy(Span::new((0, 5), (1, 5))).unwrap(), "界\r\n  one");
}

#[test]
fn row_target_is_independent_of_inspector_selection_and_rejects_reuse() {
    let mut inv = selected(false);
    let slot = inv.selected().unwrap();
    inv.deselect();
    let target = Inspection::visible(&inv, slot, "u", "c", 7).unwrap();
    assert!(target.matches_row(&inv, slot, "c", 7));
    assert!(!target.matches(&inv, "c", 7));
    assert!(!target.matches_row(&inv, slot, "other", 7));
    assert!(!target.matches_row(&inv, slot, "c", 8));
    assert!(!target.matches_row(&inv, usize::MAX, "c", 7));
    assert!(Inspection::visible(&inv, slot, "old", "c", 7).is_none());
    assert!(Inspection::visible(&selected(true), slot, "u", "c", 7).is_none());
    inv.set_scope(vec!["red".into()]);
    assert!(!target.matches_row(&inv, slot, "c", 7));
    assert!(Inspection::visible(&inv, slot, "u", "c", 7).is_none());
    inv.set_scope(vec!["blue".into(), "red".into()]);
    let mut other = pod();
    other["metadata"]["uid"] = "replacement".into();
    inv.apply(
        2,
        Change::Snapshot {
            generation: 7,
            resource_version: "2".into(),
            objects: vec![other],
        },
    );
    assert!(inv.selected().is_none());
    assert!(!target.matches_row(&inv, slot, "c", 7));
    assert!(Inspection::visible(&inv, slot, "u", "c", 7).is_none());
}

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
    let mut o = pod();
    if secret {
        o["kind"] = "Secret".into();
        o["keys"] = json!(["key"])
    }
    let kind:Kind=serde_json::from_value(json!({"group":"","kind":o["kind"],"version":"v1","plural":if secret{"secrets"}else{"pods"},"id":"resource","namespaced":true,"section":"Workloads"})).unwrap();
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
    inv.scope = vec!["blue".into()];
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

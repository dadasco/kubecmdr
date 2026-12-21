#![cfg(any(feature = "port-forwards", feature = "pod-files"))]
use serde_json::json;

#[cfg(feature = "port-forwards")]
#[test]
fn forward_requires_valid_ports_and_matches_target_and_issued_address() {
    use gpui_pods::forwarding::*;
    let object = json!({"name":"api","namespace":"default","uid":"original","view":{"connection":"c","generation":2}});
    let dest = Target {
        object: object.clone(),
        kind: "Pod".into(),
        remote: 443,
        target: None,
    };
    for invalid in ["0", "65536", "1.5", " 80", "-1", "+1", "80x"] {
        assert!(dest.start(invalid, Scheme::Https).is_none());
    }
    assert_eq!(
        dest.start("", Scheme::Https).unwrap(),
        json!({"type":"startForward","object":object,"remote":443,"local":null,"scheme":"https"})
    );
    assert_eq!(dest.start("65535", Scheme::Tcp).unwrap()["local"], 65535);
    let mut f:Forward=serde_json::from_value(json!({"id":"one","name":"api","kind":"Pod","namespace":"default","uid":"original","remote":443,"local":8080,"status":"active","scheme":"https"})).unwrap();
    assert!(dest.matches(&f));
    assert_eq!(f.url().unwrap(), "https://127.0.0.1:8080");
    f.uid = "replacement".into();
    assert!(!dest.matches(&f));
    f.status = Status::Reconnecting;
    assert!(f.url().is_none());
    f.status = Status::Active;
    f.scheme = Scheme::Tcp;
    assert!(f.url().is_none());
    f.scheme = Scheme::Http;
    f.local = 0;
    assert!(f.url().is_none());
}
#[cfg(feature = "pod-files")]
#[test]
fn safe_listing_paths_and_metadata_only_entries() {
    use gpui_pods::files::*;
    for name in ["", "..", ".", "a/b", "a\0b"] {
        assert!(child("/", name).is_none());
    }
    assert_eq!(child("/a", "space here").unwrap(), "/a/space here");
    let mut list = Listing::parse(json!({"type":"listing","partial":true,"entries":[
        {"kind":"regular","name":"z","modified":12,"bytes":42},
        {"kind":"directory","name":"dir","modified":1,"bytes":5},
        {"kind":"link","name":"a","modified":1,"bytes":8}]}))
    .unwrap();
    assert_eq!(list.entries[0].name, "dir");
    assert_eq!(list.visible(false).summary, (1, 1, 42));
    assert!(list.partial);
    assert_eq!(list.entries.remove(1).action(), None);
    assert!(Listing::parse(json!({"type":"listing","partial":false,"entries":[{"kind":"directory","name":"..","modified":1,"bytes":0}]})).is_none());
}
#[cfg(feature = "pod-files")]
#[test]
fn preview_indexes_chunks_without_splitting_utf8() {
    use gpui_pods::files::*;
    let p = Preview::new("x\n".repeat(501) + &"界".repeat(9000), true).unwrap();
    assert!(p.rows() > 502);
    assert_eq!(p.line(500).1, "x");
    assert!(p.line(501).1.ends_with("界"));
    assert_eq!(p.line(502).0, 502);
    assert!(Preview::new("x".repeat(1_048_577), false).is_none());
}

#[cfg(feature = "pod-files")]
#[test]
fn hiding_entries_leaves_hidden_subtrees_and_counts_visible_bytes() {
    use gpui_pods::files::{Listing, visible_ancestor};
    assert_eq!(visible_ancestor("/etc/.cache/x"), "/etc");
    assert_eq!(visible_ancestor("/.tokens/root"), "/");
    assert_eq!(visible_ancestor("/etc/example.cfg"), "/etc/example.cfg");
    let list = Listing::parse(json!({"type":"listing","partial":false,"entries":[
        {"kind":"regular","name":".token","modified":0,"bytes":42},
        {"kind":"regular","name":"readme","modified":0,"bytes":10}
    ]}))
    .unwrap();
    assert_eq!(list.visible(false).summary, (0, 1, 10));
    assert_eq!(list.visible(true).summary, (0, 2, 52));
}

#[cfg(feature = "port-forwards")]
#[test]
fn forward_alerts_have_distinct_ids_for_dismissal() {
    use gpui_pods::forwarding::Snapshot;
    let snapshot = |ids: &[&str]| {
        Snapshot::parse(json!({
            "type":"forwards", "items":[],
            "failures": ids.iter().map(|id| json!({"id":id,"message":"Listener stopped."})).collect::<Vec<_>>(),
        }))
    };
    assert!(snapshot(&["one", "two"]).is_some());
    assert!(snapshot(&["one", "one"]).is_none());
    assert!(snapshot(&[""]).is_none());
}

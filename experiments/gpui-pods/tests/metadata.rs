use gpui_pods::inspection::metadata::{Document, Group, collapsed};
use serde_json::json;
const LAST: &str = "kubectl.kubernetes.io/last-applied-configuration";

#[test]
fn metadata_keeps_literal_values_in_sorted_groups_and_ignores_non_strings() {
    let meta = json!({"labels":{"zone":"","app.kubernetes.io/name":"api","owner":false},"annotations":{"docs":"<a href='test'>literal</a>","empty":{} }});
    let labels = Group::new(&meta["labels"]);
    assert_eq!(labels.len(), 2);
    assert_eq!(
        labels.get(&meta["labels"], 0),
        Some(("app.kubernetes.io/name", "api"))
    );
    assert_eq!(labels.get(&meta["labels"], 1), Some(("zone", "")));
    let annotations = Group::new(&meta["annotations"]);
    assert_eq!(
        annotations.get(&meta["annotations"], 0),
        Some(("docs", "<a href='test'>literal</a>"))
    );
    assert_eq!(annotations.get(&meta["annotations"], 1), None);
    assert!(Group::new(&json!(["wrong"])).is_empty());
}
#[test]
fn short_and_long_cutoffs_match_the_react_inspector() {
    assert!(!collapsed("key", &"🌱".repeat(60)));
    assert!(collapsed("key", &"🌱".repeat(61)));
    assert!(!collapsed("key", "one\r\ntwo"));
    assert!(collapsed("key", "one\r\ntwo\rthree"));
    assert!(collapsed("key", "one\n\n"));
    assert!(!collapsed(LAST, ""));
    assert!(collapsed(LAST, "{}"));
}
#[test]
fn pretty_print_keeps_key_order_escapes_number_tokens_and_literal_whitespace() {
    let raw = r#" {"z": [1,{"label":"x, ] \" : { y","id":9007199254740993}], "a": {}, "empty":[]}"#;
    let d = Document::new(raw);
    assert_eq!(
        d.text(raw),
        r#"{
  "z": [
    1,
    {
      "label": "x, ] \" : { y",
      "id": 9007199254740993
    }
  ],
  "a": {},
  "empty": []
}"#
    );
    for v in ["{invalid\nline\n  two", "[", " \n text\n", "[1,]"] {
        assert_eq!(Document::new(v).text(v), v);
    }
}
#[test]
fn oversized_deep_or_high_indentation_input_is_borrowed_and_rendered_in_bounded_chunks() {
    let big = "🟢".repeat(100000);
    let deep = "[".repeat(33) + "0" + &"]".repeat(33);
    let costly = "[".repeat(31) + &"0,".repeat(8000) + "0" + &"]".repeat(31);
    let huge = format!(r#"{{"value":"{big}"}}"#);
    let lines = "row\r\n".repeat(10000);
    for text in [big, deep, costly, huge, lines] {
        let d = Document::new(&text);
        assert!(std::ptr::eq(d.text(&text), text.as_str()));
        let mut joined = String::new();
        for i in 0..d.len() {
            let chunk = d.chunk(&text, i).unwrap();
            assert!(chunk.chars().count() <= 513);
            assert!(chunk.lines().count() <= 20);
            joined.push_str(chunk);
        }
        assert_eq!(joined, text);
        assert!(d.chunk(&text, d.len()).is_none());
    }
}

#[test]
fn keep_the_last_line_ending_when_splitting_view_chunks() {
    let text = "line\r\n".repeat(21);
    let doc = Document::new(&text);
    assert_eq!(doc.len(), 2);
    assert!(doc.display_chunk(&text, 0).unwrap().ends_with("line"));
    assert_eq!(doc.display_chunk(&text, 1), Some("line\r\n"));
}

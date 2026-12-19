#![cfg(feature = "volume-browser")]
use gpui_pods::volumes::*;
use serde_json::{Value, json};

fn offer() -> Value {
    json!({"offer":"one-use","cluster":"demo","namespace":"default","claim":"data","claimUid":"c","pv":"disk","pvUid":"p","mode":"ReadWriteOnce","consumers":[],"image":"demo","hosted":false,"temporaryClaim":false,"canExtend":true})
}

#[test]
fn the_same_binding_is_recognized_from_both_lists_but_never_after_replacement() {
    let o: Offer = serde_json::from_value(offer()).unwrap();
    let binding = o.binding();
    assert!(binding.matches(&json!({"name":"disk","namespace":null,"uid":"p"})));
    assert!(binding.matches(&json!({"name":"data","namespace":"default","uid":"c"})));
    assert!(!binding.matches(&json!({"name":"data","namespace":"other","uid":"c"})));
    assert!(!binding.matches(&json!({"name":"disk","namespace":null,"uid":"new"})));
    assert!(!binding.matches(&json!({"name":"disk","namespace":"default","uid":"p"})));
    assert!(o.start(false, false).is_none());
    assert_eq!(
        o.start(true, false),
        Some(json!({"type":"startVolume","offer":"one-use","trusted":true}))
    );
    assert_eq!(
        serde_json::to_value(o.info).unwrap(),
        json!({"cluster":"demo","claim":"data","namespace":"default","canExtend":true,"temporaryClaim":false})
    );
}
#[test]
fn temporary_binding_requires_explicit_consent_and_the_chosen_namespace() {
    let mut v = offer();
    v["temporaryClaim"] = true.into();
    v["claimUid"] = "".into();
    let mut o: Offer = serde_json::from_value(v).unwrap();
    let pv = json!({"name":"disk","namespace":null,"uid":"p"});
    assert!(!o.valid(&pv, false, Some("other")));
    assert!(!o.valid(&pv, true, None));
    assert!(o.valid(&pv, false, Some("default")));
    assert!(o.start(true, false).is_none());
    assert!(o.start(false, true).is_none());
    assert_eq!(o.start(true, true).unwrap()["confirmRebind"], true);
    assert!(o.info.warning(None).unwrap().contains("Retain"));
    assert!(o.info.warning(Some(&json!({"type":"released"}))).is_none());
    o.hosted = true;
    assert!(!o.valid(&pv, true, None));
    assert!(o.start(true, true).is_none());
    o.info.temporary_claim = false;
    assert!(o.start(false, false).is_some());
}
#[test]
fn tree_hides_dotfiles_and_drops_descendants_on_refresh() {
    let list = || json!({"type":"listing","partial":false,"entries":[{"kind":"directory","name":"dir","modified":0,"bytes":0},{"kind":"regular","name":".hidden","modified":0,"bytes":2}]});
    let mut tree = Tree::default();
    assert!(tree.insert("/", list()));
    assert!(tree.insert("/dir", list()));
    assert_eq!(tree.rows.len(), 3);
    tree.toggle("/dir");
    assert_eq!(tree.rows.len(), 2);
    assert!(tree.list("/dir").is_some());
    tree.reveal("/dir/dir");
    assert_eq!(tree.rows.len(), 3);
    tree.show_hidden(true);
    assert_eq!(tree.rows.len(), 5);
    assert!(tree.insert("/", list()));
    assert_eq!(tree.rows.len(), 3);
    assert!(tree.list("/dir").is_none());
    assert!(!tree.insert("/",json!({"type":"listing","partial":false,"entries":[{"kind":"directory","name":"..","modified":0,"bytes":0}]})));
}

#[test]
fn preview_pages_count_lines_even_when_long_unicode_lines_are_split() {
    let text = "a\n".repeat(499) + &"é".repeat(5000) + "\nlast";
    let p = gpui_pods::files::Preview::new(text.clone(), false).unwrap();
    assert_eq!(p.pages(), 2);
    assert!(p.page(0).len() > 500);
    assert_eq!(p.page_text(1), "last");
    assert_eq!(p.page_text(0).to_string() + p.page_text(1), text);
}

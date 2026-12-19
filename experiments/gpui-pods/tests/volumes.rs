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

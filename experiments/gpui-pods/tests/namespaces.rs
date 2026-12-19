use gpui_pods::{
    inventory::Inventory,
    live_protocol::{Packet, Pages, Payload, Watch},
    namespaces::{Discovery, Options},
    resources::Kind,
};
use serde_json::json;

fn names(values: &[&str]) -> Vec<String> {
    values.iter().map(|s| s.to_string()).collect()
}
fn displayed(list: &Options) -> Vec<String> {
    (0..list.len())
        .map(|i| list.row(i).unwrap().name.to_owned())
        .collect()
}

#[test]
fn unavailable_discovery_keeps_selected_namespaces_and_allows_manual_names() {
    let scope = names(&["blue-prod", "selected"]);
    let mut list = Options::new(Discovery::Denied, &scope);
    assert_eq!(displayed(&list), scope);
    assert_eq!(list.chosen(), None);
    list.filter("  BLUE  ");
    assert_eq!(displayed(&list), ["blue-prod", "blue"]);
    assert_eq!(list.chosen(), Some("blue"));
    assert!(list.row(0).unwrap().selected);
    assert!(list.row(1).unwrap().manual);
    for invalid in [
        "-bad",
        "bad-",
        "bad/name",
        "two words",
        "bad_name",
        &"a".repeat(64),
    ] {
        list.filter(invalid);
        assert!(list.chosen().is_none());
    }
    list.filter(&"a".repeat(63));
    assert!(list.chosen().is_some());
}

#[test]
fn selected_names_remain_visible_across_loading_filter_and_scope_changes() {
    let mut list = Options::new(Discovery::Loading, &names(&["zeta"]));
    list.filter("alp");
    assert_eq!(list.chosen(), Some("alp"));
    list.finish(Some(names(&["beta", "alpha", "alpha", "alpha-team"])));
    assert_eq!(list.chosen(), Some("alpha"));
    list.filter("");
    assert_eq!(displayed(&list), ["alpha", "alpha-team", "beta", "zeta"]);
    list.filter("zeta");
    assert!(list.row(0).unwrap().selected);
    list.select(&names(&["alpha"]));
    assert_eq!(displayed(&list), ["alpha", "alpha-team", "beta"]);
    assert!(list.row(0).unwrap().selected);
    list.filter("missing");
    assert_eq!(list.chosen(), Some("missing"));
    assert!(list.row(0).unwrap().manual);
    list.filter("team");
    assert_eq!(list.chosen(), Some("alpha-team"));
}

#[test]
fn ten_thousand_names_support_filter_and_keyboard_navigation() {
    let mut list = Options::new(Discovery::Loading, &[]);
    list.finish(Some((0..10000).map(|i| format!("team-{i:05}")).collect()));
    assert_eq!(list.len(), 10000);
    assert_eq!(list.step(false), Some(9999));
    assert_eq!(list.chosen(), Some("team-09999"));
    list.filter("TEAM-0999");
    assert_eq!(list.len(), 10);
    assert_eq!(list.step(true), Some(0));
    assert_eq!(list.step(true), Some(1));
    assert_eq!(list.chosen(), Some("team-09991"));
    list.select(&names(&["team-09991"]));
    assert_eq!(list.len(), 10000);
    assert_eq!(list.chosen(), None);
}

#[test]
fn paged_namespace_discovery_only_installs_complete_valid_names() {
    let kind = Kind {
        id: "ns".into(),
        group: "".into(),
        version: "v1".into(),
        kind: "Namespace".into(),
        namespaced: false,
        plural: "namespaces".into(),
        section: "Cluster".into(),
    };
    let mut inventory = Inventory::connected(7, kind.clone(), vec![]);
    let mut pages = Pages::default();
    let mut watch = Watch::new(7);
    let frame = |offset: usize, name: &str| Packet {
        generation: 7,
        sequence: offset as u64 + 1,
        payload: Payload::SnapshotPage {
            offset,
            total: 3,
            objects: vec![
                json!({"apiVersion":"v1","kind":"Namespace","metadata":{"uid":name,"name":name}}),
            ],
        },
    };
    for (index, name) in ["blue", "bad/name", "green"].into_iter().enumerate() {
        let next = pages
            .accept(frame(index, name), Some(&(kind.clone(), vec![])))
            .unwrap();
        if index < 2 {
            assert!(next.is_none());
        } else {
            assert!(watch.accept(next.unwrap(), &mut inventory));
        }
    }
    assert_eq!(inventory.into_namespace_names().unwrap(), ["blue", "green"]);
}

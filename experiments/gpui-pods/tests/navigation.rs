use gpui_pods::{
    navigation::{Catalog, Item, Matches},
    resources::{Kind, discover},
};
fn kind(group: &str, version: &str, kind: &str, section: &str) -> Kind {
    Kind {
        id: format!("{group}/{version}/{kind}"),
        group: group.into(),
        version: version.into(),
        kind: kind.into(),
        plural: format!("{}s", kind.to_lowercase()),
        section: section.into(),
        namespaced: kind != "Node",
    }
}
#[test]
fn discovered_groups_and_versions_remain_stable_when_filtering() {
    let catalog = Catalog::new(discover(vec![
        kind("example.test", "v2", "Gadget", "generic"),
        kind("example.test", "v1", "Gadget", "generic"),
        kind("example.test", "v1", "Widget", "generic"),
        kind("another.test", "v1", "Gadget", "generic"),
        kind("", "v1", "Node", "Cluster"),
        kind("", "v1", "Pod", "Workloads"),
    ]));
    assert!(catalog.kinds[0].pods());
    let mut list = Matches::default();
    assert!(list.update(&catalog, ""));
    let labels = |list: &Matches| {
        list.rows
            .iter()
            .map(|&item| catalog.label(item))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        labels(&list),
        [
            "Cluster",
            "Info",
            "Nodes",
            "Workloads",
            "Pods",
            "Discovered",
            "another.test",
            "Gadget",
            "example.test",
            "Gadget · v1",
            "Gadget · v2",
            "Widget"
        ]
    );
    assert_eq!(catalog.kinds[list.first().unwrap()].kind, "Node");
    assert!(list.update(&catalog, "  EXAMPLE.Test/V2  "));
    assert_eq!(labels(&list), ["Discovered", "example.test", "Gadget · v2"]);
    let index = list.first().unwrap();
    assert_eq!(catalog.full(index), "Gadget · example.test/v2");
    assert!(!list.update(&catalog, "example.test/v2"));
    assert!(list.update(&catalog, "nothing"));
    assert!(list.rows.is_empty());
    assert_eq!(list.first(), None);
}

#[test]
fn large_catalog_reuses_matches_and_preserves_source_index() {
    let catalog = Catalog::new(discover(
        (0..10000)
            .map(|i| kind("test.group", "v1", &format!("Example{i:05}"), "generic"))
            .collect(),
    ));
    let mut list = Matches::default();
    list.update(&catalog, "");
    assert_eq!(list.rows.len(), 10004);
    let allocation = list.rows.as_ptr();
    for _ in 0..50 {
        assert!(!list.update(&catalog, ""));
    }
    list.update(&catalog, "example09999");
    assert_eq!(list.rows.as_ptr(), allocation);
    assert_eq!(list.rows.len(), 3);
    assert_eq!(list.rows[2], Item::Kind(9999));
    assert_eq!(catalog.kinds[list.first().unwrap()].kind, "Example09999");
}

#[test]
fn keyboard_skips_sections_and_resets_after_filter_changes() {
    let c = Catalog::new(discover(vec![
        kind("a.test", "v1", "One", "generic"),
        kind("b.test", "v1", "Two", "generic"),
    ]));
    let mut list = Matches::default();
    list.update(&c, "");
    assert_eq!(list.chosen(), None);
    assert_eq!(list.step(true), Some(1));
    assert_eq!(list.chosen(), Some(Item::Info));
    assert_eq!(list.step(true), Some(4));
    assert_eq!(list.step(true), Some(6));
    assert_eq!(list.step(true), Some(6));
    assert_eq!(list.chosen(), Some(Item::Kind(1)));
    assert_eq!(list.step(false), Some(4));
    list.update(&c, "two");
    assert_eq!(list.highlight, None);
    assert_eq!(list.chosen(), Some(Item::Kind(1)));
    list.update(&c, "nothing");
    assert_eq!(list.step(false), None);
    assert_eq!(list.chosen(), None);
}

#[test]
fn info_is_distinct_from_discovered_kinds_even_without_nodes() {
    let c = Catalog::new(discover(vec![kind("a.test", "v1", "Info", "generic")]));
    let mut list = Matches::default();
    list.update(&c, "INFO");
    assert_eq!(list.chosen(), Some(Item::Info));
    assert_eq!(list.step(false), Some(4));
    assert_eq!(list.chosen(), Some(Item::Kind(0)));
}
#[test]
fn routes_use_exact_discovery_and_are_keyboard_selectable() {
    for group in ["gateway.networking.k8s.io", "example.test"] {
        let catalog = Catalog::new(discover(vec![kind(group, "v1", "HTTPRoute", "Network")]));
        let mut menu = Matches::default();
        menu.update(&catalog, "routes");
        if group == "example.test" {
            assert!(!menu.rows.contains(&Item::Routes));
        } else {
            assert_eq!(menu.chosen(), Some(Item::Routes));
            assert_eq!(menu.step(true), Some(1));
            assert_eq!(catalog.label(Item::Routes), "Routes");
            assert!(menu.rows.contains(&Item::Kind(0)));
        }
    }
}

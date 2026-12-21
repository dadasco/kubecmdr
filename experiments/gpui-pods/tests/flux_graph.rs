use gpui_pods::{
    inventory::flux::{
        Node,
        graph::{Camera, Filter, Graph, Relation, Scope, Snapshot},
    },
    resources::Kind,
};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

fn kinds() -> Vec<Kind> {
    [
        ("Kustomization", "kustomize.toolkit.fluxcd.io"),
        ("HelmRelease", "helm.toolkit.fluxcd.io"),
        ("Pod", ""),
        ("ReplicaSet", "apps"),
        ("Deployment", "apps"),
        ("Service", ""),
        ("Secret", ""),
    ]
    .into_iter()
    .map(|(name, group)| Kind {
        id: name.into(),
        kind: name.into(),
        plural: format!("{}s", name.to_lowercase()),
        version: "v1".into(),
        group: group.into(),
        namespaced: true,
        section: "Discovered".into(),
    })
    .collect()
}
fn node(name: &str, kind: &str) -> Value {
    json!({"resource":kind,"row":{"name":name,"uid":name,"namespace":"store","status":"Ready"},"expandable":false})
}
fn item(name: &str, kind: &str, scope: &str) -> Value {
    json!({"node":node(name,kind),"scope":scope})
}
fn snapshot(root: Value, items: Vec<Value>, edges: &[(&str, &str, &str)]) -> Snapshot {
    serde_json::from_value(json!({"root":root,"nodes":items,"edges":edges.iter().map(|(a,b,r)|json!({"from":a,"to":b,"relation":r})).collect::<Vec<_>>(),"issues":[],"truncated":false})).unwrap()
}
fn sample() -> Snapshot {
    let mut second = item("api-02", "Pod", "descendant");
    second["node"]["row"]["status"] = "Failed".into();
    snapshot(
        node("sync", "Kustomization"),
        vec![
            item("site", "Deployment", "applied"),
            item("api-01", "Pod", "descendant"),
            second,
            item("public", "Service", "external"),
            item("charts", "HelmRelease", "applied"),
        ],
        &[
            ("site", "api-01", "owner"),
            ("site", "api-02", "owner"),
            ("public", "api-02", "selects"),
            ("public", "api-02", "selects"),
        ],
    )
}
#[test]
fn graph_identity_uses_all_four_object_fields_and_discovery() {
    let source = sample();
    let mut matched: Node = serde_json::from_value(node("sync", "Kustomization")).unwrap();
    assert!(source.matches(&matched));
    assert!(matched.graph_root(&kinds()));
    matched.row.namespace = Some("other".into());
    assert!(!source.matches(&matched));
    matched.row.namespace = Some("store".into());
    matched.row.uid = "new".into();
    assert!(!source.matches(&matched));
    matched.row.uid = "sync".into();
    matched.row.name = "other".into();
    assert!(!source.matches(&matched));
    matched.row.name = "sync".into();
    matched.resource = "Pod".into();
    assert!(!source.matches(&matched));
    assert!(!matched.graph_root(&kinds()));
    assert!(!source.root.graph_root(&[]));
}
#[test]
fn collapsed_owner_health_and_partial_selector_edges_use_distinct_members() {
    let graph = Graph::new(&sample(), &HashMap::new(), &kinds());
    assert_eq!(graph.items.len(), 5);
    assert_eq!(graph.groups.len(), 1);
    let g = &graph.groups[0];
    assert_eq!(g.summary, "1 failed · 1 healthy");
    let d = graph.diagram(&HashSet::new());
    assert_eq!(d.cards.len(), 4);
    assert_eq!(d.links.len(), 2);
    let selects = d
        .links
        .iter()
        .find(|e| e.relation == Relation::Selects)
        .unwrap();
    assert_eq!(selects.label(), "selects 1/2");
    let owned = d
        .links
        .iter()
        .find(|e| e.relation == Relation::Owner)
        .unwrap();
    assert_eq!(owned.label(), "owns");
    assert_eq!(d.positions[1], d.positions[2]);
    assert!(d.cards[owned.from].col < d.cards[owned.to].col);
    let open = graph.diagram(&HashSet::from([g.id.clone()]));
    assert_eq!(open.cards.len(), 5);
    assert_eq!(open.links.len(), 3);
    assert_ne!(open.positions[1], open.positions[2]);
}
#[test]
fn search_reaches_hidden_members_and_filters_do_not_match_group_labels() {
    let graph = Graph::new(&sample(), &HashMap::new(), &kinds());
    let mut f = Filter::default();
    f.query = " STOre ".into();
    assert_eq!(graph.find(&f).len(), 5);
    f.kind = "Pod".into();
    f.status = "Failed".into();
    assert_eq!(graph.find(&f), [2]);
    f.query = "API-01".into();
    assert!(graph.find(&f).is_empty());
}
#[test]
fn nested_release_cannot_replace_managed_nodes_or_reintroduce_the_root() {
    let child = snapshot(
        node("charts", "HelmRelease"),
        vec![
            item("sync", "Kustomization", "external"),
            item("public", "Service", "applied"),
            item("site", "Pod", "applied"),
            item("nested", "Pod", "descendant"),
        ],
        &[("public", "nested", "selects"), ("sync", "nested", "owner")],
    );
    let graph = Graph::new(
        &sample(),
        &HashMap::from([("charts".into(), child)]),
        &kinds(),
    );
    assert_eq!(graph.items.len(), 6);
    assert!(graph.get("sync").is_none());
    assert_eq!(graph.get("site").unwrap().kind, "Deployment");
    let public = graph.get("public").unwrap();
    assert_eq!(public.scope, Scope::Applied);
    assert_eq!(public.release.as_deref(), Some("charts"));
    assert_eq!(graph.diagram(&HashSet::new()).links.len(), 3);
}
#[test]
fn scaled_down_revisions_with_owned_pods_and_cross_namespace_children_stay_separate() {
    let mut children = vec![item("site", "Deployment", "applied")];
    for id in ["old-a", "old-b", "busy", "remote"] {
        let mut v = item(id, "ReplicaSet", "descendant");
        v["scaledDown"] = true.into();
        if id == "remote" {
            v["node"]["row"]["namespace"] = "different".into();
        }
        children.push(v);
    }
    children.push(item("pod", "Pod", "descendant"));
    let source = snapshot(
        node("sync", "Kustomization"),
        children,
        &[
            ("site", "old-a", "owner"),
            ("site", "old-b", "owner"),
            ("site", "busy", "owner"),
            ("site", "remote", "owner"),
            ("busy", "pod", "owner"),
        ],
    );
    let graph = Graph::new(&source, &HashMap::new(), &kinds());
    assert_eq!(graph.groups.len(), 1);
    assert_eq!(graph.groups[0].members, [1, 2]);
}
#[test]
fn cyclic_layout_has_no_overlapping_cards() {
    let data = snapshot(
        node("sync", "Kustomization"),
        vec![
            item("a", "Service", "applied"),
            item("b", "Service", "applied"),
            item("c", "Pod", "external"),
        ],
        &[
            ("a", "b", "reads"),
            ("b", "a", "reads"),
            ("b", "c", "selects"),
            ("gone", "b", "reads"),
        ],
    );
    let graph = Graph::new(&data, &HashMap::new(), &kinds());
    let diagram = graph.diagram(&HashSet::new());
    assert_eq!(diagram.links.len(), 3);
    assert_eq!(
        diagram
            .cards
            .iter()
            .map(|card| (card.col, card.row))
            .collect::<HashSet<_>>()
            .len(),
        3
    );
}
#[test]
fn viewport_and_cursor_zoom_stay_bounded_over_ten_thousand_cards() {
    let data = snapshot(
        node("sync", "Kustomization"),
        (0..10_000)
            .map(|i| item(&format!("pod-{i}"), "Pod", "applied"))
            .collect(),
        &[],
    );
    let start = std::time::Instant::now();
    let graph = Graph::new(&data, &HashMap::new(), &kinds());
    let diagram = graph.diagram(&HashSet::new());
    eprintln!("10k resources and layout {:?}", start.elapsed());
    let mut camera = Camera::fit(&diagram, 940., 680.);
    assert!(diagram.visible(&camera, 940., 680.).len() < 200);
    camera.center(&diagram.cards[9999], 940., 680.);
    assert!(diagram.visible(&camera, 940., 680.).contains(&9999));
    let before = camera.world(255., 175.);
    camera.zoom(1.2, 255., 175.);
    let after = camera.world(255., 175.);
    assert!((before.0 - after.0).abs() < 0.5 && (before.1 - after.1).abs() < 0.5);
}
#[test]
fn partial_graph_distinguishes_omission_replacement_and_nested_external_scope() {
    use gpui_pods::inventory::flux::graph::Selection;
    let original = sample();
    let g = Graph::new(&original, &HashMap::new(), &kinds());
    let selected = &g.get("api-02").unwrap().node;
    assert_eq!(g.selection(selected), Selection::Present);
    let mut missing = snapshot(node("sync", "Kustomization"), vec![], &[]);
    assert_eq!(
        Graph::new(&missing, &HashMap::new(), &kinds()).selection(selected),
        Selection::Gone
    );
    missing.truncated = true;
    assert_eq!(
        Graph::new(&missing, &HashMap::new(), &kinds()).selection(selected),
        Selection::Uncertain
    );
    let mut replacement = item("api-02", "Pod", "descendant");
    replacement["node"]["row"]["uid"] = "new-uid".into();
    let mut missing = snapshot(node("sync", "Kustomization"), vec![replacement], &[]);
    missing.truncated = true;
    assert_eq!(
        Graph::new(&missing, &HashMap::new(), &kinds()).selection(selected),
        Selection::Gone
    );
    let child = snapshot(
        node("charts", "HelmRelease"),
        vec![
            item("upstream", "Service", "external"),
            item("key", "Secret", "applied"),
            item("nested", "HelmRelease", "applied"),
        ],
        &[],
    );
    let combined = Graph::new(
        &original,
        &HashMap::from([("charts".into(), child)]),
        &kinds(),
    );
    assert!(combined.get("upstream").unwrap().release.is_none());
    assert!(!combined.get("key").unwrap().inspectable);
    assert!(!combined.get("nested").unwrap().expandable);
    assert!(combined.get("charts").unwrap().expandable);
}
#[test]
fn graph_budget_is_shared_by_nodes_edges_and_issues() {
    use gpui_pods::inventory::flux::graph::Budget;
    let mut b = Budget::default();
    assert!(b.reserve(10000, 5000, 100));
    assert!(b.reserve(50000, 5000, 100));
    let mut grown = Budget::default();
    assert!(grown.reserve(60000, 1000, 10));
    assert!(!grown.reserve(50000, 5000, 100));
    assert!(!grown.reserve(1, 128000, 0));
    assert!(!grown.reserve(0, 0, 64000));
    assert!(grown.reserve(4000, 127000, 0));
}
#[test]
fn over_budget_root_is_visibly_partial_and_releases_dropped_diagnostics() {
    let mut data = sample();
    data.issues = (0..64001)
        .map(|_| gpui_pods::inventory::flux::Issue {
            label: "api".into(),
            parent: None,
            reason: "unresolved".into(),
        })
        .collect();
    data.bound();
    assert!(data.truncated);
    assert_eq!(data.issues.len(), 64000);
    assert!(gpui_pods::inventory::flux::graph::Budget::default().include(&data));
}

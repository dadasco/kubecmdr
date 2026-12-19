use gpui_pods::{
    inventory::flux::{Line, Snapshot, Tree},
    navigation::{Catalog, Item, Matches},
    resources::Kind,
};
use serde_json::{Value, json};
fn kind(name: &str, group: &str) -> Kind {
    Kind {
        id: name.into(),
        kind: name.into(),
        plural: format!("{}s", name.to_lowercase()),
        group: group.into(),
        version: "v1".into(),
        section: "Discovered".into(),
        namespaced: true,
    }
}
fn kinds() -> Vec<Kind> {
    vec![
        kind("GitRepository", "source.toolkit.fluxcd.io"),
        kind("Kustomization", "kustomize.toolkit.fluxcd.io"),
        kind("Pod", ""),
        kind("Secret", ""),
        kind("Deployment", "apps"),
    ]
}
fn node(uid: &str, resource: &str, expandable: bool) -> Value {
    json!({"row":{"uid":uid,"name":uid,"namespace":"ops","status":"Ready"},"resource":resource,"expandable":expandable})
}
fn snapshot(nodes: Vec<Value>, edges: &[(&str, &str)]) -> Snapshot {
    serde_json::from_value(json!({"nodes":nodes,"edges":edges.iter().map(|(from,to)|json!({"from":from,"to":to,"relation":"source"})).collect::<Vec<_>>(),"issues":[]})).unwrap()
}
fn root() -> Snapshot {
    snapshot(
        vec![
            node("repo", "GitRepository", false),
            node("sync", "Kustomization", true),
            node("other", "Kustomization", true),
        ],
        &[("repo", "sync"), ("repo", "sync")],
    )
}
fn branch() -> Snapshot {
    snapshot(
        vec![node("service", "Deployment", true)],
        &[("sync", "service")],
    )
}
fn names(tree: &Tree) -> Vec<&str> {
    tree.lines
        .iter()
        .filter_map(|line| match line {
            Line::Object(e) => Some(e.node.row.name.as_str()),
            _ => None,
        })
        .collect()
}
#[test]
fn discovery_checks_both_group_and_kind() {
    let mut m = Matches::default();
    let supported = Catalog::new(kinds());
    m.update(&supported, "flux");
    assert!(m.rows.starts_with(&[Item::Section(0), Item::Flux]));
    assert!(m.rows.contains(&Item::Kind(0)), "retain matching CRDs");
    let mut m = Matches::default();
    m.update(
        &Catalog::new(vec![kind("Kustomization", "other.test")]),
        "flux",
    );
    assert!(m.rows.is_empty());
    let mut cluster_kind = kind("Kustomization", "kustomize.toolkit.fluxcd.io");
    cluster_kind.namespaced = false;
    assert!(!cluster_kind.flux());
}
#[test]
fn load_expanded_branches_only_and_ignore_late_frames() {
    let mut tree = Tree::default();
    tree.refresh();
    assert!(tree.finish(1, None, Some(root())));
    assert_eq!(names(&tree), ["repo", "sync", "other"]);
    assert_eq!(tree.counts[0], 3);
    assert!(tree.wanted.is_empty());
    assert!(tree.toggle("repo/sync"));
    assert_eq!(tree.wanted, ["sync"]);
    let sub = tree.request("session", Some("sync"), &kinds()).unwrap();
    assert_eq!(
        sub["parent"]["view"],
        json!({"generation":1,"connection":"session","resource":"Kustomization","namespace":"ops"})
    );
    assert_eq!(sub["parent"]["uid"], "sync");
    assert!(tree.finish(1, Some("sync"), Some(branch())));
    assert_eq!(tree.counts[0], 3);
    assert!(tree.toggle("repo/sync/service"));
    assert_eq!(tree.wanted, ["service"]);
    tree.toggle("repo");
    assert!(tree.wanted.is_empty());
    assert!(!tree.finish(1, Some("service"), Some(snapshot(vec![], &[]))));
    assert_eq!(names(&tree), ["repo", "other"]);
}
#[test]
fn stale_parents_block_child_requests_and_new_uids_drop_old_paths() {
    let mut tree = Tree::default();
    tree.refresh();
    tree.finish(1, None, Some(root()));
    tree.toggle("repo/sync");
    tree.finish(1, Some("sync"), Some(branch()));
    tree.toggle("repo/sync/service");
    tree.refresh();
    assert!(tree.stale());
    assert!(tree.wanted.is_empty());
    assert!(!tree.finish(1, None, Some(root())));
    tree.finish(2, None, Some(root()));
    assert_eq!(tree.wanted, ["sync"]);
    tree.finish(2, Some("sync"), None);
    assert!(tree.wanted.is_empty());
    assert!(names(&tree).contains(&"service"));
    tree.refresh();
    tree.finish(
        3,
        None,
        Some(snapshot(
            vec![
                node("repo", "GitRepository", false),
                node("new", "Kustomization", true),
            ],
            &[("repo", "new")],
        )),
    );
    assert_eq!(names(&tree), ["repo", "new"]);
    assert!(tree.wanted.is_empty());
    assert!(tree.node("service").is_none());
}
#[test]
fn cycle_reference_stops_and_details_require_discovery() {
    let mut tree = Tree::default();
    tree.refresh();
    tree.finish(
        1,
        None,
        Some(snapshot(
            vec![
                node("a", "Kustomization", true),
                node("b", "Kustomization", true),
            ],
            &[("a", "b"), ("b", "a")],
        )),
    );
    tree.toggle("a");
    tree.toggle("a/b");
    assert_eq!(names(&tree), ["a", "b", "a"]);
    assert!(!tree.toggle("a/b/a"));
    let inv = tree.node("a").unwrap().inspector(2, &kinds()).unwrap();
    assert_eq!(inv.entry(inv.selected().unwrap()).row.uid, "a");
    assert!(tree.node("a").unwrap().inspector(2, &[]).is_none());
}
#[test]
fn shared_nodes_do_not_duplicate_reads_and_secret_details_are_unavailable() {
    let mut tree = Tree::default();
    tree.refresh();
    tree.finish(
        1,
        None,
        Some(snapshot(
            vec![
                node("a", "GitRepository", false),
                node("b", "GitRepository", false),
                node("x", "Kustomization", true),
            ],
            &[("a", "x"), ("b", "x")],
        )),
    );
    tree.toggle("a/x");
    tree.toggle("b/x");
    assert_eq!(tree.wanted, ["x"]);
    tree.finish(
        1,
        Some("x"),
        Some(snapshot(vec![node("s", "Secret", false)], &[("x", "s")])),
    );
    assert!(tree.node("s").unwrap().inspector(1, &kinds()).is_none());
    assert_eq!(names(&tree), ["a", "x", "s", "b", "x", "s"]);
}
#[test]
fn shared_state_disappears_when_its_summary_identity_is_removed() {
    let mut tree = Tree::default();
    tree.refresh();
    tree.finish(1, None, Some(root()));
    tree.toggle("other");
    tree.finish(
        1,
        Some("other"),
        Some(snapshot(
            vec![node("sync", "Kustomization", true)],
            &[("other", "sync")],
        )),
    );
    tree.toggle("other/sync");
    tree.finish(1, Some("sync"), Some(branch()));
    assert!(tree.node("service").is_some());
    tree.refresh();
    tree.finish(
        2,
        None,
        Some(snapshot(vec![node("other", "Kustomization", true)], &[])),
    );
    assert!(tree.node("service").is_none());
    assert_eq!(tree.wanted, ["other"]);
}
#[test]
fn large_flat_summaries_do_not_issue_branch_requests() {
    let mut tree = Tree::default();
    tree.refresh();
    let data = snapshot(
        (0..10_000)
            .map(|i| node(&format!("repo-{i}"), "GitRepository", false))
            .collect(),
        &[],
    );
    let start = std::time::Instant::now();
    tree.finish(1, None, Some(data));
    eprintln!("10k sources projection {:?}", start.elapsed());
    assert_eq!(tree.lines.len(), 10_000);
    assert!(tree.wanted.is_empty());
}
#[test]
fn discovery_warnings_signal_incomplete_counts_and_reconnect() {
    let mut tree = Tree::default();
    tree.refresh();
    tree.finish(1,None,Some(serde_json::from_value(json!({"nodes":[],"edges":[],"issues":[{"parent":null,"label":"API groups","reason":"forbidden"}]})).unwrap()));
    assert!(
        tree.lines
            .iter()
            .any(|l| matches!(l,Line::Warning(s) if s.contains("Counts may be incomplete")))
    );
    assert!(
        tree.lines
            .iter()
            .any(|l| matches!(l,Line::Note(s) if s.contains("Reconnect")))
    );
}
#[test]
fn collapse_releases_shared_child_health_from_closed_branch() {
    let mut tree = Tree::default();
    tree.refresh();
    tree.finish(1, None, Some(root()));
    tree.toggle("repo/sync");
    tree.toggle("other");
    let mut other = node("service", "Deployment", true);
    other["row"]["status"] = "Failed".into();
    tree.finish(
        1,
        Some("other"),
        Some(snapshot(vec![other], &[("other", "service")])),
    );
    tree.finish(1, Some("sync"), Some(branch()));
    assert_eq!(tree.node("service").unwrap().row.status, "Failed");
    tree.toggle("other");
    assert_eq!(tree.node("service").unwrap().row.status, "Ready");
}

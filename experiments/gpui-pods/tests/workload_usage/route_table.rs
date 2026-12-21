use super::*;
use gpui_pods::inventory::related::route_table::{Snapshot, Table};
use kubecmdr_model::routes::{RouteSource, project_route};

fn route(name: &str, hosts: &[&str], path: &str, backend: &str, ns: &str) -> RouteSource {
    let mut o = object("HTTPRoute", "a", name, "");
    o["spec"] = json!({"hostnames":hosts,"parentRefs":[{"name":"edge","namespace":"gateway"}],
    "rules":[{"matches":[{"path":{"type":"PathPrefix","value":path},"method":"GET","headers":[{"name":"X-Example","value":"never-render"}]}],
    "backendRefs":[{"name":backend,"namespace":ns,"port":80}]}]});
    project_route("HTTPRoute", &o).unwrap()
}
fn table(sources: Vec<RouteSource>, limit: usize) -> Table {
    Table::new(
        4,
        vec!["a".into()],
        Snapshot {
            sources,
            match_limit: limit,
            truncated: false,
            issues: vec![],
        },
    )
}
#[test]
fn hostname_rows_keep_exact_source_on_filter_and_do_not_show_header_values() {
    let mut t = table(
        vec![
            route("first", &["b.test", "a.test"], "/orders", "store", "remote"),
            route("another", &["a.test"], "/billing", "pay", "a"),
        ],
        64000,
    );
    assert_eq!(t.group_count(), 2);
    assert_eq!(t.len(), 3);
    assert_eq!(t.row(0).host, "a.test");
    assert_eq!(t.row(0).matcher.path, "/billing");
    let id = t.row(1).id;
    let facts = t.row(1).facts().join(" ");
    assert!(facts.contains("X-Example") && !facts.contains("never-render"));
    assert!(facts.contains("gateway/edge"));
    assert!(facts.contains("remote/store:80"));
    assert_eq!(t.support_scope().unwrap(), ["a", "remote"]);
    for q in [" OrdERS ", "remote/store", "first"] {
        t.filter(q);
        assert_eq!(t.len(), 2);
        assert_eq!(t.row(0).id, id);
        assert_eq!(t.support_scope().unwrap(), ["remote"]);
    }
    t.filter("GaTeWay/EDGE");
    assert_eq!(t.len(), 3);
    let inv = t.inspector(id, &[kind("HTTPRoute")]).unwrap();
    assert_eq!(inv.entry(inv.selected().unwrap()).row.name, "first");
    assert_eq!(inv.scope(), ["a"]);
    assert!(t.inspector(id, &[kind("Secret")]).is_none());
    t.filter("nothing");
    assert_eq!(t.group_count(), 0);
    assert!(t.support_scope().is_none());
    assert!(t.inspector(id, &[kind("HTTPRoute")]).is_none());
}
#[test]
fn match_limit_caps_expansion_and_excludes_redirects_and_zero_weight_from_reads() {
    let mut r = route("first", &["a.test", "b.test"], "/", "store", "remote");
    r.rules[0].filters.push("RequestRedirect 302".into());
    let mut ignored = route("second", &["c.test"], "/", "pay", "a");
    ignored.rules[0].backends[0].weight = Some(0);
    let mut t = table(
        vec![r, ignored, route("hidden", &["d.test"], "/", "store", "b")],
        3,
    );
    assert_eq!(t.len(), 3);
    assert!(t.truncated());
    assert_eq!(t.row(0).action(), "Redirect 302");
    assert!(t.support_scope().is_none());
    t.filter("redirect");
    assert_eq!(t.len(), 2);
    let mut huge = route("big", &["many.test"], "/", "store", "a");
    huge.rules[0].matches = vec![huge.rules[0].matches[0].clone(); 64001];
    let limit = table(vec![huge], 1000000);
    assert_eq!(limit.len(), 64000);
    assert!(limit.truncated());
}
#[test]
fn aggregate_only_matching_services_once_per_hostname_and_sort_missing_last() {
    let mut t = table(
        vec![
            route("web", &["a.test", "b.test"], "/", "one", "a"),
            route("same", &["b.test"], "/api", "copy", "a"),
            route("more", &["b.test"], "/extra", "two", "a"),
            route("unknown", &["c.test"], "/", "missing", "a"),
        ],
        64000,
    );
    let plan = Plan::routes(&[kind("Pod"), kind("Service")]).unwrap();
    let mut services = source("Service", plan.owners());
    let mut pods = source("Pod", plan.members());
    services.set_scope(vec!["a".into()]);
    pods.set_scope(services.scope().to_vec());
    snapshot(
        &mut services,
        1,
        vec![
            service("a", "one", "app"),
            service("a", "copy", "app"),
            service("a", "two", "worker"),
        ],
    );
    snapshot(
        &mut pods,
        1,
        vec![member("a", "p", "app"), member("a", "q", "worker")],
    );
    assert!(pods.update_usage(4, Some("a"), vec![sample("a", "p"), sample("a", "q")], NOW));
    assert!(t.aggregate(&pods, Some(&services), NOW));
    assert_eq!(t.usage("b.test", Column::Cpu), Some(300.));
    assert_eq!(t.usage("a.test", Column::Cpu), Some(150.));
    assert_eq!(t.usage("c.test", Column::Cpu), None);
    t.sort(Column::Cpu);
    t.sort(Column::Cpu);
    assert_eq!(t.row(0).host, "b.test");
    assert_eq!(t.row(4).host, "c.test");
    t.filter("api");
    assert_eq!(t.usage("b.test", Column::Cpu), None);
    assert!(t.aggregate(&pods, Some(&services), NOW));
    assert_eq!(t.usage("b.test", Column::Cpu), Some(150.));
    assert!(t.expired(NOW + 120001));
    pods.set_scope(vec![]);
    assert!(!t.aggregate(&pods, Some(&services), NOW));
}
#[test]
fn shared_rule_hostnames_reuse_backend_keys_during_search() {
    let mut source = route("shared", &["a.test"], "/store", "api", "remote");
    let rule = &mut source.rules[0];
    rule.hosts = (0..10000).map(|i| format!("web-{i:05}.test")).collect();
    rule.backends = (0..16)
        .map(|i| {
            let mut b = rule.backends[0].clone();
            b.service_name = Some(format!("api-{i}"));
            b.label = format!("api-{i}:80");
            b
        })
        .collect();
    let start = std::time::Instant::now();
    let mut t = table(vec![source], 64000);
    eprintln!("Ten thousand hostnames {:?}", start.elapsed());
    let start = std::time::Instant::now();
    for q in ["missing", "remote/api-15", "web-09999", ""] {
        t.filter(q);
        assert_eq!(
            t.len(),
            match q {
                "missing" => 0,
                "web-09999" => 1,
                _ => 10000,
            }
        );
    }
    eprintln!("Four hostname searches {:?}", start.elapsed());
    assert_eq!(t.support_scope().unwrap(), ["remote"]);
}

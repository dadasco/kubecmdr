use super::*;

fn service(ns: &str, name: &str, app: &str) -> Value {
    let mut o = object("Service", ns, name, "");
    o["spec"] = json!({"selector":{"app":app}});
    o
}
fn member(ns: &str, name: &str, app: &str) -> Value {
    let mut o = object("Pod", ns, name, "");
    o["metadata"]["labels"] = json!({"app":app});
    o
}
fn feeds(
    k: &str,
    scope: &[&str],
    services: Vec<Value>,
    members: Vec<Value>,
) -> (Inventory, Inventory) {
    let plan = Plan::new(&kind(k), &[kind("Pod"), kind("Service")]).unwrap();
    let mut services_view = source("Service", plan.owners());
    let mut pods = source("Pod", plan.members());
    pods.set_scope(scope.iter().map(|s| s.to_string()).collect());
    services_view.set_scope(pods.scope().to_vec());
    snapshot(&mut services_view, 1, services);
    let readings = members
        .iter()
        .map(|o| {
            sample(
                o["metadata"]["namespace"].as_str().unwrap(),
                o["metadata"]["name"].as_str().unwrap(),
            )
        })
        .collect::<Vec<_>>();
    snapshot(&mut pods, 1, members);
    if scope.is_empty() {
        assert!(pods.update_usage(4, None, readings, NOW));
    } else {
        for ns in scope {
            let samples = readings
                .iter()
                .filter(|v| v.namespace == *ns)
                .cloned()
                .collect();
            assert!(pods.update_usage(4, Some(ns), samples, NOW));
        }
    }
    (pods, services_view)
}
#[test]
fn ingress_counts_each_pod_once_per_route_across_all_paths_and_services() {
    let mut inv = source("Ingress", Projection::Table);
    assert!(Plan::new(&kind("Ingress"), &[kind("Pod")]).is_none());
    let mut first = object("Ingress", "a", "first", "");
    first["spec"] = json!({"defaultBackend":{"service":{"name":"api"}},"rules":[{"http":{"paths":[{"backend":{"service":{"name":"api"}}},{"backend":{"service":{"name":"public"}}}]}}]});
    let mut second = object("Ingress", "a", "second", "");
    second["spec"] = json!({"backend":{"serviceName":"api"}});
    snapshot(&mut inv, 1, vec![first.clone(), second]);
    let (pods, mut services) = feeds(
        "Ingress",
        &[],
        vec![
            service("a", "api", "web"),
            service("a", "public", "web"),
            service("b", "api", "web"),
        ],
        vec![
            member("a", "one", "web"),
            member("b", "two", "web"),
            member("a", "another", "other"),
        ],
    );
    assert!(inv.aggregate(&pods, Some(&services), NOW));
    assert_eq!(cpu(&inv, "first"), Some(150.));
    assert_eq!(cpu(&inv, "second"), Some(150.));
    update(&mut services, 2, service("a", "public", "other"));
    assert!(inv.aggregate(&pods, Some(&services), NOW));
    assert_eq!(cpu(&inv, "first"), Some(300.));
    assert_eq!(cpu(&inv, "second"), Some(150.));
    first["spec"] = json!({"defaultBackend":{"service":{"name":"absent"}}});
    update(&mut inv, 2, first);
    assert_eq!(cpu(&inv, "first"), None);
    assert!(inv.aggregate(&pods, Some(&services), NOW));
    assert_eq!(cpu(&inv, "first"), None);
}

#[test]
fn gateway_routes_derive_exact_namespaces_ignore_redirects_and_drop_removed_backends() {
    for k in ["HTTPRoute", "GRPCRoute"] {
        let mut inv = source(k, Projection::Table);
        inv.set_scope(vec!["local".into()]);
        let mut route = object(k, "local", "edge", "");
        route["spec"] = json!({"rules":[
            {"filters":[{"type":"RequestRedirect"}],"backendRefs":[{"name":"ignored","namespace":"redirect"}]},
            {"backendRefs":[{"name":"api","namespace":"remote","weight":5},{"name":"api","namespace":"remote","port":8080},{"name":"api","weight":0},{"name":"invalid","kind":"Other","namespace":"ignore"},{"name":"ignored","group":"test.invalid","namespace":"skip"},{"name":"ignored","namespace":"../bad"}]}
        ]});
        snapshot(&mut inv, 1, vec![route.clone()]);
        assert_eq!(inv.support_scope().unwrap(), ["remote"]);
        let (pods, services) = feeds(
            k,
            &["remote"],
            vec![service("remote", "api", "web")],
            vec![member("remote", "one", "web")],
        );
        assert!(inv.aggregate(&pods, Some(&services), NOW));
        assert_eq!(cpu(&inv, "edge"), Some(150.));
        route["spec"]["rules"][1]["backendRefs"][2]["weight"] = 1.into();
        update(&mut inv, 2, route);
        assert_eq!(inv.support_scope().unwrap(), ["local", "remote"]);
        assert_eq!(cpu(&inv, "edge"), None);
        assert!(!inv.aggregate(&pods, Some(&services), NOW));
        let (pods, services) = feeds(
            k,
            &["local", "remote"],
            vec![
                service("local", "api", "web"),
                service("remote", "api", "web"),
            ],
            vec![
                member("local", "two", "web"),
                member("remote", "one", "web"),
            ],
        );
        assert!(inv.aggregate(&pods, Some(&services), NOW));
        assert_eq!(cpu(&inv, "edge"), Some(300.));
        assert!(inv.apply(
            3,
            Change::Delete {
                generation: 4,
                resource_version: "3".into(),
                namespace: Some("local".into()),
                name: "edge".into(),
                uid: "edge".into()
            }
        ));
        assert!(inv.support_scope().is_none());
    }
}

#[test]
fn shared_backends_sum_ten_thousand_pods_once_for_a_thousand_routes() {
    let mut inv = source("Ingress", Projection::Table);
    let routes = (0..1000)
        .map(|i| {
            let mut o = object("Ingress", "a", &format!("edge-{i}"), "");
            o["spec"] = json!({"defaultBackend":{"service":{"name":"api"}}});
            o
        })
        .collect();
    snapshot(&mut inv, 1, routes);
    let members = (0..10000)
        .map(|i| member("a", &format!("replica-{i}"), "web"))
        .collect();
    let (pods, services) = feeds("Ingress", &[], vec![service("a", "api", "web")], members);
    let start = std::time::Instant::now();
    for _ in 0..3 {
        assert!(inv.aggregate(&pods, Some(&services), NOW));
    }
    eprintln!("Three route totals passes {:?}", start.elapsed());
    assert_eq!(inv.visible.len(), 1000);
    for &id in &inv.visible {
        assert_eq!(inv.entry(id).cpu, Some(1500000.));
    }
    assert!(inv.totals_expired(NOW + 120001));
    assert!(inv.aggregate(&pods, Some(&services), NOW + 120001));
    assert_eq!(cpu(&inv, "edge-400"), None);
}
#[test]
fn scoped_gateway_route_search_follows_only_visible_backend_namespaces() {
    let mut inv = source("HTTPRoute", Projection::Table);
    inv.set_scope(vec!["front".into()]);
    let routes = ["blue", "green"].map(|ns| {
        let mut o = object("HTTPRoute", "front", ns, "");
        o["spec"] = json!({"rules":[{"backendRefs":[{"name":"web","namespace":ns}]}]});
        o
    });
    snapshot(&mut inv, 1, routes.into());
    assert_eq!(inv.support_scope().unwrap(), ["blue", "green"]);
    inv.filter("blue");
    assert_eq!(inv.support_scope().unwrap(), ["blue"]);
    inv.filter("missing");
    assert!(inv.support_scope().is_none());
    inv.filter("");
    assert_eq!(inv.support_scope().unwrap(), ["blue", "green"]);
}

#[path = "parents.rs"]
mod parents;

#[path = "route_table.rs"]
mod route_table;

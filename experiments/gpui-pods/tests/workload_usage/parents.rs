use super::*;
use gpui_pods::inventory::related::dependencies::Links;

fn routes(k: &str, parent: &str, backend: &str) -> Value {
    let mut o = object(k, "apps", "route", "");
    o["metadata"]["generation"] = 3.into();
    o["spec"] = json!({"parentRefs":[{"name":parent,"namespace":"entry","sectionName":"web","port":443}],"rules":[{"backendRefs":[{"name":"web","namespace":backend}]}]});
    o
}
fn gateway(name: &str, class: &str) -> Value {
    let mut o = object("Gateway", "entry", name, "");
    o["spec"] = json!({"gatewayClassName":class});
    o
}
fn graph(k: &str, required: &[&str]) -> Links {
    let kinds: Vec<_> = required.iter().copied().map(kind).collect();
    Links::for_view(&source(k, Projection::Table), &kinds).unwrap()
}
fn rows<'a>(links: &'a mut Links, name: &str) -> &'a mut Inventory {
    links
        .sources
        .iter_mut()
        .find(|i| i.kind.as_ref().unwrap().kind == name)
        .unwrap()
}
#[test]
fn gateway_rollup_waits_for_both_routes_and_honors_current_rejections() {
    let mut inv = source("Gateway", Projection::Table);
    inv.set_scope(vec!["entry".into()]);
    snapshot(&mut inv, 1, vec![gateway("edge", "shared")]);
    let mut links = graph("Gateway", &["HTTPRoute", "GRPCRoute"]);
    let mut http = routes("HTTPRoute", "edge", "blue");
    snapshot(rows(&mut links, "HTTPRoute"), 1, vec![http.clone()]);
    assert!(links.install(&mut inv).is_none());
    assert!(inv.support_scope().is_none());
    snapshot(
        rows(&mut links, "GRPCRoute"),
        1,
        vec![routes("GRPCRoute", "edge", "green")],
    );
    assert_eq!(links.install(&mut inv), Some(true));
    assert_eq!(inv.support_scope().unwrap(), ["blue", "green"]);
    http["status"] = json!({"parents":[{"parentRef":http["spec"]["parentRefs"][0],"conditions":[{"type":"ResolvedRefs","status":"False","observedGeneration":2}]}]});
    update(rows(&mut links, "HTTPRoute"), 2, http.clone());
    assert_eq!(links.install(&mut inv), Some(false));
    assert_eq!(inv.support_scope().unwrap(), ["blue", "green"]);
    http["status"]["parents"][0]["conditions"][0]["observedGeneration"] = 3.into();
    update(rows(&mut links, "HTTPRoute"), 3, http.clone());
    assert_eq!(links.install(&mut inv), Some(true));
    assert_eq!(inv.support_scope().unwrap(), ["green"]);
    http["status"]["parents"][0]["parentRef"]["port"] = 80.into();
    update(rows(&mut links, "HTTPRoute"), 4, http);
    assert_eq!(links.install(&mut inv), Some(true));
    assert_eq!(inv.support_scope().unwrap(), ["blue", "green"]);
    inv.restart(5);
    assert!(links.install(&mut inv).is_none());
}

#[test]
fn gateway_class_combines_gateways_and_deduplicates_shared_backends() {
    let mut inv = source("GatewayClass", Projection::Table);
    snapshot(
        &mut inv,
        1,
        vec![
            object("GatewayClass", "", "shared", ""),
            object("GatewayClass", "", "unused", ""),
        ],
    );
    let mut links = graph("GatewayClass", &["HTTPRoute", "GRPCRoute", "Gateway"]);
    snapshot(
        rows(&mut links, "Gateway"),
        1,
        vec![gateway("one", "shared"), gateway("two", "shared")],
    );
    snapshot(
        rows(&mut links, "HTTPRoute"),
        1,
        vec![routes("HTTPRoute", "one", "blue")],
    );
    snapshot(
        rows(&mut links, "GRPCRoute"),
        1,
        vec![routes("GRPCRoute", "two", "blue")],
    );
    assert_eq!(links.install(&mut inv), Some(true));
    let (pods, services) = feeds(
        "GatewayClass",
        &[],
        vec![service("blue", "web", "app")],
        vec![member("blue", "one", "app")],
    );
    assert!(inv.aggregate(&pods, Some(&services), NOW));
    assert_eq!(cpu(&inv, "shared"), Some(150.));
    assert_eq!(cpu(&inv, "unused"), None);
    update(rows(&mut links, "Gateway"), 2, gateway("two", "unused"));
    assert_eq!(links.install(&mut inv), Some(true));
    assert!(inv.aggregate(&pods, Some(&services), NOW));
    assert_eq!(cpu(&inv, "unused"), Some(150.));
}
#[test]
fn ingress_class_prefers_explicit_class_then_falls_back_to_annotation() {
    let mut inv = source("IngressClass", Projection::Table);
    snapshot(
        &mut inv,
        1,
        vec![
            object("IngressClass", "", "active", ""),
            object("IngressClass", "", "legacy", ""),
        ],
    );
    let mut links = graph("IngressClass", &["Ingress"]);
    let mut ingress = object("Ingress", "site", "web", "");
    ingress["spec"] =
        json!({"ingressClassName":"active","defaultBackend":{"service":{"name":"web"}}});
    ingress["metadata"]["annotations"] = json!({"kubernetes.io/ingress.class":"legacy"});
    snapshot(rows(&mut links, "Ingress"), 1, vec![ingress.clone()]);
    assert_eq!(links.install(&mut inv), Some(true));
    let (pods, services) = feeds(
        "IngressClass",
        &[],
        vec![service("site", "web", "app")],
        vec![member("site", "one", "app")],
    );
    assert!(inv.aggregate(&pods, Some(&services), NOW));
    assert_eq!(cpu(&inv, "active"), Some(150.));
    assert_eq!(cpu(&inv, "legacy"), None);
    ingress["spec"]["ingressClassName"] = Value::Null;
    update(rows(&mut links, "Ingress"), 2, ingress);
    assert_eq!(links.install(&mut inv), Some(true));
    assert_eq!(cpu(&inv, "active"), None);
    assert!(inv.aggregate(&pods, Some(&services), NOW));
    assert_eq!(cpu(&inv, "legacy"), Some(150.));
}

#[test]
fn unrelated_routes_preserve_the_installed_membership() {
    let mut inv = source("Gateway", Projection::Table);
    snapshot(&mut inv, 1, vec![gateway("edge", "shared")]);
    let mut links = graph("Gateway", &["HTTPRoute"]);
    snapshot(
        rows(&mut links, "HTTPRoute"),
        1,
        vec![routes("HTTPRoute", "edge", "blue")],
    );
    assert_eq!(links.install(&mut inv), Some(true));
    for n in 2..1002 {
        let mut unrelated = routes("HTTPRoute", "unrelated", &format!("team-{n}"));
        unrelated["metadata"]["name"] = format!("other-{n}").into();
        unrelated["metadata"]["uid"] = format!("uid-{n}").into();
        update(rows(&mut links, "HTTPRoute"), n, unrelated);
    }
    assert_eq!(rows(&mut links, "HTTPRoute").related_count(), 1001);
    assert_eq!(links.install(&mut inv), Some(false));
}

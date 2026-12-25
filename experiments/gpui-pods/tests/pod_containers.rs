use gpui_pods::pod_containers::{Opened, Variable, items, variable};
use serde_json::{Value, json};

fn pod() -> Value {
    json!({"spec":{
    "containers":[{"name":"web"},{"name":"proxy"}],
    "initContainers":[{"name":"bootstrap"},{"name":"agent","restartPolicy":"Always"}],
    "ephemeralContainers":[{"name":"debug"}]},
    "status":{"containerStatuses":[{"name":"proxy","state":{"waiting":{"reason":"ContainerCreating"}}},{"name":"web","ready":true,"restartCount":3,"state":{"running":{}}}],
        "initContainerStatuses":[{"name":"bootstrap","ready":false,"state":{"terminated":{"exitCode":0,"reason":"Completed"}}},{"name":"agent","ready":false,"state":{"running":{}}}]}})
}

#[test]
fn joins_by_role_and_name_and_opens_first_failure() {
    let pod = pod();
    let cs = items(&pod);
    assert_eq!(
        cs.iter().map(|c| c.name).collect::<Vec<_>>(),
        ["web", "proxy", "bootstrap", "agent", "debug"]
    );
    assert_eq!(cs[0].status["restartCount"], 3);
    assert_eq!(cs[2].state(), "Completed · exit 0");
    assert_eq!(cs[3].role, "Init sidecar");
    assert!(cs[3].failing());
    assert!(!cs[1].failing());
    assert_eq!(cs[4].state(), "Unknown");
    let mut open = Opened::default();
    open.refresh(&pod);
    assert!(open.has("agent"));
    open.toggle("web");
    open.refresh(&pod);
    assert!(open.has("web") && open.has("agent"));
    open.toggle("web");
    open.toggle("agent");
    open.refresh(&pod);
    assert!(!open.has("agent"));
}
#[test]
fn replaces_deleted_expansion_and_hides_literal_values_again() {
    let mut p = pod();
    let mut open = Opened::default();
    open.refresh(&p);
    open.toggle_variable("agent", 0);
    assert!(open.visible("agent", 0));
    assert!(!open.visible("agent", 1));
    open.refresh(&p);
    assert!(!open.visible("agent", 0));
    p["spec"]["initContainers"] = json!([]);
    open.refresh(&p);
    assert!(open.has("web"));
    assert!(!open.has("agent"));
    open.toggle_variable("web", 0);
    open.toggle("web");
    assert!(!open.visible("web", 0));
}
#[test]
fn environment_references_never_resolve_and_literal_values_require_a_click() {
    let reference = json!({"name":"FIELD","valueFrom":{"secretKeyRef":{"name":"ref","key":"key"}}});
    assert_eq!(
        variable(&reference, true),
        Variable::Reference("Secret · ref / key".into())
    );
    let literal = json!({"name":"FIELD","value":"demo"});
    assert_eq!(variable(&literal, false), Variable::Hidden);
    assert_eq!(variable(&literal, true), Variable::Shown("demo"));
}

#[test]
fn indicator_labels_distinguish_unknowns_from_zero_and_use_only_real_reasons() {
    use gpui_pods::pod_containers::indicator_label;
    let mut item = kubecmdr_model::ContainerIndicator {
        name: "app".into(),
        role: "app".into(),
        state: "unknown".into(),
        reason: None,
        restarts: None,
        running: false,
    };
    assert_eq!(
        indicator_label(&item),
        "app (app) · Unknown · Restarts unknown"
    );
    item.state = "unready".into();
    item.restarts = Some(0);
    assert_eq!(
        indicator_label(&item),
        "app (app) · Running, not ready · 0 restarts"
    );
    item.state = "failed".into();
    item.restarts = Some(1);
    item.reason = Some("CrashLoopBackOff".into());
    assert_eq!(
        indicator_label(&item),
        "app (app) · Failed · CrashLoopBackOff · 1 restart"
    );
}

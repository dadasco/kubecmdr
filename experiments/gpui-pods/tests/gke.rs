use gpui_pods::live_protocol::gke::{Endpoint, Form, projects};
use serde_json::{Value, json};

fn reply() -> Value {
    json!({"type":"clusters","page":{"unreachable":["zone-b"],"clusters":[
        {"project":"team","location":"west","name":"demo","status":"RUNNING","endpoints":["ip","dns"]},
        {"project":"team","location":"east","name":"demo","status":"PROVISIONING","endpoints":["ip"]},
        {"project":"team","location":"north","name":"closed","status":"ERROR","endpoints":[]}
    ]}})
}

#[test]
fn manual_entry_survives_failed_discovery_and_preserves_account() {
    let mut form = Form::new("account-a");
    assert!(form.find().is_none());
    form.project_changed(" team ");
    let request = form.find().unwrap();
    assert_eq!(
        request,
        json!({"type":"clusters","account":"account-a","project":"team"})
    );
    form.finish(&request, Value::Null);
    assert!(form.failed);
    form.details_changed(" west ", "  ");
    assert!(form.connect().is_none());
    form.details_changed(" west ", " demo ");
    assert_eq!(form.endpoint(), Endpoint::Dns);
    form.set_endpoint(Endpoint::Ip);
    assert_eq!(
        form.connect().unwrap().command,
        json!({"type":"connect","selection":{
            "type":"google","account":"account-a","project":"team","location":"west","cluster":"demo","endpoint":"ip"
        }})
    );
}

#[test]
fn select_binds_location_and_only_advertised_endpoints() {
    let mut f = Form::new("account-a");
    f.project_changed("team");
    let request = f.find().unwrap();
    f.finish(&request, reply());
    assert_eq!(f.page.as_ref().unwrap().unreachable, ["zone-b"]);
    f.select(0);
    assert_eq!(f.endpoint(), Endpoint::Dns);
    f.select(1);
    f.set_endpoint(Endpoint::Dns);
    assert_eq!(f.endpoint(), Endpoint::Ip);
    assert_eq!(
        f.connect().unwrap().command["selection"]["location"],
        "east"
    );
    f.select(2);
    assert!(f.connect().is_none());
    f.details_changed("north", "new");
    assert!(f.connect().is_some());
    f.project_changed("other");
    assert!(f.page.is_none() && f.connect().is_none());
    assert_eq!(f.endpoint(), Endpoint::Dns);
    f.finish(&request, reply());
    assert!(f.page.is_none());
}

#[test]
fn discovery_rejects_mismatched_results_and_distinguishes_empty_lists() {
    let mut f = Form::new("account-a");
    f.project_changed("team");
    let request = f.find().unwrap();
    let mut wrong = reply();
    wrong["page"]["clusters"][1]["project"] = json!("another");
    f.finish(&request, wrong);
    assert!(f.failed && f.page.is_none());
    f.finish(
        &request,
        json!({"type":"clusters","page":{"clusters":[],"unreachable":[]}}),
    );
    assert!(!f.failed && f.page.unwrap().clusters.is_empty());
    assert!(projects(json!({"type":"error","projects":[]})).is_none());
    let list = projects(json!({"type":"projects","projects":[{"id":"my-project","name":"Team"}]}))
        .unwrap();
    assert_eq!(list[0].id, "my-project");
}

#[cfg(all(feature = "live", not(target_family = "wasm")))]
#[test]
fn desktop_wire_format_round_trips_the_selected_target() {
    use kubecmdr_core::{
        AccountId, ClusterInfo, ClusterPage, Command, Endpoint as HostEndpoint, Reply, Selection,
    };
    let account = AccountId::new();
    let mut f = Form::new(&account.to_string());
    f.project_changed("team");
    let request = f.find().unwrap();
    assert!(
        matches!(serde_json::from_value::<Command>(request.clone()).unwrap(),
        Command::Clusters { account: id, project } if id == account && project == "team")
    );
    let reply = Reply::Clusters {
        page: ClusterPage {
            unreachable: vec![],
            clusters: vec![ClusterInfo {
                project: "team".into(),
                name: "app".into(),
                location: "east".into(),
                status: "RUNNING".into(),
                endpoints: vec![HostEndpoint::Ip],
            }],
        },
    };
    f.finish(&request, serde_json::to_value(reply).unwrap());
    f.select(0);
    let command = serde_json::from_value::<Command>(f.connect().unwrap().command).unwrap();
    assert!(
        matches!(command, Command::Connect { selection: Selection::Google {
        account: id, project, location, cluster, endpoint: HostEndpoint::Ip,
    }} if id == account && project == "team" && location == "east" && cluster == "app")
    );
}

use gpui_pods::{
    resources::Kind,
    workload_actions::{Access, Action::*, Session, Stage, replicas},
};
use serde_json::json;

fn kind(label: &str) -> Kind {
    Kind {
        id: "k".into(),
        group: "apps".into(),
        kind: label.into(),
        version: "v1".into(),
        plural: label.to_ascii_lowercase() + "s",
        namespaced: true,
        section: "Workloads".into(),
    }
}
fn start(label: &str) -> Session {
    Session::new(
        &kind(label),
        json!({"uid":"old","name":"api","namespace":"default","view":{"resource":"k"}}),
    )
    .unwrap()
}
#[test]
fn restrict_to_verified_workloads_and_permissions() {
    let mut k = kind("Deployment");
    k.group = "other".into();
    assert!(Session::new(&k, json!({"uid":"a","name":"x","namespace":"test"})).is_none());
    assert!(Session::new(&kind("Deployment"), json!({"name":"x","namespace":"test"})).is_none());
    let mut s = start("Deployment");
    assert_eq!(s.check(Restart)["type"], "checkDeploymentRestart");
    assert_eq!(s.check(Restart)["object"]["uid"], "old");
    s.choose(Restart);
    assert_eq!(s.stage, Stage::Menu);
    s.checked(
        Restart,
        json!({"type":"deploymentRestartAccess","allowed":false}),
    );
    s.checked(
        Scale,
        json!({"type":"deploymentScaleAccess","allowed":"true"}),
    );
    s.checked(
        Delete,
        json!({"type":"statefulSetDeleteAccess","allowed":true}),
    );
    assert_eq!(s.access(Restart), Access::Denied);
    for a in [Scale, Delete, Restart] {
        s.choose(a);
        assert_eq!(s.stage, Stage::Menu);
    }
}
#[test]
fn scale_requires_current_version_and_distinct_valid_count() {
    let mut s = start("StatefulSet");
    s.checked(
        Scale,
        json!({"type":"statefulSetScaleAccess","allowed":true}),
    );
    assert_eq!(s.choose(Scale).unwrap()["type"], "readStatefulSetScale");
    assert!(s.submit("0").is_none());
    s.read_scale(json!({"type":"statefulSetScale","replicas":3,"resourceVersion":"42"}));
    for v in ["", "3", "03", "-1", "1.2", "1e3", " 0", "+1", "2147483648"] {
        assert!(s.submit(v).is_none());
    }
    assert_eq!(replicas("2147483647"), Some(i32::MAX));
    let cmd = s.submit("0").unwrap();
    assert_eq!(cmd["type"], "scaleStatefulSet");
    assert_eq!(cmd["object"]["uid"], "old");
    assert_eq!(cmd["replicas"], 0);
    assert_eq!(cmd["resourceVersion"], "42");
    assert!(s.submit("4").is_none());
    s.finish(json!({"type":"statefulSetScaled"}));
    assert_eq!(s.stage, Stage::Done(Scale));
    let notice = s.notification().unwrap();
    assert!(!notice.error);
    assert_eq!(notice.text, "Scale requested for default/api.");
}
#[test]
fn exact_name_required_and_stale_dialog_cannot_write() {
    let mut s = start("Deployment");
    s.checked(
        Delete,
        json!({"type":"deploymentDeleteAccess","allowed":true}),
    );
    s.choose(Delete);
    for v in ["", "Api", "api ", "default/api"] {
        assert!(s.submit(v).is_none());
    }
    assert_eq!(s.submit("api").unwrap()["type"], "deleteDeployment");
    assert!(s.submit("api").is_none());
    s.finish(json!({"type":"statefulSetDeleted"}));
    assert_eq!(s.stage, Stage::Unknown(Delete));
    assert_eq!(
        s.notification().unwrap().text,
        "Could not confirm delete for default/api. Check live status before retrying."
    );
    let mut s = start("StatefulSet");
    s.checked(
        Restart,
        json!({"type":"statefulSetRestartAccess","allowed":true}),
    );
    s.choose(Restart);
    s.invalidate();
    assert!(s.submit("").is_none());
    s.checked(
        Restart,
        json!({"type":"statefulSetRestartAccess","allowed":true}),
    );
    s.choose(Restart);
    assert!(s.submit("").is_none());
}
#[test]
fn separate_rejected_writes_from_unknown_outcomes() {
    for (code, expected) in [
        ("forbidden", Stage::Denied),
        ("rejected", Stage::Rejected(Restart)),
        ("notFound", Stage::Rejected(Restart)),
        ("invalidResource", Stage::Rejected(Restart)),
        ("network", Stage::Unknown(Restart)),
        ("timeout", Stage::Unknown(Restart)),
        ("", Stage::Unknown(Restart)),
    ] {
        let mut s = start("Deployment");
        s.checked(
            Restart,
            json!({"type":"deploymentRestartAccess","allowed":true}),
        );
        s.choose(Restart);
        s.submit("").unwrap();
        assert!(s.notification().is_none());
        s.failed(code);
        assert_eq!(s.stage, expected);
        let notice = s.notification().unwrap();
        assert!(notice.error);
        assert_eq!(
            notice.text,
            match expected {
                Stage::Denied => "Access denied for default/api.",
                Stage::Rejected(_) =>
                    "Restart rejected for default/api. Refresh and check the deployment.",
                _ =>
                    "Could not confirm restart for default/api. Check live status before retrying.",
            }
        );
        assert!(s.submit("").is_none());
    }
}

#[test]
fn read_failure_and_stateful_delete_notices() {
    let mut s = start("Deployment");
    s.checked(
        Scale,
        json!({"type":"deploymentScaleAccess","allowed":true}),
    );
    s.choose(Scale);
    s.read_scale(json!({"message":"private host details"}));
    let notice = s.notification().unwrap();
    assert!(notice.error);
    assert_eq!(
        notice.text,
        "Could not read replicas for default/api. Refresh and try again."
    );

    for success in [true, false] {
        let mut s = start("StatefulSet");
        s.checked(
            Delete,
            json!({"type":"statefulSetDeleteAccess","allowed":true}),
        );
        s.choose(Delete);
        s.submit("api").unwrap();
        if success {
            s.finish(json!({"type":"statefulSetDeleted"}));
        } else {
            s.failed("rejected");
        }
        let notice = s.notification().unwrap();
        assert_eq!(notice.error, !success);
        assert_eq!(
            notice.text,
            if success {
                "Deletion requested for default/api."
            } else {
                "Delete rejected for default/api. Refresh and check the StatefulSet."
            }
        );
    }
}

#[test]
fn write_heading_distinguishes_same_named_clusters() {
    use gpui_pods::inspection::write_cluster;
    assert_eq!(write_cluster("source · context", None), "source · context");
    let gke =
        |project: &str| write_cluster("app · west", Some(("app", &format!("{project} · west"))));
    assert_ne!(gke("test"), gke("production"));
    assert_eq!(gke("production"), "app · production · west");
}

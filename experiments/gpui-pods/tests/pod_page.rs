use gpui_pods::inspection::pod::Section;
use gpui_pods::inspection::pod::{Page, Warning};
use serde_json::json;
trait LookUp {
    fn field(&self, name: &str) -> Option<&str>;
}
impl LookUp for Section {
    fn field(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

#[test]
fn overview_keeps_zeroes_and_owners_and_formats_transitions() {
    let pod = json!({
        "metadata":{"creationTimestamp":"2026-05-01T10:00:00Z","uid":"uid-01",
          "ownerReferences":[{"controller":true,"kind":"Job","name":"runner"},{"kind":"Other","name":"extra"}]},
        "spec":{"containers":[{"name":"web"}],"initContainers":[{"name":"startup"}],"priority":0,
                "terminationGracePeriodSeconds":0,"securityContext":{"runAsNonRoot":false}},
        "status":{"phase":"Pending","conditions":[{"type":"PodScheduled","status":"False",
            "reason":"Unschedulable","message":"Insufficient memory","lastTransitionTime":"2026-05-01T11:00:00Z"}]}
    });
    let page = Page::overview(&pod, |s| format!("local {s}"));
    assert_eq!(page.warnings, [Warning::Scheduling("Unschedulable".into())]);
    assert_eq!(page.sections.len(), 3);
    let summary = &page.sections[0];
    assert_eq!(summary.field("Controlled by"), Some("Job / runner"));
    assert_eq!(summary.field("Owner"), Some("Other / extra"));
    assert_eq!(summary.field("Created"), Some("local 2026-05-01T10:00:00Z"));
    assert_eq!(summary.field("Container names"), Some("web, startup"));
    assert_eq!(summary.field("Node"), None);
    let config = &page.sections[1];
    assert_eq!(config.field("Priority"), Some("0"));
    assert_eq!(config.field("Grace period (s)"), Some("0"));
    assert!(config.field("Security context").unwrap().contains("false"));
    let c = &page.sections[2].conditions[0];
    assert_eq!(
        (&*c.label, &*c.status, &*c.explanation),
        (
            "PodScheduled",
            "False",
            "Unschedulable · Insufficient memory"
        )
    );
    assert_eq!(c.time.as_deref(), Some("local 2026-05-01T11:00:00Z"));
}
#[test]
fn warnings_target_only_failing_containers_by_name_and_include_last_exit() {
    let pod = json!({
        "spec":{"containers":[{"name":"booting"},{"name":"web"}],"initContainers":[{"name":"setup"}]},
        "status":{"containerStatuses":[
            {"name":"web","ready":false,"state":{"running":{}},"lastState":{"terminated":{"exitCode":137,"reason":"OOMKilled"}}},
            {"name":"booting","state":{"waiting":{"reason":"ContainerCreating"}}}],
        "initContainerStatuses":[{"name":"setup","state":{"terminated":{"exitCode":1}}}]}
    });
    let page = Page::overview(&pod, str::to_owned);
    assert_eq!(
        page.warnings,
        [
            Warning::Container {
                name: "web".into(),
                detail: "Running · Not ready · Previous · OOMKilled · exit 137".into()
            },
            Warning::Container {
                name: "setup".into(),
                detail: "Terminated · exit 1".into()
            }
        ]
    );
    let empty = Page::overview(&json!({}), str::to_owned);
    assert!(empty.warnings.is_empty());
    assert!(
        empty
            .sections
            .iter()
            .all(|s| s.fields.is_empty() && s.conditions.is_empty())
    );
}

#[test]
fn network_shows_dual_stack_fallback_and_all_container_roles() {
    let network = Page::networking(&json!({
        "status":{"podIP":"192.0.2.1","podIPs":[{"ip":"192.0.2.1"},{"ip":"2001:db8::1"}],"hostIP":"192.0.2.2","hostIPs":[]},
        "spec":{"containers":[{"name":"web","ports":[{"name":"http","containerPort":80,"hostPort":8080}]}],
            "initContainers":[{"name":"resolver","ports":[{"protocol":"UDP","containerPort":53,"hostIP":"192.0.2.2","hostPort":5353}]}],
            "ephemeralContainers":[{"name":"debug","ports":[{"containerPort":8081}]}],
            "dnsConfig":{"options":[{"name":"ndots","value":"1"}]},"hostAliases":[{"ip":"192.0.2.3","hostnames":["fixture"]}]}
    }));
    let addresses = &network.sections[0];
    assert_eq!(addresses.field("Pod IPs"), Some("192.0.2.1, 2001:db8::1"));
    assert_eq!(addresses.field("Host IPs"), Some("192.0.2.2"));
    assert_eq!(addresses.field("Host network"), Some("false"));
    assert!(
        addresses
            .field("DNS configuration")
            .unwrap()
            .contains("ndots")
    );
    assert!(addresses.field("Host aliases").unwrap().contains("fixture"));
    let ports = &network.sections[1];
    assert_eq!(ports.field("web"), Some("http · 80/TCP · on *:8080"));
    assert_eq!(ports.field("resolver"), Some("53/UDP · on 192.0.2.2:5353"));
    assert_eq!(ports.field("debug"), Some("8081/TCP"));
}
#[test]
fn scheduling_distinguishes_hard_and_soft_rules() {
    let page = Page::scheduling(&json!({"spec":{
        "preemptionPolicy":"Never",
        "schedulingGates":[{"name":"example.test/ready"}],
        "affinity":{"nodeAffinity":{
            "requiredDuringSchedulingIgnoredDuringExecution":{"nodeSelectorTerms":[]},
            "preferredDuringSchedulingIgnoredDuringExecution":[{"weight":1}]},
            "podAntiAffinity":{"requiredDuringSchedulingIgnoredDuringExecution":[{"topologyKey":"zone"}]}},
        "tolerations":[{"tolerationSeconds":0}],
        "topologySpreadConstraints":[{"maxSkew":1}]}}));
    let placement = &page.sections[0];
    assert_eq!(placement.field("Preemption"), Some("Never"));
    assert!(placement.field("Gates").unwrap().contains("ready"));
    let rules = &page.sections[1];
    for (field, needle) in [
        ("Required · Node affinity", "nodeSelectorTerms"),
        ("Preferred · Node affinity", "weight"),
        ("Required · Pod anti-affinity", "zone"),
        ("Tolerations", "0"),
        ("Topology spread", "maxSkew"),
    ] {
        assert!(rules.field(field).unwrap().contains(needle));
    }
}
#[test]
fn storage_limits_references_and_associates_devices_and_mounts() {
    let page = Page::storage(&json!({"spec":{
        "volumes":[
            {"name":"id","projected":{"sources":[
                {"secret":{"name":"ref","token":"hidden-value","items":[{"key":"file","path":"key.pem","value":"hidden-value"}]}},
                {"serviceAccountToken":{"path":"token","expirationSeconds":3600,"token":"hidden-value"}},
                {"podCertificate":{"keyPath":"identity.pem","privateKey":"hidden-value"}},
                {"clusterTrustBundle":{"path":"roots.pem","token":"hidden-value"}},
                {"downwardAPI":{"items":[{"path":"ns","fieldRef":{"fieldPath":"metadata.namespace","credential":"hidden-value"}}]}},
                {"future":{"data":"hidden-value"}}]}},
            {"name":"data","csi":{"driver":"storage.local","volumeAttributes":{"content":"hidden-value"},"nodePublishSecretRef":{"name":"volume-auth","password":"hidden-value"}}},
            {"name":"other","futureDriver":{"value":"hidden-value"}}],
        "containers":[{"name":"web","volumeMounts":[{"name":"id","mountPath":"/etc/id","value":"hidden-value"}]}],
        "initContainers":[{"name":"init","volumeDevices":[{"name":"id","devicePath":"/dev/test"}]}],
        "ephemeralContainers":[{"name":"inspect","volumeMounts":[{"name":"data","mountPath":"/data","readOnly":true}]}]
    }}));
    let all = format!("{:?}", page.sections);
    for expected in [
        "ref",
        "key.pem",
        "identity.pem",
        "3600",
        "roots.pem",
        "metadata.namespace",
        "volume-auth",
        "futureDriver",
    ] {
        assert!(all.contains(expected), "missing {expected}");
    }
    assert!(!all.contains("hidden-value"));
    assert_eq!(page.sections.len(), 3);
    let id = page.sections[0].mounts.as_ref().unwrap();
    assert_eq!(id.len(), 2);
    assert_eq!(id[0].0, "web");
    assert!(id[0].1.contains("/etc/id"));
    assert!(id[1].1.contains("/dev/test"));
    assert_eq!(page.sections[1].mounts.as_ref().unwrap()[0].0, "inspect");
    assert!(page.sections[2].mounts.as_ref().unwrap().is_empty());
    assert!(Page::storage(&json!({})).sections.is_empty());
}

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

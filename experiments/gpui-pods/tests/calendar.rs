use chrono::NaiveDate;
use gpui_pods::{
    inventory::{
        Inventory,
        calendar::{Warning, Week},
    },
    resources::Kind,
};
use kubecmdr_model::Change;
use serde_json::{Value, json};

fn inv(specs: Vec<Value>) -> Inventory {
    let kind:Kind=serde_json::from_value(json!({"group":"batch","version":"v1","kind":"CronJob","id":"cronjobs.batch","plural":"cronjobs","namespaced":true,"section":"Workloads","watchable":true})).unwrap();
    let mut inv = Inventory::connected(1, kind, vec![]);
    let objects = specs
        .into_iter()
        .enumerate()
        .map(|(i, spec)| job(i, spec))
        .collect();
    inv.apply(
        1,
        Change::Snapshot {
            generation: 1,
            objects,
            resource_version: "1".into(),
        },
    );
    inv
}
fn job(i: usize, spec: Value) -> Value {
    json!({"kind":"CronJob","apiVersion":"batch/v1","metadata":{"name":format!("job-{i:05}"),"namespace":"jobs","uid":format!("id-{i}")},"spec":spec})
}
fn week(input: &[&str], monday: &str, zone: &str) -> Week {
    let inventory = inv(input
        .iter()
        .map(|schedule| json!({"schedule":schedule,"timeZone":"UTC"}))
        .collect());
    Week::project(&inventory, monday.parse().unwrap(), zone).unwrap()
}
const MON: &str = "2026-12-14";
#[test]
fn repeated_schedules_and_frequent_jobs() {
    let w = week(
        &[
            "* * * * *",
            "*/5 * * * *",
            "*/15 9 * * MON-FRI",
            "@hourly",
            "0 * * * *",
        ],
        MON,
        "UTC",
    );
    let list = w.details(9);
    assert_eq!(list.total, 60 + 12 + 4 + 2);
    assert_eq!(list.jobs, 5);
    assert_eq!(w.hours[9].individual, 2);
    assert_eq!(w.hours[9].frequent, 3);
    assert_eq!(
        list.frequent
            .iter()
            .map(|x| (x.cadence, x.count))
            .collect::<Vec<_>>(),
        [(1, 60), (5, 12), (15, 4)]
    );
    assert_eq!(w.hours[6 * 24 + 9].frequent, 2);
    assert_eq!(w.frequent.len(), 3);
}
#[test]
fn day_restrictions_and_irregular_starts() {
    let w = week(
        &[
            "0 0 15 DEC MON",
            "59 23 * * SUN",
            "1,4,43 23 * * SUN",
            "*/20 23 * * SUN",
        ],
        MON,
        "UTC",
    );
    assert_eq!(
        (0..7)
            .map(|d| w.hours[d * 24].individual)
            .collect::<Vec<_>>(),
        [1, 1, 0, 0, 0, 0, 0]
    );
    let list = w.details(167);
    assert_eq!(list.jobs, 3);
    assert_eq!(
        list.starts
            .iter()
            .map(|s| s.at / 60 % 60)
            .collect::<Vec<_>>(),
        [0, 1, 4, 20, 40, 43, 59]
    );
}
#[test]
fn transition_hours_are_not_skipped_or_merged() {
    let spring = week(&["@hourly"], "2026-03-23", "Europe/Amsterdam");
    assert_eq!(spring.hours.len(), 167);
    assert!(
        spring.days[6]
            .hours
            .iter()
            .all(|&h| spring.hours[h].hour != 2)
    );
    let fall = week(&["@hourly"], "2026-10-19", "Europe/Amsterdam");
    assert_eq!(fall.hours.len(), 169);
    let extra = &fall.days[6].hours;
    assert_ne!(fall.hours[extra[2]].label, fall.hours[extra[3]].label);
    assert!(fall.hours[extra[2]].needs_label());
    assert!(fall.hours[extra[3]].needs_label());
    assert_eq!(fall.hours[extra[2]].hour, 2);
    assert_eq!(fall.hours[extra[3]].hour, 2);
    assert!(fall.hours.iter().all(|h| h.individual == 1));
    let half = week(&["* * * * *"], "2026-09-28", "Australia/Lord_Howe");
    assert_eq!(half.hours[146].label, "02:30");
    assert_eq!(half.details(146).total, 30);
}
#[test]
fn assumed_zones_suspension_invalid_schedules_and_empty_results() {
    let mut inventory = inv(vec![
        json!({"schedule":"@hourly"}),
        json!({"schedule":"0 9 * * *","timeZone":"Asia/Tokyo"}),
        json!({"schedule":"* * * * *","suspend":true}),
        json!({"schedule":"*/0 * * * *"}),
        json!({"schedule":"@daily","timeZone":"Unknown/Test"}),
        json!({}),
        json!({"schedule":"0 24 * * *"}),
        json!({"schedule":"15 6 * * *","timeZone":"Asia/Kathmandu"}),
    ]);
    let date: NaiveDate = MON.parse().unwrap();
    let w = Week::project(&inventory, date, "UTC").unwrap();
    assert_eq!(w.warnings.len(), 5);
    assert_eq!(w.warnings[0], (0, Warning::AssumeUtc));
    assert!(w.incomplete);
    assert_eq!(w.hours[0].individual, 3);
    assert_eq!(w.details(0).starts[2].at / 60 % 60, 30);
    assert!(w.frequent.is_empty());
    inventory.filter("00001");
    let filtered = Week::project(&inventory, date, "UTC").unwrap();
    assert_eq!(filtered.hours[0].individual, 1);
    assert!(filtered.warnings.is_empty());
    assert_eq!(filtered.jobs[0].namespace, "jobs");
}
#[test]
fn ten_thousand_identical_minutely_jobs_do_not_materialize_a_hundred_million_starts() {
    let inventory = inv(vec![
        json!({"schedule":"* * * * *","timeZone":"UTC"});
        10000
    ]);
    let start = std::time::Instant::now();
    let w = Week::project(&inventory, MON.parse().unwrap(), "UTC").unwrap();
    let details = w.details(0);
    eprintln!(
        "10k minutely CronJobs, week and first hour: {:?}",
        start.elapsed()
    );
    assert_eq!(details.total, 600000);
    assert_eq!(w.hours[167].frequent, 10000);
    assert_eq!(w.patterns(), 1);
    assert!(details.starts.is_empty());
}

#[test]
fn status_only_watch_does_not_invalidate_calendar_but_schedule_changes_do() {
    let spec = json!({"schedule":"0 1 * * *","timeZone":"UTC"});
    let mut inventory = inv(vec![spec.clone()]);
    let key = inventory.calendar_revision();
    let mut object = job(0, spec);
    object["status"] = json!({"active":[{"name":"new-run"}]});
    let change = |object| Change::Upsert {
        generation: 1,
        resource_version: "2".into(),
        object,
    };
    assert!(inventory.apply(2, change(object.clone())));
    assert!(inventory.calendar_revision() == key);
    object["spec"]["schedule"] = json!("@hourly");
    assert!(inventory.apply(3, change(object)));
    assert!(inventory.calendar_revision() != key);
    let next = inventory.calendar_revision();
    let week = Week::project(&inventory, MON.parse().unwrap(), "UTC").unwrap();
    assert_eq!(week.hours[0].individual, 1);
    let delete = |uid: &str| Change::Delete {
        generation: 1,
        resource_version: "3".into(),
        namespace: Some("jobs".into()),
        name: "job-00000".into(),
        uid: uid.into(),
    };
    assert!(inventory.apply(4, delete("stale")));
    assert!(inventory.calendar_revision() == next);
    assert!(inventory.apply(5, delete("id-0")));
    assert!(inventory.calendar_revision() != next);
    assert!(
        Week::project(&inventory, MON.parse().unwrap(), "UTC")
            .unwrap()
            .jobs
            .is_empty()
    );
}

#[test]
fn filtered_calendar_tracks_deletion_status_changes() {
    use kubecmdr_model::WorkloadStatus::{Scheduled, Terminating};
    for (filter, count) in [(Scheduled, 1), (Terminating, 1)] {
        let spec = json!({"schedule":"@hourly","timeZone":"UTC"});
        let mut inventory = inv(vec![spec.clone(), spec.clone()]);
        inventory.status_filter = Some(filter);
        inventory.rebuild();
        let key = inventory.calendar_revision();
        let mut object = job(0, spec);
        object["metadata"]["deletionTimestamp"] = json!("2026-12-19T06:00:00Z");
        inventory.apply(
            2,
            Change::Upsert {
                generation: 1,
                resource_version: "2".into(),
                object,
            },
        );
        assert!(inventory.calendar_revision() != key);
        let week = Week::project(&inventory, MON.parse().unwrap(), "UTC").unwrap();
        assert_eq!(week.hours[0].individual, count);
        assert_eq!(
            week.jobs[0].name,
            if filter == Scheduled {
                "job-00001"
            } else {
                "job-00000"
            }
        );
    }
}

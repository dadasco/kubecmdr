//! Project the filtered CronJobs into a local week. Keep a single rule
//! per (zone, schedule) and materialize starts only for the selected hour.
mod rule;
mod timeline;

use super::Inventory;
use chrono::NaiveDate;
use jiff::tz::TimeZone;
use rule::Rule;
use serde_json::Value;
use std::collections::HashMap;
use timeline::Part;
pub use timeline::monday;

#[derive(PartialEq)]
pub(super) struct Spec {
    schedule: Box<str>,
    zone: Option<Box<str>>,
    suspended: bool,
}
impl Spec {
    pub(super) fn read(spec: &Value) -> Self {
        Self {
            schedule: spec["schedule"].as_str().unwrap_or_default().trim().into(),
            zone: match &spec["timeZone"] {
                Value::Null => None,
                v => Some(v.as_str().unwrap_or_default().into()),
            },
            suspended: spec["suspend"] == true,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Warning {
    AssumeUtc,
    Invalid,
}
pub struct Day {
    pub date: NaiveDate,
    pub hours: Vec<usize>,
}
pub struct Hour {
    pub start: i64,
    pub end: i64,
    pub hour: u8,
    pub label: String,
    pub individual: usize,
    pub frequent: usize,
}
impl Hour {
    pub fn needs_label(&self) -> bool {
        self.label.len() > 5 || !self.label.ends_with(":00")
    }
}
pub struct Job {
    pub namespace: String,
    pub name: String,
}
pub struct Start {
    pub job: usize,
    pub at: i64,
}
pub struct Frequent {
    pub job: usize,
    pub cadence: u8,
    pub count: usize,
}
#[derive(Default)]
pub struct Details {
    pub starts: Vec<Start>,
    pub frequent: Vec<Frequent>,
    pub total: usize,
    pub jobs: usize,
}
struct Pattern {
    rule: Rule,
    zone: usize,
    members: Vec<usize>,
}
pub struct Week {
    pub days: Vec<Day>,
    pub hours: Vec<Hour>,
    pub jobs: Vec<Job>,
    pub frequent: Vec<Frequent>,
    pub warnings: Vec<(usize, Warning)>,
    pub incomplete: bool,
    local: TimeZone,
    zones: Vec<Vec<Vec<Part>>>,
    patterns: Vec<Pattern>,
}
impl Week {
    pub fn project(inv: &Inventory, date: NaiveDate, display_zone: &str) -> Option<Self> {
        if !inv.kind.as_ref()?.cronjobs() {
            return None;
        }
        let local = timeline::zone(display_zone)?;
        let (days, hours) = timeline::layout(date, &local)?;
        let mut week = Self {
            days,
            hours,
            jobs: vec![],
            frequent: vec![],
            warnings: vec![],
            incomplete: false,
            local,
            zones: vec![],
            patterns: vec![],
        };
        let mut zones = HashMap::new();
        let mut schedules = HashMap::new();
        for &slot in &inv.visible {
            let row = &inv.entry(slot).row;
            let ns = row.namespace.as_deref().unwrap_or_default();
            let spec = inv.schedules.get(&format!("{ns}/{}", row.name));
            if row.status == "Suspended" || spec.is_some_and(|s| s.suspended) {
                continue;
            }
            let job = week.jobs.len();
            week.jobs.push(Job {
                namespace: ns.into(),
                name: row.name.clone(),
            });
            let schedule = spec.map_or("", |s| s.schedule.as_ref());
            let tz = spec.and_then(|s| s.zone.as_deref());
            let id = tz.unwrap_or("UTC");
            let pattern = schedules.entry((id, schedule)).or_insert_with(|| {
                let rule = Rule::parse(schedule)?;
                let zone = (*zones.entry(id).or_insert_with(|| {
                    let data = timeline::split(&week.hours, &timeline::zone(id)?)?;
                    week.zones.push(data);
                    Some(week.zones.len() - 1)
                }))?;
                week.patterns.push(Pattern {
                    rule,
                    zone,
                    members: Vec::new(),
                });
                Some(week.patterns.len() - 1)
            });
            if let Some(idx) = *pattern {
                week.patterns[idx].members.push(job);
                if tz.is_none() {
                    week.warnings.push((job, Warning::AssumeUtc));
                }
            } else {
                week.incomplete = true;
                week.warnings.push((job, Warning::Invalid));
            }
        }
        for p in &week.patterns {
            let mut count = 0;
            for (hour, parts) in week.hours.iter_mut().zip(&week.zones[p.zone]) {
                let hits = p.rule.hits(parts).count_ones() as usize;
                if hits == 0 {
                    continue;
                }
                if p.rule.cadence > 0 {
                    hour.frequent += p.members.len();
                    count += hits;
                } else {
                    hour.individual += hits * p.members.len();
                }
            }
            if count != 0 {
                week.frequent.extend(p.members.iter().map(|&job| Frequent {
                    job,
                    count,
                    cadence: p.rule.cadence,
                }));
            }
        }
        week.frequent.sort_unstable_by_key(|j| j.job);
        Some(week)
    }
    pub fn patterns(&self) -> usize {
        self.patterns.len()
    }
    pub fn timestamp(&self, at: i64) -> String {
        timeline::display(&self.local, at).unwrap_or_default()
    }
    pub fn details(&self, index: usize) -> Details {
        let mut result = Details::default();
        let Some(hour) = self.hours.get(index) else {
            return result;
        };
        let mut masks = vec![0u64; self.jobs.len()];
        for p in &self.patterns {
            let mask = p.rule.hits(&self.zones[p.zone][index]);
            if mask == 0 {
                continue;
            }
            let count = mask.count_ones() as usize;
            result.total += count * p.members.len();
            result.jobs += p.members.len();
            for &job in &p.members {
                if p.rule.cadence > 0 {
                    result.frequent.push(Frequent {
                        job,
                        count,
                        cadence: p.rule.cadence,
                    });
                } else {
                    masks[job] = mask;
                }
            }
        }
        result.frequent.sort_unstable_by_key(|j| j.job);
        if hour.individual > 0 {
            // Preserve list order within each minute without sorting starts.
            result.starts.reserve_exact(hour.individual);
            for minute in 0..(hour.end - hour.start) / 60 {
                for (job, &mask) in masks.iter().enumerate() {
                    if mask & (1 << minute) != 0 {
                        result.starts.push(Start {
                            job,
                            at: hour.start + minute * 60,
                        });
                    }
                }
            }
        }
        result
    }
}

#[derive(PartialEq)]
pub struct Revision(u64, u64, String, Option<kubecmdr_model::WorkloadStatus>);
impl Inventory {
    pub fn calendar_revision(&self) -> Revision {
        Revision(
            self.generation,
            self.schedule_revision,
            self.query.clone(),
            self.status_filter,
        )
    }
}
pub struct GridRow {
    pub hour: u8,
    pub cells: [Option<usize>; 7],
    pub repeated: bool,
}
impl Week {
    pub fn grid(&self) -> Vec<GridRow> {
        let mut result = Vec::new();
        for hour in 0..24 {
            let mut days: [_; 7] = std::array::from_fn(|d| {
                self.days[d]
                    .hours
                    .iter()
                    .copied()
                    .filter(|&i| self.hours[i].hour == hour)
            });
            let mut repeated = false;
            loop {
                let cells = std::array::from_fn(|i| days[i].next());
                if repeated && cells.iter().all(Option::is_none) {
                    break;
                }
                result.push(GridRow {
                    hour,
                    cells,
                    repeated,
                });
                repeated = true;
            }
        }
        result
    }
}

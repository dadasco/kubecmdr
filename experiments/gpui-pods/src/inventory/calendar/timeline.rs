use super::{Day, Hour};
use chrono::{DateTime, Datelike, Days, NaiveDate, Timelike, Utc};
use jiff::{Timestamp, tz::TimeZone};

/// Use the same embedded database on all platforms. A resource's zone
/// is an IANA identifier and is never passed to a filesystem lookup.
pub(super) fn zone(name: &str) -> Option<TimeZone> {
    let (id, bytes) = jiff_tzdb::get(name)?;
    TimeZone::tzif(id, bytes).ok()
}
fn offset(tz: &TimeZone, at: i64) -> Option<i32> {
    Some(tz.to_offset(Timestamp::from_second(at).ok()?).seconds())
}
fn wall(at: i64, offset: i32) -> Option<DateTime<Utc>> {
    DateTime::from_timestamp(at.checked_add(offset.into())?, 0)
}
fn suffix(seconds: i32) -> String {
    let sign = if seconds < 0 { '-' } else { '+' };
    let minutes = seconds.unsigned_abs() / 60;
    format!("GMT{sign}{:02}:{:02}", minutes / 60, minutes % 60)
}
pub(super) fn display(tz: &TimeZone, at: i64) -> Option<String> {
    let delta = offset(tz, at)?;
    Some(format!(
        "{} {}",
        wall(at, delta)?.format("%Y-%m-%d %H:%M:%S"),
        suffix(delta)
    ))
}
pub fn monday(now: i64, zone_name: &str) -> Option<NaiveDate> {
    let tz = zone(zone_name)?;
    let day = wall(now, offset(&tz, now)?)?.date_naive();
    day.checked_sub_days(Days::new(day.weekday().num_days_from_monday().into()))
}

/// Walk UTC instants to skip gaps and distinguish repeated hours. Start
/// a new slot when an offset changes, including half-hour transitions.
pub(super) fn layout(date: NaiveDate, tz: &TimeZone) -> Option<(Vec<Day>, Vec<Hour>)> {
    let mut days = (0..7)
        .map(|d| {
            Some(Day {
                date: date.checked_add_days(Days::new(d))?,
                hours: Vec::new(),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let mut hours: Vec<Hour> = Vec::new();
    let start = date.and_hms_opt(0, 0, 0)?.and_utc().timestamp();
    let mut last = None;
    for at in (start - 86400..start + 8 * 86400).step_by(60) {
        let delta = offset(tz, at)?;
        let local = wall(at, delta)?;
        let d = (local.date_naive() - date).num_days();
        if !(0..7).contains(&d) {
            continue;
        }
        let hour = local.hour() as u8;
        let key = (d, hour, delta);
        if last != Some(key) {
            days[d as usize].hours.push(hours.len());
            hours.push(Hour {
                start: at,
                end: at + 60,
                hour,
                label: local.format("%H:%M").to_string(),
                individual: 0,
                frequent: 0,
            });
            last = Some(key);
        } else {
            hours.last_mut()?.end = at + 60;
        }
    }
    for day in &days {
        for &idx in &day.hours {
            if day
                .hours
                .iter()
                .any(|&other| other != idx && hours[idx].hour == hours[other].hour)
            {
                let h = &mut hours[idx];
                h.label.push(' ');
                h.label.push_str(&suffix(offset(tz, h.start)?));
            }
        }
    }
    Some((days, hours))
}

pub(super) struct Part {
    pub month: u8,
    pub day: u8,
    pub weekday: u8,
    pub hour: u8,
    pub minute: u8,
    pub offset: u8,
    pub len: u8,
}
/// Build the local calendar fields once per zone. In the common case of
/// a whole-hour offset, one part describes all 60 minutes of an hour.
pub(super) fn split(hours: &[Hour], tz: &TimeZone) -> Option<Vec<Vec<Part>>> {
    hours
        .iter()
        .map(|slot| {
            let mut at = slot.start;
            let mut parts = Vec::with_capacity(1);
            while at < slot.end {
                let delta = offset(tz, at)?;
                let local = wall(at, delta)?;
                let mut end = slot.end.min(at + 60 * (60 - i64::from(local.minute())));
                if offset(tz, end - 60)? != delta {
                    end = at + 60;
                    while end < slot.end && offset(tz, end)? == delta {
                        end += 60;
                    }
                }
                parts.push(Part {
                    month: local.month() as u8,
                    day: local.day() as u8,
                    weekday: local.weekday().num_days_from_sunday() as u8,
                    hour: local.hour() as u8,
                    minute: local.minute() as u8,
                    offset: ((at - slot.start) / 60) as u8,
                    len: ((end - at) / 60) as u8,
                });
                at = end;
            }
            Some(parts)
        })
        .collect()
}

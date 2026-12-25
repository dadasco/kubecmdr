//! Five cron fields with the day-of-month/day-of-week wildcard semantics
//! used by the React calendar. All field values fit in a 64-bit bitset.
use super::timeline::Part;

struct Field {
    bits: u64,
    wildcard: bool,
}
impl Field {
    fn has(&self, n: u8) -> bool {
        self.bits & (1 << n) != 0
    }
}
fn field(source: &str, min: u8, max: u8, names: &[&str]) -> Option<Field> {
    let number = |s: &str| {
        let n = if s.bytes().all(|c| c.is_ascii_digit()) {
            s.parse::<u8>().ok()?
        } else {
            names.iter().position(|name| name.eq_ignore_ascii_case(s))? as u8 + min
        };
        (min..=max).contains(&n).then_some(n)
    };
    let mut result = Field {
        bits: 0,
        wildcard: false,
    };
    for term in source.split(',') {
        let (range, step, stepped) = if let Some((range, raw)) = term.split_once('/') {
            if !raw.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let step = raw.parse::<u64>().ok()?;
            if step == 0 || step > 9_007_199_254_740_991 {
                return None;
            }
            (range, step, true)
        } else {
            (term, 1, false)
        };
        let (start, end) = if matches!(range, "*" | "?") {
            result.wildcard |= step == 1;
            (min, max)
        } else if let Some((a, b)) = range.split_once('-') {
            (number(a)?, number(b)?)
        } else {
            let n = number(range)?;
            (n, if stepped { max } else { n })
        };
        if start > end {
            return None;
        }
        for n in (start..=end).step_by(step.min(64) as usize) {
            result.bits |= 1 << n;
        }
    }
    Some(result)
}

pub(super) struct Rule {
    minute: Field,
    hour: Field,
    month_day: Field,
    month: Field,
    week_day: Field,
    pub cadence: u8,
}
impl Rule {
    pub fn parse(raw: &str) -> Option<Self> {
        let s = match raw.trim() {
            "@yearly" | "@annually" => "0 0 1 1 *",
            "@monthly" => "0 0 1 * *",
            "@weekly" => "0 0 * * 0",
            "@daily" | "@midnight" => "0 0 * * *",
            "@hourly" => "0 * * * *",
            s => s,
        };
        let mut f = s.split_whitespace();
        let minute = field(f.next()?, 0, 59, &[])?;
        let hour = field(f.next()?, 0, 23, &[])?;
        let month_day = field(f.next()?, 1, 31, &[])?;
        let month = field(
            f.next()?,
            1,
            12,
            &[
                "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
            ],
        )?;
        let week_day = field(
            f.next()?,
            0,
            6,
            &["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"],
        )?;
        if f.next().is_some() {
            return None;
        }
        let n = minute.bits.count_ones() as u8;
        let step = 60 / n;
        let cadence = if 60 % n == 0
            && step <= 15
            && (0..60).all(|m| !minute.has(m) || minute.has((m + step) % 60))
        {
            step
        } else {
            0
        };
        Some(Self {
            minute,
            hour,
            month_day,
            month,
            week_day,
            cadence,
        })
    }
    /// Bit zero is the first real minute of this displayed hour. A slot
    /// can span several wall-clock hours in the schedule's own zone.
    pub fn hits(&self, parts: &[Part]) -> u64 {
        let mut result = 0;
        for p in parts {
            if !self.month.has(p.month) || !self.hour.has(p.hour) {
                continue;
            }
            let a = self.month_day.has(p.day);
            let b = self.week_day.has(p.weekday);
            if if self.month_day.wildcard || self.week_day.wildcard {
                a && b
            } else {
                a || b
            } {
                result |= ((self.minute.bits >> p.minute) & ((1u64 << p.len) - 1)) << p.offset;
            }
        }
        result
    }
}

//! Track when the text in the visible Age cells next changes. The usage
//! expiry timer can then skip notifying GPUI on an otherwise idle tick.
use super::Entry;

fn unit(seconds: u64) -> (u64, &'static str) {
    match seconds {
        0..60 => (1, "s"),
        60..3600 => (60, "m"),
        3600..86400 => (3600, "h"),
        _ => (86400, "d"),
    }
}

pub fn age_label(seconds: u64) -> String {
    let (step, suffix) = unit(seconds);
    format!("{}{suffix}", seconds / step)
}

#[derive(Default)]
pub struct AgeClock {
    rendered_at: i64,
    next: Option<i64>,
}
impl AgeClock {
    pub fn new(now_seconds: i64) -> Self {
        Self {
            rendered_at: now_seconds,
            next: None,
        }
    }
    pub fn label(&mut self, entry: &Entry) -> Option<String> {
        let seconds = entry.age_at(self.rendered_at)?;
        let (step, _) = unit(seconds);
        // Future creation times remain at 0s until a second after creation.
        let base = self.rendered_at.max(entry.created?.div_euclid(1000));
        let next = base.saturating_add((step - seconds % step) as i64);
        self.next = Some(self.next.map_or(next, |t| t.min(next)));
        Some(age_label(seconds))
    }
    pub fn due(&self, now_seconds: i64) -> bool {
        self.next
            .is_some_and(|t| now_seconds >= t || now_seconds < self.rendered_at)
    }
}

//! Times are seconds relative to the fixture clock at launch.
use crate::inventory::Row;
pub struct Sample<'a> {
    pub uid: &'a str,
    pub namespace: &'a str,
    pub name: &'a str,
    pub generation: u64,
    pub time: i64,
    pub containers: Vec<(&'a str, u32, u32)>,
}
impl<'a> Sample<'a> {
    pub fn fixture(row: &'a Row, generation: u64, epoch: u32) -> Option<Self> {
        let i = row.uid.strip_prefix("fixture-")?.parse::<u64>().ok()?;
        if i % 23 == 7 {
            return None;
        }
        let running = row.pod.as_ref()?.containers.iter().filter(|c| c.running);
        let n = running.clone().count() as u32;
        if n == 0 {
            return None;
        }
        let cpu = ((i.wrapping_mul(37).wrapping_add(epoch as u64 * 7)) % 325) as u32;
        let memory = 48 + ((i.wrapping_mul(91).wrapping_add(epoch as u64 * 13)) % 684) as u32;
        let containers = running
            .enumerate()
            .map(|(index, c)| {
                let share = |v: u32| v / n + u32::from((index as u32) < v % n);
                (c.name.as_str(), share(cpu), share(memory))
            })
            .collect();
        Some(Self {
            uid: &row.uid,
            namespace: row.namespace.as_deref()?,
            name: &row.name,
            generation,
            time: epoch as i64 * 15,
            containers,
        })
    }
    pub fn usage(&self, row: &Row, generation: u64, now: i64) -> (Option<u32>, Option<u32>) {
        let missing = (None, None);
        if self.generation != generation
            || self.uid != row.uid
            || Some(self.namespace) != row.namespace.as_deref()
            || self.name != row.name
            || self.time < now - 120
            || self.time > now + 60
            || row.age_seconds.is_none_or(|age| self.time < -(age as i64))
        {
            return missing;
        }
        let Some(pod) = &row.pod else { return missing };
        let mut totals = (Some(0u32), Some(0u32));
        let mut found = false;
        for c in pod.containers.iter().filter(|c| c.running) {
            let Some(&(_, cpu, mem)) = self.containers.iter().find(|r| r.0 == c.name) else {
                return missing;
            };
            totals.0 = totals.0.and_then(|v| v.checked_add(cpu));
            totals.1 = totals.1.and_then(|v| v.checked_add(mem));
            found = true;
        }
        if found { totals } else { missing }
    }
}

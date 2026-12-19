//! Both dashboards use fixed one-hour windows for Cloud Monitoring. Live
//! readings keep a rolling hour with an extra cap for manual refreshes.
use crate::inventory::usage::add;
use std::collections::VecDeque;

#[derive(Clone, Copy)]
pub struct Point<const N: usize> {
    pub checked: i64,
    pub values: [Option<f64>; N],
}
#[cfg(all(feature = "live", not(target_family = "wasm")))]
pub use kubecmdr_core::HistoryPoint;
#[cfg(not(all(feature = "live", not(target_family = "wasm"))))]
#[derive(serde::Deserialize)]
pub struct HistoryPoint {
    pub timestamp: i64,
    pub cpu: Option<f64>,
    pub memory: Option<f64>,
    pub ready: Option<u32>,
}
#[derive(serde::Deserialize)]
pub struct CloudHistory {
    pub end: i64,
    pub partial: bool,
    pub points: Vec<HistoryPoint>,
}

#[derive(Default)]
pub struct Series<const N: usize> {
    pub window_end: Option<i64>,
    pub history: VecDeque<Point<N>>,
}
impl Series<2> {
    pub fn pod(data: CloudHistory) -> Option<Self> {
        Self::from_history(data, |p| {
            [
                add(Some(0.), p.cpu.map(|v| v * 1000.)),
                add(Some(0.), p.memory.map(|v| v * 1024.)),
            ]
        })
    }
}
impl Series<3> {
    pub fn cluster(data: CloudHistory) -> Option<Self> {
        Self::from_history(data, |p| {
            [
                p.ready.map(f64::from),
                add(Some(0.), p.cpu),
                add(Some(0.), p.memory),
            ]
        })
    }
}
impl<const N: usize> Series<N> {
    fn from_history(
        data: CloudHistory,
        project: fn(HistoryPoint) -> [Option<f64>; N],
    ) -> Option<Self> {
        let end = data.end;
        let start = end.checked_sub(3_600_000)?;
        let mut history = VecDeque::new();
        for p in data.points {
            if p.timestamp <= start || p.timestamp > end {
                continue;
            }
            // The engine delivers one minute bucket per point, in time order.
            if history
                .back()
                .is_some_and(|last: &Point<N>| p.timestamp.saturating_sub(last.checked) < 60000)
            {
                return None;
            }
            history.push_back(Point {
                checked: p.timestamp,
                values: project(p),
            })
        }
        history
            .iter()
            .any(|point| point.values.iter().any(Option::is_some))
            .then_some(Self {
                window_end: Some(end),
                history,
            })
    }
    pub fn most_recent(&self, index: usize) -> Option<Point<N>> {
        self.history
            .iter()
            .rev()
            .find(|p| p.values[index].is_some())
            .copied()
    }
    pub fn latest(&self) -> Point<N> {
        self.history.back().copied().unwrap_or(Point {
            checked: 0,
            values: [None; N],
        })
    }
    pub fn append(&mut self, now: i64, values: [Option<f64>; N]) {
        self.history
            .retain(|p| p.checked >= now.saturating_sub(3_600_000) && p.checked < now);
        if self.history.len() >= 240 {
            self.history.pop_front();
        }
        self.history.push_back(Point {
            checked: now,
            values,
        });
    }
    fn range(&self) -> Option<(i64, i64)> {
        if let Some(end) = self.window_end {
            return Some((end - 3_600_000, end));
        }
        let end = self.history.back()?.checked;
        Some((self.history.front()?.checked.min(end - 30000), end))
    }
    pub fn nearest(&self, fraction: f32) -> Option<Point<N>> {
        let (start, end) = self.range()?;
        let cursor = start + ((end - start) as f32 * fraction.clamp(0., 1.)) as i64;
        self.history
            .iter()
            .min_by_key(|point| point.checked.abs_diff(cursor))
            .copied()
    }
    pub fn position(&self, at: i64) -> f32 {
        let Some((start, end)) = self.range() else {
            return 0.;
        };
        (at - start) as f32 / (end - start) as f32
    }
    /// Normalized chart points. Never draw across an unavailable or missed sample.
    pub fn segments(&self, index: usize) -> Vec<Vec<(f32, f32)>> {
        let mut segments: Vec<Vec<_>> = vec![];
        let Some((start, end)) = self.range() else {
            return segments;
        };

        let max = self
            .history
            .iter()
            .filter_map(|p| p.values[index])
            .fold(0.0, f64::max);
        let mut previous: Option<i64> = None;
        for p in &self.history {
            let Some(v) = p.values[index] else {
                previous = None;
                continue;
            };
            if previous.is_none_or(|t| p.checked - t > 65000) {
                segments.push(vec![])
            }
            let x = (p.checked - start) as f32 / (end - start) as f32;
            let y = if max > 0. { (v / max) as f32 } else { 0. };
            segments.last_mut().unwrap().push((x, y));
            previous = Some(p.checked);
        }
        segments
    }
}

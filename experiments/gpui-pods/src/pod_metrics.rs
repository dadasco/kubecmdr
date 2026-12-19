//! For the selected Pod only. The latest sample holds per-container values.
//! Historical points keep two totals for at most one hour and 240 checks.
use crate::inventory::usage::{ContainerUsage, add, time};
use std::collections::VecDeque;

#[derive(serde::Deserialize)]
pub struct Reading {
    pub timestamp: Option<String>,
    pub containers: Vec<ContainerUsage>,
    pub partial: bool,
}
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Problem {
    Unavailable,
    Missing,
    Partial,
    Empty,
    Stale,
    Time,
}
impl Problem {
    pub fn message(self) -> &'static str {
        match self {
            Self::Unavailable => "Pod metrics unavailable. Check access to the Metrics API.",
            Self::Missing => "Some usage values are missing.",
            Self::Partial => "Some running containers are missing. Pod totals are unavailable.",
            Self::Empty => "No container samples returned.",
            Self::Stale => "This sample is older than 2 minutes.",
            Self::Time => "No valid sample time available.",
        }
    }
}
#[derive(Default, Clone, Copy)]
pub struct Point {
    pub checked: i64,
    pub values: [Option<f64>; 2],
}
#[derive(Default)]
pub struct Metrics {
    pub history: VecDeque<Point>,
    pub sampled: Option<i64>,
    pub containers: Vec<ContainerUsage>,
    pub problem: Option<Problem>,
}
pub fn scaled(c: &ContainerUsage) -> [Option<f64>; 2] {
    [
        add(Some(0.), c.cpu.map(|v| v * 1000.)),
        add(Some(0.), c.memory.map(|v| v * 1024.)),
    ]
}
impl Metrics {
    pub fn latest(&self) -> Point {
        self.history.back().copied().unwrap_or_default()
    }
    fn accept(&mut self, reading: Option<Reading>, now: i64) -> Result<[Option<f64>; 2], Problem> {
        self.sampled = None;
        self.containers.clear();
        let data = reading.ok_or(Problem::Unavailable)?;
        self.containers = data.containers;
        let sampled = data
            .timestamp
            .as_deref()
            .and_then(time)
            .filter(|at| *at <= now + 60_000)
            .ok_or(Problem::Time)?;
        self.sampled = Some(sampled);
        if sampled < now - 120_000 {
            return Err(Problem::Stale);
        }
        if data.partial {
            return Err(Problem::Partial);
        }
        if self.containers.is_empty() {
            return Err(Problem::Empty);
        }
        let mut totals = [Some(0.); 2];
        for c in &self.containers {
            for (sum, value) in totals.iter_mut().zip(scaled(c)) {
                *sum = add(*sum, value)
            }
        }
        Ok(totals)
    }
    pub fn finish(&mut self, reading: Option<Reading>, now: i64) {
        let result = self.accept(reading, now);
        self.problem = match result {
            Err(e) => Some(e),
            Ok(values) if values.contains(&None) => Some(Problem::Missing),
            _ => None,
        };
        self.history
            .retain(|p| p.checked >= now - 3_600_000 && p.checked < now);
        if self.history.len() >= 240 {
            self.history.pop_front();
        }
        self.history.push_back(Point {
            checked: now,
            values: result.unwrap_or_default(),
        });
    }
    fn range(&self) -> Option<(i64, i64)> {
        let end = self.history.back()?.checked;
        Some((self.history.front()?.checked.min(end - 30000), end))
    }
    pub fn nearest(&self, fraction: f32) -> Option<Point> {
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
        let Some(first) = self.history.front() else {
            return segments;
        };
        let end = self.latest().checked;
        let start = first.checked.min(end - 30000);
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

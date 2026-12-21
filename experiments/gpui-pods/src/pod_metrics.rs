//! For the selected Pod only. The latest sample holds per-container values.
//! Historical points keep two totals for at most one hour and 240 checks.
use crate::inventory::usage::{ContainerUsage, add, time};
use crate::trends::Series;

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
#[derive(Default)]
pub struct Metrics {
    pub trend: Series<2>,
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
        self.trend.append(now, result.unwrap_or_default());
    }
}

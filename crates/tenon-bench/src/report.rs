//! What one run measured, and the tables and JSON made of many runs.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::measure::median;

/// The measurements of one run of one engine in one scenario (a child process).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RunResult {
    pub engine: String,
    pub scenario: String,
    /// `cold` or `warm` page cache when the engine opened the repository.
    pub cache: String,
    /// Metric name to value; the name ends in its unit (`_ms`, `_mb`, `_bytes`, ...).
    pub metrics: BTreeMap<String, f64>,
    pub checks: Vec<Check>,
}

impl RunResult {
    pub fn set(&mut self, name: &str, value: f64) {
        self.metrics.insert(name.to_owned(), value);
    }
}

/// A correctness check and what it found.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Check {
    pub name: String,
    pub passed: bool,
    pub detail: String,
}

/// The runs of one engine in one scenario and cache state, summed up.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Summary {
    pub repo: String,
    pub scenario: String,
    pub engine: String,
    pub cache: String,
    pub runs: usize,
    pub metrics: BTreeMap<String, Stat>,
    pub checks: Vec<Check>,
}

/// Median, minimum and maximum of a metric over the runs, with every sample.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Stat {
    pub median: f64,
    pub min: f64,
    pub max: f64,
    pub samples: Vec<f64>,
}

/// Sums up `runs` (of one repository) by scenario, engine and cache state, in the order
/// they first appear.
pub fn summarize(repo: &str, runs: &[RunResult]) -> Vec<Summary> {
    let mut out: Vec<Summary> = Vec::new();
    for run in runs {
        let found = out
            .iter_mut()
            .find(|s| s.scenario == run.scenario && s.engine == run.engine && s.cache == run.cache);
        let summary = match found {
            Some(summary) => summary,
            None => {
                out.push(Summary {
                    repo: repo.to_owned(),
                    scenario: run.scenario.clone(),
                    engine: run.engine.clone(),
                    cache: run.cache.clone(),
                    runs: 0,
                    metrics: BTreeMap::new(),
                    checks: Vec::new(),
                });
                let last = out.len() - 1;
                &mut out[last]
            }
        };
        summary.runs += 1;
        for (name, value) in &run.metrics {
            summary
                .metrics
                .entry(name.clone())
                .or_insert_with(|| Stat {
                    median: 0.0,
                    min: f64::INFINITY,
                    max: f64::NEG_INFINITY,
                    samples: Vec::new(),
                })
                .samples
                .push(*value);
        }
        summary.checks.extend(run.checks.iter().cloned());
    }
    for summary in &mut out {
        for stat in summary.metrics.values_mut() {
            stat.median = median(&stat.samples).unwrap_or_default();
            stat.min = stat.samples.iter().copied().fold(f64::INFINITY, f64::min);
            stat.max = stat
                .samples
                .iter()
                .copied()
                .fold(f64::NEG_INFINITY, f64::max);
        }
    }
    out
}

/// A readable table per scenario: engine, cache, metric, median (min to max, runs).
pub fn table(summaries: &[Summary], descriptions: &dyn Fn(&str) -> &'static str) -> String {
    let mut text = String::new();
    let mut last: Option<(&str, &str)> = None;
    for summary in summaries {
        let header = (summary.repo.as_str(), summary.scenario.as_str());
        if last != Some(header) {
            let _ = writeln!(
                text,
                "\n== {} / {}: {}",
                summary.repo,
                summary.scenario,
                descriptions(&summary.scenario)
            );
            let _ = writeln!(
                text,
                "{:<16} {:<5} {:<28} {:>14}  min .. max (runs)",
                "engine", "cache", "metric", "median"
            );
            last = Some(header);
        }
        for (name, stat) in &summary.metrics {
            let _ = writeln!(
                text,
                "{:<16} {:<5} {:<28} {:>14}  {} .. {} ({})",
                summary.engine,
                summary.cache,
                name,
                number(stat.median),
                number(stat.min),
                number(stat.max),
                stat.samples.len()
            );
        }
        for check in &summary.checks {
            let _ = writeln!(
                text,
                "{:<16} {:<5} check {:<22} {}: {}",
                summary.engine,
                summary.cache,
                check.name,
                if check.passed { "PASS" } else { "FAIL" },
                check.detail
            );
        }
    }
    text
}

fn number(value: f64) -> String {
    if value.abs() >= 100.0 || value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.2}")
    }
}

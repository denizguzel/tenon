//! The engines the benchmark knows, by name.

use std::path::Path;

use tenon_model::{Error, LogQuery, Result};

use crate::GraphEngine;
use crate::baseline::{Baseline, Transport};

/// Every engine name `--engine` accepts.
pub const NAMES: &[&str] = &["baseline", "baseline-agent", "new"];

/// Opens engine `name` on `repo`.
pub fn open(name: &str, repo: &Path, query: &LogQuery) -> Result<Box<dyn GraphEngine>> {
    match name {
        "baseline" => Ok(Box::new(Baseline::open_with(
            repo,
            query,
            Transport::Local,
        )?)),
        "baseline-agent" => Ok(Box::new(Baseline::open_with(
            repo,
            query,
            Transport::Agent,
        )?)),
        "new" => open_new(repo, query),
        other => Err(Error::internal(format!(
            "unknown engine {other}; known: {}",
            NAMES.join(", ")
        ))),
    }
}

/// The new engine (`tenon-graph`).
fn open_new(repo: &Path, query: &LogQuery) -> Result<Box<dyn GraphEngine>> {
    Ok(Box::new(crate::new_engine::NewEngine::open(repo, query)?))
}

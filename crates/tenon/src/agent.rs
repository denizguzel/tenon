//! Which agent to run inside WSL distributions.

use tenon_backend::{AgentLauncher, RemoteBackend, WslLauncher};
use tenon_model::{Error, ErrorKind, Result};

include!(concat!(env!("OUT_DIR"), "/bundled_agent.rs"));

/// `TENON_WSL_AGENT` (a Linux path) wins, which is handy during development; otherwise the
/// agent embedded at build time.
pub(crate) fn launcher() -> Box<dyn AgentLauncher> {
    if let Ok(path) = std::env::var("TENON_WSL_AGENT") {
        return Box::new(WslLauncher::Path(path));
    }
    match bundled_agent() {
        Some(agent) => Box::new(WslLauncher::Bundled(agent)),
        None => Box::new(NoAgent),
    }
}

/// Used when this build carries no agent; explains how to get one.
#[derive(Debug)]
struct NoAgent;

impl AgentLauncher for NoAgent {
    fn launch(&self, distro: &str) -> Result<RemoteBackend> {
        Err(Error::new(
            ErrorKind::AgentStartFailed {
                distro: distro.into(),
            },
            "this build has no embedded agent: build with scripts/build-windows.sh, \
             or set TENON_WSL_AGENT to the agent's Linux path",
        ))
    }
}

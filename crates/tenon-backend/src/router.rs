use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tenon_model::Result;

use crate::location::{Location, locate};
use crate::{Backend, LocalBackend, RemoteBackend};

/// Starts the agent for a WSL distribution.
pub trait AgentLauncher: Send + Sync + std::fmt::Debug {
    fn launch(&self, distro: &str) -> Result<RemoteBackend>;
}

/// Which backend serves a path, and the path in that backend's syntax.
#[derive(Debug, Clone)]
pub struct Resolved {
    pub backend: Arc<dyn Backend>,
    /// The path to pass to [`Backend::open_repo`].
    pub path: String,
    /// The WSL distribution, if the path is inside one.
    pub distro: Option<String>,
}

/// Picks the backend for every path: the local one, or the agent of the WSL distribution
/// the path points into. Agents start on first use and restart if they have exited.
#[derive(Debug)]
pub struct Router {
    local: Arc<LocalBackend>,
    launcher: Box<dyn AgentLauncher>,
    agents: Mutex<HashMap<String, Arc<RemoteBackend>>>,
}

impl Router {
    pub fn new(local: LocalBackend, launcher: impl AgentLauncher + 'static) -> Self {
        Self::with_boxed_launcher(local, Box::new(launcher))
    }

    pub fn with_boxed_launcher(local: LocalBackend, launcher: Box<dyn AgentLauncher>) -> Self {
        Self {
            local: Arc::new(local),
            launcher,
            agents: Mutex::default(),
        }
    }

    /// May block while an agent starts (and, the first time, installs).
    pub fn resolve(&self, path: &str) -> Result<Resolved> {
        match locate(path) {
            Location::Local(path) => Ok(Resolved {
                backend: self.local.clone(),
                path,
                distro: None,
            }),
            Location::Wsl { distro, path } => {
                let backend = self.agent(&distro)?;
                Ok(Resolved {
                    backend,
                    path,
                    distro: Some(distro),
                })
            }
        }
    }

    /// The backend for Windows (`None`) or for a WSL distribution, for calls that belong
    /// to no repository such as [`Backend::global_config`].
    pub fn environment(&self, distro: Option<&str>) -> Result<Arc<dyn Backend>> {
        Ok(match distro {
            None => self.local.clone(),
            Some(distro) => self.agent(distro)?,
        })
    }

    fn agent(&self, distro: &str) -> Result<Arc<RemoteBackend>> {
        // Held while launching so that concurrent requests start only one agent.
        let mut agents = self
            .agents
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(agent) = agents.get(distro).filter(|agent| agent.is_connected()) {
            return Ok(Arc::clone(agent));
        }
        let agent = Arc::new(self.launcher.launch(distro)?);
        agents.insert(distro.to_owned(), Arc::clone(&agent));
        Ok(agent)
    }
}

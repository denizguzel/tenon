use serde::{Deserialize, Serialize};

/// Identifies an open repository within one backend. Assigned by the backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RepoId(pub u32);

impl RepoId {
    /// Stands for "no repository" where an operation runs outside one, e.g. a clone's
    /// progress. Backends never assign it.
    pub const NONE: RepoId = RepoId(0);
}

impl std::fmt::Display for RepoId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "repo#{}", self.0)
    }
}

/// What the backend reports after opening a repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoInfo {
    pub id: RepoId,
    /// Worktree root, in the backend's own path syntax (a Linux path for WSL repositories).
    pub workdir: String,
    /// Why changes in this repository will not be noticed automatically; `None` when live
    /// updates work. The repository is usable either way.
    pub watch_error: Option<crate::Error>,
    /// The repository had no commit-graph file, so the backend is writing one in the
    /// background; [`crate::RepoEvent::CommitGraphDone`] follows. Reading the history is
    /// much slower on large repositories until then.
    #[serde(default)]
    pub writing_commit_graph: bool,
}

/// Where `HEAD` points.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Head {
    /// On a branch that has at least one commit. Holds the short branch name.
    Branch(String),
    /// On a branch without commits yet. Holds the short branch name.
    Unborn(String),
    /// Detached at a commit. Holds the full hex object id.
    Detached(String),
}

/// A git config key as git resolves it, and the repository's own setting of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigValue {
    pub key: String,
    /// The value git uses, from any scope.
    pub effective: Option<String>,
    /// The value in the repository's `.git/config`.
    pub local: Option<String>,
}

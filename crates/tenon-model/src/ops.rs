use serde::{Deserialize, Serialize};

use crate::{CommitId, FlowConfig, FlowKind, MergeMode, RepoId};

/// Identifies a running [`Operation`] so it can be cancelled and its progress matched.
/// Chosen by the caller; unique per backend connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct OpId(pub u64);

/// A change to a repository. Runs through the git CLI, so the user's config, hooks,
/// credential helpers and SSH setup apply.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Operation {
    Stage {
        paths: Vec<String>,
    },
    Unstage {
        paths: Vec<String>,
    },
    /// Throws away worktree changes; untracked files are deleted.
    Discard {
        paths: Vec<String>,
    },
    /// Applies a patch (from [`crate::DiffContent::Text`], possibly trimmed to some hunks
    /// or lines) to the index, or reverse-applies it to the index or worktree.
    ApplyPatch {
        patch: String,
        target: PatchTarget,
        reverse: bool,
    },
    Commit {
        message: String,
        amend: bool,
    },
    /// Replaces the message of the `HEAD` commit; staged changes stay staged.
    RewordHead {
        message: String,
    },
    /// Checks out a local branch, or creates a tracking branch for a remote branch
    /// (`origin/x` → `x`), or detaches at a commit.
    Checkout {
        target: String,
    },
    CreateBranch {
        name: String,
        start: Option<String>,
        checkout: bool,
    },
    RenameBranch {
        from: String,
        to: String,
    },
    DeleteBranch {
        name: String,
        force: bool,
    },
    DeleteRemoteBranch {
        remote: String,
        name: String,
    },
    SetUpstream {
        branch: String,
        upstream: Option<String>,
    },
    /// Moves `branch` (not the checked-out one) forward to the remote branch `upstream`
    /// (e.g. `origin/main`); fails unless that is a fast-forward.
    FastForward {
        branch: String,
        upstream: String,
    },
    CreateTag {
        name: String,
        target: Option<String>,
        message: Option<String>,
    },
    DeleteTag {
        name: String,
    },
    PushTag {
        remote: String,
        name: String,
    },
    /// Merges `rev` into the current branch. `message` replaces git's own message for
    /// the merge (or squash) commit; `log` adds the merged commits' summaries to it;
    /// without `commit` the result is left staged (`--no-commit`) to be committed later.
    Merge {
        rev: String,
        mode: MergeMode,
        message: Option<String>,
        log: bool,
        commit: bool,
    },
    Rebase {
        onto: String,
    },
    /// Sets a key in the repository's own config (`.git/config`); `None` removes it.
    SetConfig {
        key: String,
        value: Option<String>,
    },
    /// Resolves the conflict in `path` and marks it resolved (stages it).
    ResolveConflict {
        path: String,
        resolution: ConflictResolution,
    },
    /// Rewrites the commits after `onto` up to `HEAD` as `steps` say, oldest first. Steps
    /// come from `Backend::rebase_commits`, possibly reordered. `onto: None` rewrites from
    /// the root commit on (`git rebase --root`).
    InteractiveRebase {
        onto: Option<CommitId>,
        steps: Vec<RebaseStep>,
    },
    CherryPick {
        id: CommitId,
    },
    Revert {
        id: CommitId,
    },
    Reset {
        target: String,
        mode: ResetMode,
    },
    /// Continues the merge, rebase, cherry-pick or revert in progress.
    Continue,
    /// Aborts the merge, rebase, cherry-pick or revert in progress.
    Abort,
    StashSave {
        message: Option<String>,
        include_untracked: bool,
        /// Only the staged changes (`--staged`, git 2.35 or later).
        staged_only: bool,
        /// Only these files; all changes when empty.
        paths: Vec<String>,
    },
    StashApply {
        index: u32,
        pop: bool,
    },
    StashDrop {
        index: u32,
    },
    Fetch {
        remote: Option<String>,
        prune: bool,
    },
    /// `git pull`; without a remote, from the upstream of the current branch.
    Pull {
        remote: Option<String>,
        /// Only used with `remote`.
        branch: Option<String>,
        rebase: bool,
        /// Stash local changes first and reapply them afterwards.
        autostash: bool,
    },
    /// Pushes `branches` to `remote` in one `git push`; without branches, what git's
    /// `push.default` says (the current branch).
    Push {
        remote: Option<String>,
        branches: Vec<PushBranch>,
        /// Forces every branch; the ones without a `lease` of their own only while the
        /// remote is where the last fetch saw it.
        force_with_lease: bool,
        tags: bool,
    },
    AddRemote {
        name: String,
        url: String,
    },
    RemoveRemote {
        name: String,
    },
    /// Renames the remote (when `new_name` differs) and sets its URL.
    EditRemote {
        name: String,
        new_name: String,
        url: String,
    },
    /// `git submodule update`: checks out the recorded commits of the submodules at
    /// `paths` (all of them when empty), initializing them first if `init` is set.
    SubmoduleUpdate {
        init: bool,
        recursive: bool,
        paths: Vec<String>,
    },
    /// `git submodule add`: clones `url` into `path` (relative to the worktree) and stages
    /// it with its `.gitmodules` entry; `branch` is recorded as the one to follow.
    SubmoduleAdd {
        url: String,
        path: String,
        branch: Option<String>,
    },
    /// `git submodule sync --recursive`: copies the URLs in `.gitmodules` into the
    /// configuration, after they changed there.
    SubmoduleSync,
    /// Deinitializes the submodule at `path` and removes it from the worktree, the index
    /// and `.gitmodules` (`git submodule deinit -f` + `git rm -f`); the removal is staged.
    SubmoduleRemove {
        path: String,
    },
    /// `git worktree add`: checks out `branch` at `path` (backend syntax), creating the
    /// branch from `HEAD` first if `create` is set.
    AddWorktree {
        path: String,
        branch: String,
        create: bool,
    },
    RemoveWorktree {
        path: String,
        force: bool,
    },
    /// `git worktree move`: moves the linked worktree at `path` to `new_path` (both in
    /// backend syntax). git refuses the main worktree and locked ones.
    MoveWorktree {
        path: String,
        new_path: String,
    },
    /// `git worktree lock`: keeps the worktree at `path` from being moved, removed or
    /// pruned, for one on a drive that is not always there.
    LockWorktree {
        path: String,
    },
    /// `git worktree unlock`.
    UnlockWorktree {
        path: String,
    },
    /// `git worktree prune`: forgets the worktrees whose folder is gone.
    PruneWorktrees,
    /// A Git LFS command; needs `git-lfs` where git runs.
    Lfs(LfsCommand),
    /// Writes the git-flow settings and creates the develop branch from main if needed.
    FlowInit {
        config: FlowConfig,
    },
    /// Creates and checks out the git-flow branch `name` (without its prefix).
    FlowStart {
        kind: FlowKind,
        name: String,
    },
    /// Merges the git-flow branch `name` back (see [`FlowKind`]), tags releases and
    /// hotfixes with `tag_message` (the name if `None`), and deletes the branch unless
    /// `keep_branch`. Ends on the develop branch. After a merge conflict is resolved and
    /// committed, finishing again picks up where it stopped.
    FlowFinish {
        kind: FlowKind,
        name: String,
        tag_message: Option<String>,
        keep_branch: bool,
    },
    /// Appends `pattern` to the `.gitignore` at the root, unless it is already there.
    Ignore {
        pattern: String,
    },
    /// `git bisect run`: lets `command`, a shell command line as the user typed it, decide
    /// each step of the bisect in progress (exit code 0 good, 125 skip, 1 to 127 bad).
    /// Ends when git names the first bad commit; the bisect stays on to be read or reset.
    BisectRun {
        command: String,
    },
}

/// One branch of a [`Operation::Push`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushBranch {
    /// The local branch.
    pub local: String,
    /// The branch on the remote it goes to, without the remote's name.
    pub remote_branch: String,
    /// Makes the remote branch the local branch's upstream.
    pub track: bool,
    /// Forces this branch's push, but only while the remote branch is at this commit
    /// (`--force-with-lease=<branch>:<commit>`).
    pub lease: Option<CommitId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PatchTarget {
    Index,
    Worktree,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResetMode {
    Soft,
    Mixed,
    Hard,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LfsCommand {
    /// Installs the LFS hooks and filters for this repository.
    Install,
    /// Stores files matching `pattern` in LFS (adds it to `.gitattributes`).
    Track {
        pattern: String,
    },
    Untrack {
        pattern: String,
    },
    /// Downloads the LFS objects of the current branch.
    Fetch,
    /// Fetch, then check the LFS files out.
    Pull,
    /// Uploads the LFS objects of all local refs to `remote`.
    Push {
        remote: String,
    },
    /// Deletes old local LFS objects.
    Prune,
    /// Locks `path` on the LFS server so others cannot push changes to it.
    Lock {
        path: String,
    },
    /// Releases a lock on `path`; `force` also releases another user's lock.
    Unlock {
        path: String,
        force: bool,
    },
}

/// How to resolve a conflicted file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConflictResolution {
    /// Take our version (`HEAD`'s); deletes the file if we deleted it.
    Ours,
    /// Take their version (the one being merged in); deletes the file if they deleted it.
    Theirs,
    /// Write this text, e.g. merged in the conflict editor.
    Content(String),
}

/// One line of an interactive rebase's todo list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebaseStep {
    pub id: CommitId,
    pub action: RebaseAction,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RebaseAction {
    Pick,
    /// Pick with a new commit message.
    Reword {
        message: String,
    },
    /// Stop after this commit so it can be amended; continue with `Operation::Continue`.
    Edit,
    /// Meld into the previous commit, keeping both messages.
    Squash,
    /// Meld into the previous commit, keeping only the previous message.
    Fixup,
    Drop,
}

/// A question git asks while an operation runs: a user name, password or passphrase, or
/// whether to trust an SSH host key. Answered with [`crate::RepoEvent`]'s backend through
/// `Backend::answer_credential`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CredentialRequest {
    /// Identifies the request when answering it.
    pub id: u64,
    pub repo: RepoId,
    pub op: OpId,
    /// git's or ssh's prompt, e.g. `Password for 'https://user@example.com': `; not
    /// localized.
    pub prompt: String,
    /// The answer should not be shown while typing (passwords, passphrases).
    pub secret: bool,
}

/// Progress of a long operation such as fetch or push, as reported by git.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpProgress {
    pub repo: RepoId,
    pub op: OpId,
    pub step: ProgressStep,
}

/// Where git is: one of the phases it goes through one after another, each from 0 to 100%.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressStep {
    /// git's own phase label, e.g. `Receiving objects`; not localized.
    pub phase: String,
    /// How far this phase is, if known.
    pub percent: Option<u8>,
    /// What went over the network, in the phases that say.
    pub transfer: Option<Transfer>,
}

/// Bytes sent or received so far.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transfer {
    pub bytes: u64,
    /// About how many there will be, if known.
    pub total: Option<u64>,
    pub per_second: Option<u64>,
}

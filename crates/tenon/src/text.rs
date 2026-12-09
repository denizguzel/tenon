//! User-facing text for domain types.
//!
//! The matches are exhaustive on purpose: adding a variant to a model enum fails to compile
//! until it gets a message here (and in every locale).

use tenon_model::{ConflictKind, Error, ErrorKind, FileChange, Head};

use crate::i18n::fl;

/// How many characters of a commit id to show.
const SHORT_ID_LEN: usize = 8;

pub(crate) fn head(head: &Head) -> String {
    match head {
        Head::Branch(branch) => fl!("head-branch", branch = branch.as_str()),
        Head::Unborn(branch) => fl!("head-unborn", branch = branch.as_str()),
        Head::Detached(id) => {
            fl!(
                "head-detached",
                commit = id.get(..SHORT_ID_LEN).unwrap_or(id)
            )
        }
    }
}

pub(crate) fn change(change: &FileChange) -> String {
    match change {
        FileChange::Added => fl!("change-added"),
        FileChange::Modified => fl!("change-modified"),
        FileChange::Deleted => fl!("change-deleted"),
        FileChange::Renamed { from } => fl!("change-renamed", from = from.as_str()),
        FileChange::Copied { from } => fl!("change-copied", from = from.as_str()),
        FileChange::TypeChange => fl!("change-type-changed"),
        FileChange::Untracked => fl!("change-untracked"),
        FileChange::Conflicted(kind) => match kind {
            ConflictKind::BothModified => fl!("change-conflict-both-modified"),
            ConflictKind::BothAdded => fl!("change-conflict-both-added"),
            ConflictKind::BothDeleted => fl!("change-conflict-both-deleted"),
            ConflictKind::AddedByUs => fl!("change-conflict-added-by-us"),
            ConflictKind::AddedByThem => fl!("change-conflict-added-by-them"),
            ConflictKind::DeletedByUs => fl!("change-conflict-deleted-by-us"),
            ConflictKind::DeletedByThem => fl!("change-conflict-deleted-by-them"),
        },
        FileChange::IntentToAdd => fl!("change-intent-to-add"),
    }
}

pub(crate) fn staged_title() -> String {
    fl!("status-staged")
}

pub(crate) fn unstaged_title() -> String {
    fl!("status-unstaged")
}

pub(crate) fn status_summary(changed_files: usize) -> String {
    if changed_files == 0 {
        fl!("status-clean")
    } else {
        fl!("status-summary", count = changed_files)
    }
}

/// The primary message for an error. Show [`Error::detail`] separately, via
/// [`error_details`], for users who want to dig in.
pub(crate) fn error(error: &Error) -> String {
    match &error.kind {
        ErrorKind::NotARepository { path } => fl!("error-not-a-repository", path = path.as_str()),
        ErrorKind::BareRepository { path } => fl!("error-bare-repository", path = path.as_str()),
        ErrorKind::UnknownRepo => fl!("error-unknown-repo"),
        &ErrorKind::WatchLimitReached { limit: Some(limit) } => {
            fl!("error-watch-limit", limit = limit)
        }
        ErrorKind::WatchLimitReached { limit: None } => fl!("error-watch-limit-unknown"),
        &ErrorKind::ProtocolMismatch { ours, theirs } => {
            fl!("error-protocol-mismatch", ours = ours, theirs = theirs)
        }
        ErrorKind::WatchUnavailable => fl!("error-watch-unavailable"),
        ErrorKind::AgentStartFailed { distro } => {
            fl!("error-agent-start-failed", distro = distro.as_str())
        }
        ErrorKind::AgentDisconnected => fl!("error-agent-disconnected"),
        ErrorKind::GitFailed { command, message } => fl!(
            "error-git-failed",
            command = command.as_str(),
            message = message.as_str()
        ),
        ErrorKind::GitNotFound => fl!("error-git-not-found"),
        ErrorKind::Cancelled => fl!("error-cancelled"),
        ErrorKind::NotFound { what } => fl!("error-not-found", what = what.as_str()),
        ErrorKind::Internal => fl!("error-internal"),
    }
}

pub(crate) fn error_details(error: &Error) -> String {
    fl!("error-details", detail = error.detail.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    // The global loader only ever holds the fallback language in tests: nothing calls
    // `i18n::init`, so these strings are English.

    #[test]
    fn heads() {
        assert_eq!(head(&Head::Branch("main".into())), "Branch: main");
        assert_eq!(
            head(&Head::Detached("0123456789abcdef".into())),
            "Detached HEAD: 01234567"
        );
    }

    #[test]
    fn summaries() {
        assert_eq!(status_summary(0), "Nothing to commit, working tree clean");
        assert_eq!(status_summary(1), "1 changed file");
        assert_eq!(status_summary(2), "2 changed files");
    }

    #[test]
    fn errors() {
        let err = Error::new(ErrorKind::WatchLimitReached { limit: Some(8192) }, "x");
        assert!(error(&err).contains("8192"), "{}", error(&err));
        let err = Error::new(ErrorKind::ProtocolMismatch { ours: 2, theirs: 1 }, "x");
        assert!(error(&err).contains("version 1"), "{}", error(&err));
    }
}

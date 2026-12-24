//! What a failed git command's output means. git runs with `LC_ALL=C`, so its messages
//! are the English ones matched here; anything unrecognized stays [`GitFailure::Other`]
//! and the user sees git's own words.

use tenon_model::GitFailure;

/// Reads `output` (stderr, then stdout) of a failed git command.
pub(crate) fn classify(output: &str) -> GitFailure {
    let lower = output.to_ascii_lowercase();
    let has = |needle: &str| lower.contains(needle);
    if has("index.lock': file exists") || (has("unable to create") && has(".lock'")) {
        return GitFailure::Locked;
    }
    if has("you have not concluded your")
        || has("is already in progress")
        || has("there is already a rebase-merge directory")
        || has("there is already a rebase-apply directory")
    {
        return GitFailure::InProgress;
    }
    if has("you need to resolve your current index first") || has("because you have unmerged files")
    {
        return GitFailure::Unresolved;
    }
    if (has("your local changes") && has("would be overwritten"))
        || has("you have unstaged changes")
        || has("your index contains uncommitted changes")
    {
        return GitFailure::LocalChanges {
            files: listed_files(output, "would be overwritten"),
        };
    }
    if has("untracked working tree files would be") {
        return GitFailure::UntrackedFiles {
            files: listed_files(output, "untracked working tree files would be"),
        };
    }
    if has("conflict (") || has("could not apply") || has("after resolving the conflicts") {
        return GitFailure::Conflicts {
            files: conflicted_files(output),
        };
    }
    if has("nothing to commit") || has("nothing added to commit") {
        return GitFailure::NothingToCommit;
    }
    if has("is a merge but no -m option was given") {
        return GitFailure::MergeCommit;
    }
    if has("is not fully merged") {
        return GitFailure::NotFullyMerged {
            branch: quoted_after(output, "branch '").unwrap_or_default(),
        };
    }
    if has("already exists") {
        let name = quoted_after(output, "branch named '")
            .or_else(|| quoted_after(output, "tag '"))
            .unwrap_or_default();
        if !name.is_empty() {
            return GitFailure::AlreadyExists { name };
        }
    }
    if has("has no upstream branch") || has("there is no tracking information") {
        return GitFailure::NoUpstream;
    }
    if has("reconcile divergent branches") || has("not possible to fast-forward") {
        return GitFailure::Diverged;
    }
    if has("(stale info)") || has("(remote ref updated since checkout)") {
        return GitFailure::RemoteMoved;
    }
    if has("updates were rejected") || has("(fetch first)") || has("(non-fast-forward)") {
        return GitFailure::Rejected;
    }
    if has("authentication failed")
        || has("permission denied (publickey")
        || has("could not read username")
        || has("could not read password")
        || has("invalid username or password")
        || has("access denied")
    {
        return GitFailure::Authentication;
    }
    if has("repository not found")
        || has("does not appear to be a git repository")
        || (has("repository '") && has("' not found"))
    {
        return GitFailure::RemoteNotFound;
    }
    if has("could not resolve host")
        || has("connection timed out")
        || has("operation timed out")
        || has("connection refused")
        || has("network is unreachable")
        || has("failed to connect to")
    {
        return GitFailure::Network;
    }
    GitFailure::Other
}

/// The tab-indented file names git lists under the line containing `header`.
fn listed_files(output: &str, header: &str) -> Vec<String> {
    let mut lines = output.lines();
    for line in lines.by_ref() {
        if line.to_ascii_lowercase().contains(header) {
            break;
        }
    }
    lines
        .take_while(|line| line.starts_with('\t'))
        .map(|line| line.trim().to_owned())
        .filter(|line| !line.is_empty())
        .collect()
}

/// The files named in `CONFLICT (...): Merge conflict in <file>` lines.
fn conflicted_files(output: &str) -> Vec<String> {
    let mut files: Vec<String> = output
        .lines()
        .filter(|line| line.starts_with("CONFLICT ("))
        .filter_map(|line| line.split_once("Merge conflict in ").map(|(_, f)| f.trim()))
        .map(str::to_owned)
        .collect();
    files.dedup();
    files
}

/// The text between `prefix` (which ends in a quote) and the next `'`.
fn quoted_after(output: &str, prefix: &str) -> Option<String> {
    let lower = output.to_ascii_lowercase();
    let start = lower.find(&prefix.to_ascii_lowercase())? + prefix.len();
    let rest = output.get(start..)?;
    let end = rest.find('\'')?;
    Some(rest[..end].to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_git_messages() {
        assert_eq!(
            classify(
                "error: your local changes would be overwritten by revert.\n\
                 hint: commit your changes or stash them to proceed.\nfatal: revert failed"
            ),
            GitFailure::LocalChanges { files: vec![] }
        );
        assert_eq!(
            classify(
                "error: Your local changes to the following files would be overwritten by \
                 checkout:\n\ta.txt\n\tdir/b.txt\nPlease commit your changes or stash them \
                 before you switch branches.\nAborting"
            ),
            GitFailure::LocalChanges {
                files: vec!["a.txt".into(), "dir/b.txt".into()]
            }
        );
        assert_eq!(
            classify(
                "error: cannot rebase: You have unstaged changes.\nerror: Please commit or stash them."
            ),
            GitFailure::LocalChanges { files: vec![] }
        );
        assert_eq!(
            classify(
                "error: The following untracked working tree files would be overwritten by \
                 merge:\n\tnew.txt\nPlease move or remove them before you merge.\nAborting"
            ),
            GitFailure::UntrackedFiles {
                files: vec!["new.txt".into()]
            }
        );
        assert_eq!(
            classify(
                "error: could not apply 1234567... change\nhint: after resolving the \
                 conflicts, mark them with\n\nAuto-merging f.txt\n\
                 CONFLICT (content): Merge conflict in f.txt"
            ),
            GitFailure::Conflicts {
                files: vec!["f.txt".into()]
            }
        );
        assert_eq!(
            classify("error: Committing is not possible because you have unmerged files."),
            GitFailure::Unresolved
        );
        assert_eq!(
            classify("fatal: You have not concluded your merge (MERGE_HEAD exists)."),
            GitFailure::InProgress
        );
        assert_eq!(
            classify("On branch main\nnothing to commit, working tree clean"),
            GitFailure::NothingToCommit
        );
        assert_eq!(
            classify(
                " ! [rejected]        main -> main (fetch first)\nerror: failed to push some \
                 refs\nhint: Updates were rejected because the remote contains work"
            ),
            GitFailure::Rejected
        );
        assert_eq!(
            classify("fatal: Need to specify how to reconcile divergent branches."),
            GitFailure::Diverged
        );
        assert_eq!(
            classify(
                " ! [rejected]        main -> main (stale info)\nerror: failed to push some refs"
            ),
            GitFailure::RemoteMoved
        );
        assert_eq!(
            classify("fatal: The current branch topic has no upstream branch."),
            GitFailure::NoUpstream
        );
        assert_eq!(
            classify("git@example.com: Permission denied (publickey).\nfatal: Could not read"),
            GitFailure::Authentication
        );
        assert_eq!(
            classify("remote: Repository not found.\nfatal: repository 'x' not found"),
            GitFailure::RemoteNotFound
        );
        assert_eq!(
            classify("fatal: unable to access 'https://h/': Could not resolve host: h"),
            GitFailure::Network
        );
        assert_eq!(
            classify("fatal: a branch named 'topic' already exists"),
            GitFailure::AlreadyExists {
                name: "topic".into()
            }
        );
        assert_eq!(
            classify("fatal: tag 'v1' already exists"),
            GitFailure::AlreadyExists { name: "v1".into() }
        );
        assert_eq!(
            classify("error: the branch 'topic' is not fully merged.\nhint: ..."),
            GitFailure::NotFullyMerged {
                branch: "topic".into()
            }
        );
        assert_eq!(
            classify("error: commit 123 is a merge but no -m option was given."),
            GitFailure::MergeCommit
        );
        assert_eq!(
            classify(
                "fatal: Unable to create '/r/.git/index.lock': File exists.\n\nAnother git \
                 process seems to be running"
            ),
            GitFailure::Locked
        );
        assert_eq!(classify("fatal: something new"), GitFailure::Other);
    }
}

//! User-facing text for domain types.
//!
//! The matches are exhaustive on purpose: adding a variant to a model enum fails to compile
//! until it gets a message here (and in every locale).

use tenon_model::{
    BisectRunStop, ConflictKind, Error, ErrorKind, FileChange, GitFailure, Head, LfsCommand,
    Operation, ProgressStep, Transfer,
};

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
        ErrorKind::PathNotFound { path } => fl!("error-path-not-found", path = path.as_str()),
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
        ErrorKind::GitFailed {
            command,
            message,
            reason,
        } => git_failure(reason)
            .map(|(_, body)| body)
            .unwrap_or_else(|| {
                fl!(
                    "error-git-failed",
                    command = command.as_str(),
                    message = clean_git_output(command, message)
                )
            }),
        ErrorKind::GitNotFound => {
            crate::i18n::fl_os!(
                "error-git-not-found",
                "error-git-not-found-macos",
                "error-git-not-found-linux"
            )
        }
        ErrorKind::Cancelled => fl!("error-cancelled"),
        ErrorKind::NotFound { what } => fl!("error-not-found", what = what.as_str()),
        ErrorKind::Internal => fl!("error-internal"),
        ErrorKind::BisectRunStopped { reason } => bisect_run_stop(reason).1,
        ErrorKind::Ai { provider, failure } => ai_failure(*provider, failure),
    }
}

/// The title and text for a `git bisect run` that stopped without a result.
fn bisect_run_stop(reason: &BisectRunStop) -> (String, String) {
    match reason {
        BisectRunStop::NotReady => (
            fl!("bisect-run-not-ready-title"),
            fl!("bisect-run-not-ready"),
        ),
        BisectRunStop::OnlySkipped { candidates } => (
            fl!("bisect-run-skipped-title"),
            fl!("bisect-run-skipped", count = candidates.len()),
        ),
        &BisectRunStop::CommandFailed { code } => (
            fl!("bisect-run-failed-title"),
            fl!("bisect-run-failed", code = code),
        ),
    }
}

/// A failed operation as a notification's title and text: what went wrong in a few
/// words, then why and what to do.
#[cfg_attr(not(gui), allow(dead_code))]
pub(crate) fn error_parts(error: &Error) -> (String, String) {
    match &error.kind {
        ErrorKind::GitFailed {
            command,
            message,
            reason,
        } => git_failure(reason).unwrap_or_else(|| {
            (
                fl!("git-failed-title", command = command.as_str()),
                clean_git_output(command, message),
            )
        }),
        ErrorKind::BisectRunStopped { reason } => bisect_run_stop(reason),
        _ => (fl!("operation-failed"), self::error(error)),
    }
}

/// The title and text for a git failure we recognize.
fn git_failure(reason: &GitFailure) -> Option<(String, String)> {
    Some(match reason {
        GitFailure::LocalChanges { files } => (
            fl!("git-failure-local-changes-title"),
            if files.is_empty() {
                fl!("git-failure-local-changes")
            } else {
                fl!("git-failure-local-changes-files", files = file_list(files))
            },
        ),
        GitFailure::UntrackedFiles { files } => (
            fl!("git-failure-untracked-title"),
            if files.is_empty() {
                fl!("git-failure-untracked")
            } else {
                fl!("git-failure-untracked-files", files = file_list(files))
            },
        ),
        GitFailure::Conflicts { files } => (
            fl!("git-failure-conflicts-title"),
            if files.is_empty() {
                fl!("git-failure-conflicts")
            } else {
                fl!(
                    "git-failure-conflicts-files",
                    count = files.len(),
                    files = file_list(files)
                )
            },
        ),
        GitFailure::Unresolved => (
            fl!("git-failure-unresolved-title"),
            fl!("git-failure-unresolved"),
        ),
        GitFailure::InProgress => (
            fl!("git-failure-in-progress-title"),
            fl!("git-failure-in-progress"),
        ),
        GitFailure::NothingToCommit => (
            fl!("git-failure-nothing-to-commit-title"),
            fl!("git-failure-nothing-to-commit"),
        ),
        GitFailure::Rejected => (
            fl!("git-failure-rejected-title"),
            fl!("git-failure-rejected"),
        ),
        GitFailure::RemoteMoved => (
            fl!("git-failure-remote-moved-title"),
            fl!("git-failure-remote-moved"),
        ),
        GitFailure::Diverged => (
            fl!("git-failure-diverged-title"),
            fl!("git-failure-diverged"),
        ),
        GitFailure::NoUpstream => (
            fl!("git-failure-no-upstream-title"),
            fl!("git-failure-no-upstream"),
        ),
        GitFailure::Authentication => (
            fl!("git-failure-authentication-title"),
            fl!("git-failure-authentication"),
        ),
        GitFailure::RemoteNotFound => (
            fl!("git-failure-remote-not-found-title"),
            fl!("git-failure-remote-not-found"),
        ),
        GitFailure::Network => (fl!("git-failure-network-title"), fl!("git-failure-network")),
        GitFailure::AlreadyExists { name } => (
            fl!("git-failure-exists-title"),
            fl!("git-failure-exists", name = name.as_str()),
        ),
        GitFailure::NotFullyMerged { branch } => (
            fl!("git-failure-not-merged-title"),
            fl!("git-failure-not-merged", branch = branch.as_str()),
        ),
        GitFailure::MergeCommit => (
            fl!("git-failure-merge-commit-title"),
            fl!("git-failure-merge-commit"),
        ),
        GitFailure::Locked => (fl!("git-failure-locked-title"), fl!("git-failure-locked")),
        GitFailure::Other => return None,
    })
}

/// Up to three file names, then how many more.
fn file_list(files: &[String]) -> String {
    const SHOWN: usize = 3;
    let shown = files
        .iter()
        .take(SHOWN)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    if files.len() > SHOWN {
        {
            let more = files.len() - SHOWN;
            fl!("files-and-more", files = shown, count = more)
        }
    } else {
        shown
    }
}

/// git's error output without its `error:`/`fatal:`/`hint:` prefixes, blank lines and the
/// closing "<command> failed" that only repeats the title.
fn clean_git_output(command: &str, message: &str) -> String {
    let mut lines: Vec<&str> = Vec::new();
    for line in message.lines() {
        let mut line = line.trim();
        for prefix in ["error:", "fatal:", "hint:", "warning:", "remote:"] {
            if let Some(rest) = line.strip_prefix(prefix) {
                line = rest.trim();
            }
        }
        if line.is_empty() || line == format!("{command} failed") || lines.last() == Some(&line) {
            continue;
        }
        lines.push(line);
    }
    lines.join("\n")
}

pub(crate) fn error_details(error: &Error) -> String {
    fl!("error-details", detail = error.detail.as_str())
}

/// What to say when `operation` succeeded, for operations whose result does not show
/// anywhere else (a fetch with nothing new, a push of a tag, an LFS download). `None` for
/// those that change what the window shows.
/// A file size for people: bytes, KB or MB with one decimal.
#[cfg_attr(not(gui), allow(dead_code))]
pub(crate) fn file_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    #[allow(clippy::cast_precision_loss)] // Sizes shown to one decimal.
    let size = bytes as f64;
    if size < KB {
        fl!("size-bytes", n = bytes.to_string())
    } else if size < KB * KB {
        fl!("size-kilobytes", n = format!("{:.1}", size / KB))
    } else if size < KB * KB * KB {
        fl!("size-megabytes", n = format!("{:.1}", size / KB / KB))
    } else {
        fl!("size-gigabytes", n = format!("{:.2}", size / KB / KB / KB))
    }
}

/// How far the work itself is. `None` in the phases before it (git counts and compresses
/// what it is about to send) and once a phase is through, while the other side works on
/// what it got: 100% would look finished.
#[cfg_attr(not(gui), allow(dead_code))]
pub(crate) fn progress_percent(step: &ProgressStep) -> Option<u8> {
    let preparing = matches!(
        step.phase.as_str(),
        "Enumerating objects" | "Counting objects" | "Compressing objects"
    );
    step.percent.filter(|percent| !preparing && *percent < 100)
}

/// "35.9 MB / ~76.3 MB · 17.9 MB/s", with what is known of it.
fn transfer(transfer: &Transfer) -> String {
    let done = file_size(transfer.bytes);
    // Nothing moved yet, or all of it at once: a speed of 0 says nothing.
    let speed = transfer.per_second.filter(|speed| *speed > 0);
    match (transfer.total.map(file_size), speed.map(file_size)) {
        (Some(total), Some(speed)) => {
            fl!(
                "transfer-total-speed",
                done = done,
                total = total,
                speed = speed
            )
        }
        (Some(total), None) => fl!("transfer-total", done = done, total = total),
        (None, Some(speed)) => fl!("transfer-speed", done = done, speed = speed),
        (None, None) => done,
    }
}

/// git's phase with what it transferred: "Writing objects · 35.9 MB / ~76.3 MB". For
/// places that show [`progress_percent`] on their own.
#[cfg_attr(not(gui), allow(dead_code))]
pub(crate) fn progress_detail(step: &ProgressStep) -> String {
    match step.transfer.filter(|transfer| transfer.bytes > 0) {
        Some(moved) => fl!(
            "progress-transfer",
            action = step.phase.as_str(),
            transfer = transfer(&moved)
        ),
        None => step.phase.clone(),
    }
}

/// `action` with how far it is: "Pushing… 45% · 35.9 MB / ~76.3 MB · 17.9 MB/s".
#[cfg_attr(not(gui), allow(dead_code))]
pub(crate) fn progress(action: &str, step: &ProgressStep) -> String {
    let action = match progress_percent(step) {
        Some(percent) => fl!(
            "progress-percent",
            action = action,
            percent = u32::from(percent)
        ),
        None => action.to_owned(),
    };
    match step.transfer.filter(|transfer| transfer.bytes > 0) {
        Some(moved) => fl!(
            "progress-transfer",
            action = action,
            transfer = transfer(&moved)
        ),
        None => action,
    }
}

/// `text` cut to at most `max` characters by dropping its middle, so both ends of a
/// path (the drive or server, and the folder name) stay readable.
#[cfg_attr(not(gui), allow(dead_code))]
pub(crate) fn shorten_middle(text: &str, max: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max || max < 3 {
        return text.to_owned();
    }
    let tail = (max - 1) / 2;
    let head = max - 1 - tail;
    let mut shortened: String = chars[..head].iter().collect();
    shortened.push('…');
    shortened.extend(&chars[chars.len() - tail..]);
    shortened
}

#[cfg_attr(not(gui), allow(dead_code))]
pub(crate) fn operation_done(operation: &Operation) -> Option<String> {
    Some(match operation {
        Operation::Fetch { .. } => fl!("op-done-fetch"),
        Operation::Pull { .. } => fl!("op-done-pull"),
        Operation::Push { .. } => fl!("op-done-push"),
        Operation::PushTag { remote, name } => fl!(
            "op-done-push-tag",
            name = name.as_str(),
            remote = remote.as_str()
        ),
        Operation::SubmoduleUpdate { .. } => fl!("op-done-submodule-update"),
        Operation::SubmoduleSync => fl!("op-done-submodule-sync"),
        Operation::Lfs(command) => match command {
            LfsCommand::Install => fl!("op-done-lfs-install"),
            LfsCommand::Fetch => fl!("op-done-lfs-fetch"),
            LfsCommand::Pull => fl!("op-done-lfs-pull"),
            LfsCommand::Push { .. } => fl!("op-done-lfs-push"),
            LfsCommand::Prune => fl!("op-done-lfs-prune"),
            LfsCommand::Lock { path } => fl!("op-done-lfs-lock", path = path.as_str()),
            LfsCommand::Unlock { path, .. } => fl!("op-done-lfs-unlock", path = path.as_str()),
            LfsCommand::Track { .. } | LfsCommand::Untrack { .. } => return None,
        },
        _ => return None,
    })
}

/// The name of a language model provider.
pub(crate) fn ai_provider(provider: tenon_model::AiProvider) -> String {
    use tenon_model::AiProvider;
    match provider {
        AiProvider::Anthropic => fl!("ai-provider-anthropic"),
        AiProvider::OpenAiCompatible => fl!("ai-provider-openai-compatible"),
        AiProvider::ClaudeCode => fl!("ai-provider-claude-code"),
        AiProvider::Codex => fl!("ai-provider-codex"),
        AiProvider::GeminiCli => fl!("ai-provider-gemini-cli"),
    }
}

/// Why a request to a language model failed.
fn ai_failure(provider: tenon_model::AiProvider, failure: &tenon_model::AiFailure) -> String {
    use tenon_model::AiFailure;
    let name = ai_provider(provider);
    let provider = name.as_str();
    match failure {
        AiFailure::NoKey => fl!("error-ai-no-key", provider = provider),
        AiFailure::KeychainUnavailable => fl!("error-ai-keychain"),
        AiFailure::AuthRejected => fl!("error-ai-auth-rejected", provider = provider),
        AiFailure::Forbidden { message } => {
            fl!(
                "error-ai-forbidden",
                provider = provider,
                message = message.as_str()
            )
        }
        AiFailure::RateLimited {
            retry_after_secs: Some(seconds),
        } => fl!(
            "error-ai-rate-limited-for",
            provider = provider,
            seconds = u64::from(*seconds)
        ),
        AiFailure::RateLimited {
            retry_after_secs: None,
        } => fl!("error-ai-rate-limited", provider = provider),
        AiFailure::QuotaExceeded => fl!("error-ai-quota", provider = provider),
        AiFailure::ModelNotFound { model } => {
            fl!(
                "error-ai-model-not-found",
                provider = provider,
                model = model.as_str()
            )
        }
        AiFailure::ContextTooLarge => fl!("error-ai-context-too-large"),
        AiFailure::Overloaded => fl!("error-ai-overloaded", provider = provider),
        AiFailure::ServerError { status } => {
            fl!(
                "error-ai-server-error",
                provider = provider,
                status = u64::from(*status)
            )
        }
        AiFailure::RequestRejected { status, message } => fl!(
            "error-ai-request-rejected",
            provider = provider,
            status = u64::from(*status),
            message = message.as_str()
        ),
        AiFailure::Unreachable { host } => fl!("error-ai-unreachable", host = host.as_str()),
        AiFailure::Tls { host } => fl!("error-ai-tls", host = host.as_str()),
        AiFailure::TimedOut => fl!("error-ai-timed-out", provider = provider),
        AiFailure::Refused => fl!("error-ai-refused"),
        AiFailure::InvalidResponse => fl!("error-ai-invalid-response", provider = provider),
        AiFailure::EmptyResponse => fl!("error-ai-empty-response"),
        AiFailure::CliMissing { program } => {
            fl!("error-ai-cli-missing", program = program.as_str())
        }
        AiFailure::CliNotSignedIn { program } => {
            fl!("error-ai-cli-not-signed-in", program = program.as_str())
        }
        AiFailure::CliFailed {
            program,
            code: Some(code),
            message,
        } => fl!(
            "error-ai-cli-failed-code",
            program = program.as_str(),
            code = i64::from(*code),
            message = message.as_str()
        ),
        AiFailure::CliFailed {
            program,
            code: None,
            message,
        } => fl!(
            "error-ai-cli-failed",
            program = program.as_str(),
            message = message.as_str()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_says_how_far_the_work_itself_is() {
        const MB: u64 = 1024 * 1024;
        let step = |phase: &str, percent, transfer| ProgressStep {
            phase: phase.into(),
            percent: Some(percent),
            transfer,
        };
        // Each of these reaches 100% while everything is still to be sent.
        let counted = step("Compressing objects", 100, None);
        assert_eq!(progress_percent(&counted), None);
        assert_eq!(progress("Pushing…", &counted), "Pushing…");
        assert_eq!(progress_detail(&counted), "Compressing objects");

        let sending = Transfer {
            bytes: 36 * MB,
            total: Some(76 * MB),
            per_second: Some(18 * MB),
        };
        let sending = step("Writing objects", 47, Some(sending));
        assert_eq!(progress_percent(&sending), Some(47));
        assert_eq!(
            progress("Pushing…", &sending),
            "Pushing… 47% · 36.0 MB / ~76.0 MB · 18.0 MB/s"
        );
        assert_eq!(
            progress_detail(&sending),
            "Writing objects · 36.0 MB / ~76.0 MB · 18.0 MB/s"
        );

        // All sent: the server still works on it.
        let nothing_yet = Transfer::default();
        let sent = step("Uploading LFS objects", 100, Some(nothing_yet));
        assert_eq!(progress_percent(&sent), None);
        assert_eq!(progress_detail(&sent), "Uploading LFS objects");
        assert_eq!(file_size(3 * 1024 * MB / 2), "1.50 GB");
    }

    #[test]
    fn shortens_in_the_middle() {
        assert_eq!(shorten_middle("short", 10), "short");
        assert_eq!(shorten_middle("abcdefghij", 5), "ab…ij");
        let path = r"\\wsl.localhost\Ubuntu\home\ada\tmp\sub-demo\libs\lib";
        let shown = shorten_middle(path, 30);
        assert_eq!(shown.chars().count(), 30);
        assert!(shown.starts_with(r"\\wsl.localhost") && shown.ends_with(r"libs\lib"));
    }

    #[test]
    fn only_invisible_results_are_announced() {
        assert_eq!(
            operation_done(&Operation::PushTag {
                remote: "origin".into(),
                name: "v1".into()
            })
            .as_deref(),
            Some("Tag pushed: v1 → origin")
        );
        assert!(operation_done(&Operation::SubmoduleSync).is_some());
        assert!(
            operation_done(&Operation::Lfs(LfsCommand::Track {
                pattern: "*.psd".into()
            }))
            .is_none()
        );
        assert!(operation_done(&Operation::DeleteTag { name: "v1".into() }).is_none());
    }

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
    fn git_failures() {
        let err = Error::new(
            ErrorKind::GitFailed {
                command: "revert".into(),
                message: "error: your local changes would be overwritten by revert.\n\
                          hint: commit your changes or stash them to proceed.\n\
                          fatal: revert failed"
                    .into(),
                reason: GitFailure::LocalChanges { files: Vec::new() },
            },
            "x",
        );
        let (title, body) = error_parts(&err);
        assert_eq!(title, "Local changes are in the way");
        assert!(body.contains("stash"), "{body}");
        let files: Vec<String> = ["a", "b", "c", "d", "e"].map(String::from).into();
        let (_, body) = git_failure(&GitFailure::Conflicts { files }).unwrap();
        assert!(
            body.contains("5 files") && body.contains("2 more"),
            "{body}"
        );
        // Unrecognized: git's words, tidied.
        let err = Error::new(
            ErrorKind::GitFailed {
                command: "revert".into(),
                message: "error: something odd\nhint: try this\nfatal: revert failed".into(),
                reason: GitFailure::Other,
            },
            "x",
        );
        let (title, body) = error_parts(&err);
        assert_eq!(title, "git revert failed");
        assert_eq!(body, "something odd\ntry this");
    }

    #[test]
    fn errors() {
        let err = Error::new(ErrorKind::WatchLimitReached { limit: Some(8192) }, "x");
        assert!(error(&err).contains("8192"), "{}", error(&err));
        let err = Error::new(ErrorKind::ProtocolMismatch { ours: 2, theirs: 1 }, "x");
        assert!(error(&err).contains("version 1"), "{}", error(&err));
    }
}

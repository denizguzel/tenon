//! Which tags each remote has. Git keeps no copy of a remote's tags, so after the
//! operations that talk to a remote, `git ls-remote --tags` asks it and the answer is
//! kept in `<common dir>/tenon-remote-tags`, which the refs reader uses to tell the tags
//! that are only local. The watcher reacts to that file, so the sidebar follows.
//!
//! The file has one line per remote that was asked (`<remote>`) and one per tag it has
//! (`<remote>\t<tag>`); ref names contain neither tabs nor newlines.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use tenon_model::Operation;

use crate::ops::exec;
use crate::{CancelToken, GitRepo};

/// The file's name in the common git directory; the watcher knows it too.
pub const REMOTE_TAGS_FILE: &str = "tenon-remote-tags";

/// Remote name to the names of its tags, for the remotes that were asked.
pub(crate) type RemoteTags = BTreeMap<String, BTreeSet<String>>;

fn path(common_dir: &Path) -> PathBuf {
    common_dir.join(REMOTE_TAGS_FILE)
}

pub(crate) fn parse(text: &str) -> RemoteTags {
    let mut tags = RemoteTags::new();
    for line in text.lines().filter(|line| !line.is_empty()) {
        match line.split_once('\t') {
            Some((remote, tag)) => {
                tags.entry(remote.to_owned())
                    .or_default()
                    .insert(tag.to_owned());
            }
            None => {
                tags.entry(line.to_owned()).or_default();
            }
        }
    }
    tags
}

fn format(tags: &RemoteTags) -> String {
    let mut text = String::new();
    for (remote, names) in tags {
        text.push_str(remote);
        text.push('\n');
        for name in names {
            text.push_str(remote);
            text.push('\t');
            text.push_str(name);
            text.push('\n');
        }
    }
    text
}

/// The tag names in `git ls-remote --tags --refs` output.
fn parse_ls_remote(stdout: &[u8]) -> BTreeSet<String> {
    String::from_utf8_lossy(stdout)
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .filter_map(|(_, name)| name.strip_prefix("refs/tags/"))
        .map(str::to_owned)
        .collect()
}

/// The remotes whose tags are worth asking for again after `operation` succeeded.
fn remotes_touched(operation: &Operation) -> Option<Option<&str>> {
    match operation {
        Operation::Fetch { remote, .. }
        | Operation::Pull { remote, .. }
        | Operation::Push { remote, .. } => Some(remote.as_deref()),
        Operation::PushTag { remote, .. } | Operation::DeleteRemoteBranch { remote, .. } => {
            Some(Some(remote.as_str()))
        }
        _ => None,
    }
}

impl GitRepo {
    /// The remote tags last seen, as kept by [`Self::refresh_remote_tags_after`].
    pub(crate) fn remote_tags(&self) -> RemoteTags {
        std::fs::read_to_string(path(self.common_dir()))
            .map(|text| parse(&text))
            .unwrap_or_default()
    }

    /// After `operation` succeeded, asks the remotes it talked to (every remote when it
    /// named none) for their tags. Failing to ask only leaves the old answer; it is logged.
    pub(crate) fn refresh_remote_tags_after(
        &self,
        operation: &Operation,
        env: &[(String, String)],
        cancel: &CancelToken,
    ) {
        let Some(remote) = remotes_touched(operation) else {
            return;
        };
        let remotes: Vec<String> = match remote {
            Some(remote) => vec![remote.to_owned()],
            None => match self.query(&["remote"], cancel) {
                Ok(out) => String::from_utf8_lossy(&out)
                    .lines()
                    .map(str::to_owned)
                    .filter(|name| !name.is_empty())
                    .collect(),
                Err(error) => {
                    tracing::warn!("cannot list remotes: {error}");
                    return;
                }
            },
        };
        let mut tags = self.remote_tags();
        let mut changed = false;
        for remote in remotes {
            if cancel.is_cancelled() {
                break;
            }
            let args = ["ls-remote", "--tags", "--refs", remote.as_str()].map(str::to_owned);
            let finished = match exec(self.workdir(), &args, None, env, cancel, &mut |_, _| {}) {
                Ok(finished) if finished.success() => finished,
                Ok(finished) => {
                    tracing::warn!("ls-remote {remote} failed: {}", finished.stderr.trim_end());
                    continue;
                }
                Err(error) => {
                    tracing::warn!("ls-remote {remote} failed: {error}");
                    continue;
                }
            };
            let names = parse_ls_remote(&finished.stdout);
            if tags.get(&remote) != Some(&names) {
                tags.insert(remote, names);
                changed = true;
            }
        }
        if changed {
            self.write_remote_tags(&tags);
        }
    }

    fn write_remote_tags(&self, tags: &RemoteTags) {
        let target = path(self.common_dir());
        let temp = target.with_extension("tmp");
        let written =
            std::fs::write(&temp, format(tags)).and_then(|()| std::fs::rename(&temp, &target));
        if let Err(error) = written {
            tracing::warn!("cannot write {}: {error}", target.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_round_trips_remotes_without_tags() {
        let mut tags = RemoteTags::new();
        tags.insert("origin".into(), ["v1".into(), "v2".into()].into());
        tags.insert("empty".into(), BTreeSet::new());
        assert_eq!(parse(&format(&tags)), tags);
    }

    #[test]
    fn reads_ls_remote_output() {
        let out = b"1111\trefs/tags/v1\n2222\trefs/tags/release/2\n";
        assert_eq!(
            parse_ls_remote(out),
            ["v1".to_owned(), "release/2".to_owned()].into()
        );
    }
}

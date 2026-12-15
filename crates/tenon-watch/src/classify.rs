//! Decides which paths can affect `git status`.

use std::path::{Component, Path, PathBuf};

/// Where the parts of a repository live on disk.
#[derive(Debug, Clone)]
pub(crate) struct Layout {
    pub(crate) workdir: PathBuf,
    pub(crate) git_dir: PathBuf,
    pub(crate) common_dir: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PathClass {
    /// A path in the worktree, relative to its root. Still subject to ignore rules.
    Worktree { rel: PathBuf, is_ignore_file: bool },
    /// Repository state that affects status: the index, HEAD, refs, merge/rebase state.
    GitState { is_ignore_file: bool },
    /// Cannot affect status.
    Irrelevant,
}

impl Layout {
    pub(crate) fn classify(&self, path: &Path) -> PathClass {
        // Check the git directories first: `.git` usually lives inside the worktree.
        for git_dir in [&self.git_dir, &self.common_dir] {
            if let Ok(rel) = path.strip_prefix(git_dir) {
                return classify_git_path(rel);
            }
        }
        let Ok(rel) = path.strip_prefix(&self.workdir) else {
            return PathClass::Irrelevant;
        };
        if rel.as_os_str().is_empty() || rel.components().any(|c| c.as_os_str() == ".git") {
            // The root itself, or the inside of a nested repository or submodule.
            return PathClass::Irrelevant;
        }
        let is_ignore_file = rel.file_name().is_some_and(|name| name == ".gitignore");
        PathClass::Worktree {
            rel: rel.to_path_buf(),
            is_ignore_file,
        }
    }
}

fn classify_git_path(rel: &Path) -> PathClass {
    if rel.extension().is_some_and(|ext| ext == "lock") {
        return PathClass::Irrelevant;
    }
    let mut components = rel.components().map(Component::as_os_str);
    let Some(first) = components.next().and_then(|c| c.to_str()) else {
        // The directory itself.
        return PathClass::Irrelevant;
    };
    match first {
        "index" | "HEAD" | "packed-refs" | "refs" | "MERGE_HEAD" | "CHERRY_PICK_HEAD"
        | "REVERT_HEAD" | "REBASE_HEAD" | "rebase-merge" | "rebase-apply" | "sequencer"
        | "BISECT_LOG" => PathClass::GitState {
            is_ignore_file: false,
        },
        // The remotes' tags, kept by tenon-git after fetches and pushes.
        name if name == tenon_git::REMOTE_TAGS_FILE => PathClass::GitState {
            is_ignore_file: false,
        },
        "info" if components.next().is_some_and(|c| c == "exclude") => PathClass::GitState {
            is_ignore_file: true,
        },
        _ => PathClass::Irrelevant,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Layout {
        Layout {
            workdir: "/r".into(),
            git_dir: "/r/.git".into(),
            common_dir: "/r/.git".into(),
        }
    }

    fn worktree(rel: &str, is_ignore_file: bool) -> PathClass {
        PathClass::Worktree {
            rel: rel.into(),
            is_ignore_file,
        }
    }

    #[test]
    fn worktree_paths() {
        let l = layout();
        assert_eq!(
            l.classify(Path::new("/r/src/main.rs")),
            worktree("src/main.rs", false)
        );
        assert_eq!(
            l.classify(Path::new("/r/web/.gitignore")),
            worktree("web/.gitignore", true)
        );
        assert_eq!(l.classify(Path::new("/r")), PathClass::Irrelevant);
        assert_eq!(l.classify(Path::new("/elsewhere/x")), PathClass::Irrelevant);
        assert_eq!(
            l.classify(Path::new("/r/vendor/lib/.git/index")),
            PathClass::Irrelevant
        );
    }

    #[test]
    fn git_paths() {
        let l = layout();
        let state = PathClass::GitState {
            is_ignore_file: false,
        };
        for path in [
            "index",
            "HEAD",
            "packed-refs",
            "refs/heads/main",
            "MERGE_HEAD",
            "BISECT_LOG",
            "tenon-remote-tags",
        ] {
            assert_eq!(
                l.classify(&Path::new("/r/.git").join(path)),
                state,
                "{path}"
            );
        }
        for path in [
            "index.lock",
            "refs/heads/main.lock",
            "objects/ab/cdef",
            "logs/HEAD",
            "tenon-remote-tags.tmp",
            "",
        ] {
            assert_eq!(
                l.classify(&Path::new("/r/.git").join(path)),
                PathClass::Irrelevant,
                "{path}"
            );
        }
        assert_eq!(
            l.classify(Path::new("/r/.git/info/exclude")),
            PathClass::GitState {
                is_ignore_file: true
            }
        );
    }

    #[test]
    fn linked_worktree() {
        let l = Layout {
            workdir: "/wt".into(),
            git_dir: "/r/.git/worktrees/wt".into(),
            common_dir: "/r/.git".into(),
        };
        let state = PathClass::GitState {
            is_ignore_file: false,
        };
        assert_eq!(l.classify(Path::new("/r/.git/worktrees/wt/HEAD")), state);
        assert_eq!(l.classify(Path::new("/r/.git/refs/heads/x")), state);
        assert_eq!(l.classify(Path::new("/wt/a.txt")), worktree("a.txt", false));
    }
}

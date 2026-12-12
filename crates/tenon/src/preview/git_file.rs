//! What a patch says about a file beyond its lines: a mode change (made executable), a
//! symbolic link and where it points, a submodule and the commits it moved between, a
//! file stored in Git LFS. Read from git's own patch header and content lines.

/// A file mode as git records it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    File,
    Executable,
    Symlink,
    Submodule,
    Other(u32),
}

impl Mode {
    fn parse(text: &str) -> Option<Mode> {
        Some(match u32::from_str_radix(text.trim(), 8).ok()? {
            0o100644 => Mode::File,
            0o100755 => Mode::Executable,
            0o120000 => Mode::Symlink,
            0o160000 => Mode::Submodule,
            other => Mode::Other(other),
        })
    }

    /// The mode in git's octal notation.
    pub(crate) fn octal(self) -> String {
        match self {
            Mode::File => "100644".into(),
            Mode::Executable => "100755".into(),
            Mode::Symlink => "120000".into(),
            Mode::Submodule => "160000".into(),
            Mode::Other(mode) => format!("{mode:06o}"),
        }
    }
}

/// A Git LFS pointer: the object's SHA-256 and size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LfsPointer {
    pub(crate) oid: String,
    pub(crate) size: u64,
}

/// A submodule's recorded commit on one side, and whether its working tree has changes
/// (`-dirty`, in an unstaged diff).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SubmoduleCommit {
    pub(crate) id: String,
    pub(crate) dirty: bool,
}

/// What the patch of one file says about it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Facts {
    /// The mode before and after, when it changed (or the file was added or deleted
    /// with a mode that matters).
    pub(crate) old_mode: Option<Mode>,
    pub(crate) new_mode: Option<Mode>,
    /// A symbolic link's target before and after.
    pub(crate) link: Option<(Option<String>, Option<String>)>,
    /// A submodule's commit before and after.
    pub(crate) submodule: Option<(Option<SubmoduleCommit>, Option<SubmoduleCommit>)>,
    /// A file in Git LFS: its pointer before and after.
    pub(crate) lfs: Option<(Option<LfsPointer>, Option<LfsPointer>)>,
}

impl Facts {
    /// Whether there is anything worth showing.
    pub(crate) fn is_empty(&self) -> bool {
        self.mode_change().is_none()
            && self.link.is_none()
            && self.submodule.is_none()
            && self.lfs.is_none()
    }

    /// The mode before and after, when a file kept its kind but changed mode (the
    /// executable bit, mostly).
    pub(crate) fn mode_change(&self) -> Option<(Mode, Mode)> {
        match (self.old_mode?, self.new_mode?) {
            (old, new) if old != new && self.link.is_none() && self.submodule.is_none() => {
                Some((old, new))
            }
            _ => None,
        }
    }
}

/// What `patch` (one file's `git diff` output) says about the file.
pub(crate) fn facts(patch: &str) -> Facts {
    let mut facts = Facts::default();
    let (mut old_lines, mut new_lines) = (String::new(), String::new());
    let mut in_hunk = false;
    for line in patch.lines() {
        if line.starts_with("@@") {
            in_hunk = true;
            continue;
        }
        if !in_hunk {
            if let Some(mode) = line.strip_prefix("old mode ") {
                facts.old_mode = Mode::parse(mode);
            } else if let Some(mode) = line.strip_prefix("new mode ") {
                facts.new_mode = Mode::parse(mode);
            } else if let Some(mode) = line.strip_prefix("new file mode ") {
                facts.new_mode = Mode::parse(mode);
            } else if let Some(mode) = line.strip_prefix("deleted file mode ") {
                facts.old_mode = Mode::parse(mode);
            } else if let Some(index) = line.strip_prefix("index ") {
                // `index abc..def 100644`: the mode both sides share.
                if let Some(mode) = index.split_whitespace().nth(1).and_then(Mode::parse) {
                    facts.old_mode.get_or_insert(mode);
                    facts.new_mode.get_or_insert(mode);
                }
            }
            continue;
        }
        // The sides as far as the hunks show them (pointer files and link targets are
        // short enough to be shown whole).
        if let Some(text) = line.strip_prefix('-') {
            old_lines.push_str(text);
            old_lines.push('\n');
        } else if let Some(text) = line.strip_prefix('+') {
            new_lines.push_str(text);
            new_lines.push('\n');
        } else if let Some(text) = line.strip_prefix(' ') {
            for side in [&mut old_lines, &mut new_lines] {
                side.push_str(text);
                side.push('\n');
            }
        }
    }
    let present = |text: &str| (!text.is_empty()).then(|| text.to_owned());
    let is = |mode: Mode| facts.old_mode == Some(mode) || facts.new_mode == Some(mode);
    if is(Mode::Symlink) {
        let target = |mode: Option<Mode>, text: &str| {
            (mode == Some(Mode::Symlink))
                .then(|| present(text.trim_end_matches('\n')))
                .flatten()
        };
        facts.link = Some((
            target(facts.old_mode, &old_lines),
            target(facts.new_mode, &new_lines),
        ));
    } else if is(Mode::Submodule) {
        let commit = |text: &str| {
            let id = text.trim().strip_prefix("Subproject commit ")?;
            let (id, dirty) = match id.strip_suffix("-dirty") {
                Some(id) => (id, true),
                None => (id, false),
            };
            Some(SubmoduleCommit {
                id: id.to_owned(),
                dirty,
            })
        };
        facts.submodule = Some((commit(&old_lines), commit(&new_lines)));
    } else {
        let old = lfs_pointer(&old_lines);
        let new = lfs_pointer(&new_lines);
        if old.is_some() || new.is_some() {
            facts.lfs = Some((old, new));
        }
    }
    facts
}

/// `text` read as a Git LFS pointer, if it is one.
pub(crate) fn lfs_pointer(text: &str) -> Option<LfsPointer> {
    let mut lines = text.lines();
    if !lines
        .next()?
        .starts_with("version https://git-lfs.github.com/spec/")
    {
        return None;
    }
    let (mut oid, mut size) = (None, None);
    for line in lines {
        if let Some(hex) = line.strip_prefix("oid sha256:") {
            oid = Some(hex.trim().to_owned());
        } else if let Some(bytes) = line.strip_prefix("size ") {
            size = bytes.trim().parse().ok();
        }
    }
    Some(LfsPointer {
        oid: oid?,
        size: size?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn executable_bit() {
        let patch = "diff --git a/run.sh b/run.sh\nold mode 100644\nnew mode 100755\n";
        let facts = facts(patch);
        assert_eq!(facts.mode_change(), Some((Mode::File, Mode::Executable)));
        assert!(!facts.is_empty());
        // A plain edit shares its mode on the index line: nothing to say.
        let edit = "diff --git a/a b/a\nindex 1111111..2222222 100644\n--- a/a\n+++ b/a\n@@ -1 +1 @@\n-x\n+y\n";
        assert!(super::facts(edit).is_empty());
    }

    #[test]
    fn symlinks() {
        let added = "diff --git a/current b/current\nnew file mode 120000\nindex 0000000..1111111\n--- /dev/null\n+++ b/current\n@@ -0,0 +1 @@\n+releases/0.7\n\\ No newline at end of file\n";
        assert_eq!(facts(added).link, Some((None, Some("releases/0.7".into()))));
        let moved = "diff --git a/current b/current\nindex 1111111..2222222 120000\n--- a/current\n+++ b/current\n@@ -1 +1 @@\n-releases/0.6\n\\ No newline at end of file\n+releases/0.7\n\\ No newline at end of file\n";
        let facts = facts(moved);
        assert_eq!(
            facts.link,
            Some((Some("releases/0.6".into()), Some("releases/0.7".into())))
        );
        assert_eq!(facts.mode_change(), None);
    }

    #[test]
    fn submodules() {
        let patch = "diff --git a/vendor/lib b/vendor/lib\nindex 1111111..2222222 160000\n--- a/vendor/lib\n+++ b/vendor/lib\n@@ -1 +1 @@\n-Subproject commit 1111111111111111111111111111111111111111\n+Subproject commit 2222222222222222222222222222222222222222-dirty\n";
        let (old, new) = facts(patch).submodule.unwrap();
        assert_eq!(old.unwrap().id, "1111111111111111111111111111111111111111");
        let new = new.unwrap();
        assert!(new.dirty);
        assert_eq!(new.id, "2222222222222222222222222222222222222222");
    }

    #[test]
    fn lfs_pointers() {
        let patch = "diff --git a/art.psd b/art.psd\nindex 1111111..2222222 100644\n--- a/art.psd\n+++ b/art.psd\n@@ -1,3 +1,3 @@\n version https://git-lfs.github.com/spec/v1\n-oid sha256:aaaa\n-size 1000\n+oid sha256:bbbb\n+size 2500\n";
        let (old, new) = facts(patch).lfs.unwrap();
        assert_eq!(old.unwrap().size, 1000);
        assert_eq!(new.unwrap().oid, "bbbb");
        let added = "diff --git a/a.bin b/a.bin\nnew file mode 100644\nindex 0000000..2222222\n--- /dev/null\n+++ b/a.bin\n@@ -0,0 +1,3 @@\n+version https://git-lfs.github.com/spec/v1\n+oid sha256:cccc\n+size 7\n";
        assert_eq!(
            facts(added).lfs,
            Some((
                None,
                Some(LfsPointer {
                    oid: "cccc".into(),
                    size: 7
                })
            ))
        );
    }
}

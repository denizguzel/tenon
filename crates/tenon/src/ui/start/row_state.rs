//! What a repository's row on the Start page shows besides its name: the colored initials
//! badge, the branch and the status chips. GPUI-free, so it is tested here.

use tenon_model::{Head, RepoOverview};

/// Hues (degrees) of the initials badges, drawn as a faint tint with letters of the same
/// hue (lighter on the dark theme, darker on the light one).
pub(super) const HUES: [u16; 10] = [4, 24, 42, 96, 150, 176, 200, 226, 266, 322];

/// The badge letters of a repository name: the first letters of its first two words
/// (words end at `-`, `_`, `.`, a space or a slash), or the first two letters of a single
/// word. Upper case; empty only for a name without letters or digits.
pub(super) fn initials(name: &str) -> String {
    let mut words = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty());
    let Some(first) = words.next() else {
        return String::new();
    };
    let text: String = match words.next() {
        Some(second) => first
            .chars()
            .take(1)
            .chain(second.chars().take(1))
            .collect(),
        None => first.chars().take(2).collect(),
    };
    text.to_uppercase()
}

/// Which of the `count` badge colors a repository gets: FNV-1a of its name, so the same
/// name has the same color in every session and on every machine.
pub(super) fn color_index(name: &str, count: usize) -> usize {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in name.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    (hash % count.max(1) as u64) as usize
}

/// A linked worktree of a repository, shown indented under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Linked {
    /// The path the UI opens (see `paths::from_backend`).
    pub(super) path: String,
    /// The checked-out branch, `None` when detached.
    pub(super) branch: Option<String>,
}

/// A repository's state as the row shows it, read from its [`RepoOverview`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct RowState {
    pub(super) head: Option<Head>,
    pub(super) changes: u32,
    /// Commits ahead of and behind the upstream; `None` without a (living) upstream.
    pub(super) sync: Option<(u32, u32)>,
    /// The linked worktrees that exist; only listed for the repository's main worktree,
    /// so a linked worktree does not show its siblings.
    pub(super) linked: Vec<Linked>,
}

impl RowState {
    /// `distro` is the WSL distribution the repository lives in, to turn the worktrees'
    /// Linux paths into paths the UI can open.
    pub(super) fn from_overview(overview: &RepoOverview, distro: Option<&str>) -> Self {
        let sync = overview
            .upstream
            .as_ref()
            .and_then(|upstream| Some((upstream.ahead?, upstream.behind?)));
        let on_main = overview
            .worktrees
            .iter()
            .find(|worktree| worktree.is_current)
            .is_none_or(|worktree| worktree.is_main);
        let linked = if on_main {
            overview
                .worktrees
                .iter()
                .filter(|worktree| !worktree.is_main && !worktree.is_current && !worktree.missing)
                .map(|worktree| Linked {
                    path: crate::paths::from_backend(distro, &worktree.path),
                    branch: worktree.branch.clone(),
                })
                .collect()
        } else {
            Vec::new()
        };
        Self {
            head: overview.head.clone(),
            changes: overview.uncommitted,
            sync,
            linked,
        }
    }
}

/// A status chip on a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Chip {
    /// This many files changed.
    Changes(u32),
    /// Level with the upstream.
    InSync,
    /// Apart from the upstream by this many commits ahead and behind.
    Apart { ahead: u32, behind: u32 },
    /// Open in a tab.
    InTab,
}

/// The chips of a row, in the order they are shown. A clean repository has no "changes"
/// chip and one without an upstream no sync chip; `state` is `None` until it is loaded.
pub(super) fn chips(state: Option<&RowState>, in_tab: bool) -> Vec<Chip> {
    let mut chips = Vec::new();
    if let Some(state) = state {
        if state.changes > 0 {
            chips.push(Chip::Changes(state.changes));
        }
        match state.sync {
            Some((0, 0)) => chips.push(Chip::InSync),
            Some((ahead, behind)) => chips.push(Chip::Apart { ahead, behind }),
            None => {}
        }
    }
    if in_tab {
        chips.push(Chip::InTab);
    }
    chips
}

/// A Linux path with the home folder (`/home/<user>` or `/root`) written as `~`.
pub(super) fn tilde_linux(path: &str) -> String {
    let rest = if let Some(rest) = path.strip_prefix("/home/") {
        match rest.find('/') {
            Some(ix) => Some(&rest[ix..]),
            None => (!rest.is_empty()).then_some(""),
        }
    } else if path == "/root" || path.starts_with("/root/") {
        Some(&path["/root".len()..])
    } else {
        None
    };
    match rest {
        Some(rest) => format!("~{rest}"),
        None => path.to_owned(),
    }
}

/// `path` with the folder `home` at its start written as `~`. Letters compare without
/// case and `\` matches `/`, as Windows paths need.
pub(super) fn tilde(path: &str, home: &str) -> String {
    let home = home.trim_end_matches(['/', '\\']);
    if home.is_empty() || path.len() < home.len() || !path.is_char_boundary(home.len()) {
        return path.to_owned();
    }
    let (head, rest) = path.split_at(home.len());
    let same = head.chars().zip(home.chars()).all(|(a, b)| {
        a.eq_ignore_ascii_case(&b) || (matches!(a, '/' | '\\') && matches!(b, '/' | '\\'))
    });
    if same && (rest.is_empty() || rest.starts_with(['/', '\\'])) {
        format!("~{rest}")
    } else {
        path.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use tenon_model::{Upstream, WorktreeInfo};

    use super::*;

    #[test]
    fn initials_of_names() {
        assert_eq!(initials("tenon"), "TE");
        assert_eq!(initials("gpui-kit"), "GK");
        assert_eq!(initials("my_cool.project"), "MC");
        assert_eq!(initials("x"), "X");
        assert_eq!(initials("  --a b "), "AB");
        assert_eq!(initials("çay-ölçü"), "ÇÖ");
        assert_eq!(initials("---"), "");
    }

    #[test]
    fn color_is_stable_and_in_range() {
        assert_eq!(color_index("tenon", 10), color_index("tenon", 10));
        for name in ["", "a", "tenon", "gpui-kit", "ripgrep"] {
            assert!(color_index(name, HUES.len()) < HUES.len());
        }
        assert_eq!(color_index("anything", 0), 0);
        // Known value of FNV-1a("a") % 10, so a change of the hash shows up here.
        assert_eq!(
            color_index("a", 10),
            (0xaf63_dc4c_8601_ec8c_u64 % 10) as usize
        );
    }

    fn worktree(path: &str, is_main: bool, is_current: bool, missing: bool) -> WorktreeInfo {
        WorktreeInfo {
            path: path.to_owned(),
            branch: Some(format!("b{path}")),
            head: None,
            is_main,
            is_current,
            locked: false,
            missing,
        }
    }

    #[test]
    fn chips_of_a_state() {
        assert!(chips(None, false).is_empty());
        assert_eq!(chips(None, true), [Chip::InTab]);
        let mut state = RowState::default();
        assert!(chips(Some(&state), false).is_empty());
        state.changes = 4;
        state.sync = Some((0, 0));
        assert_eq!(
            chips(Some(&state), true),
            [Chip::Changes(4), Chip::InSync, Chip::InTab]
        );
        state.changes = 0;
        state.sync = Some((1, 3));
        assert_eq!(
            chips(Some(&state), false),
            [Chip::Apart {
                ahead: 1,
                behind: 3
            }]
        );
    }

    #[test]
    fn state_from_an_overview() {
        let mut overview = RepoOverview {
            head: Some(Head::Branch("main".into())),
            uncommitted: 2,
            upstream: Some(Upstream {
                name: "origin/main".into(),
                ahead: Some(1),
                behind: Some(0),
                rewritten: None,
            }),
            worktrees: vec![
                worktree("/r", true, true, false),
                worktree("/r-a", false, false, false),
                worktree("/r-gone", false, false, true),
            ],
            ..RepoOverview::default()
        };
        let state = RowState::from_overview(&overview, Some("Ubuntu"));
        assert_eq!((state.changes, state.sync), (2, Some((1, 0))));
        assert_eq!(
            state.linked,
            [Linked {
                path: r"\\wsl.localhost\Ubuntu\r-a".into(),
                branch: Some("b/r-a".into())
            }]
        );

        // A gone upstream has no counts.
        overview.upstream.as_mut().unwrap().ahead = None;
        assert_eq!(RowState::from_overview(&overview, None).sync, None);

        // Seen from a linked worktree, the siblings are not listed.
        overview.worktrees[0].is_current = false;
        overview.worktrees[1].is_current = true;
        assert!(RowState::from_overview(&overview, None).linked.is_empty());
    }

    #[test]
    fn home_is_written_as_tilde() {
        assert_eq!(tilde_linux("/home/user/dev/tenon"), "~/dev/tenon");
        assert_eq!(tilde_linux("/home/user"), "~");
        assert_eq!(tilde_linux("/root/x"), "~/x");
        assert_eq!(tilde_linux("/rootless/x"), "/rootless/x");
        assert_eq!(tilde_linux("/srv/repo"), "/srv/repo");
        assert_eq!(tilde(r"C:\Users\Ada\dev\x", r"C:\Users\Ada"), r"~\dev\x");
        assert_eq!(tilde(r"c:\users\ada\dev", r"C:\Users\Ada\"), r"~\dev");
        assert_eq!(
            tilde(r"C:\Users\Adam\x", r"C:\Users\Ada"),
            r"C:\Users\Adam\x"
        );
        assert_eq!(tilde("/Users/ada/x", "/Users/ada"), "~/x");
        assert_eq!(tilde("/Users", "/Users/ada"), "/Users");
    }
}

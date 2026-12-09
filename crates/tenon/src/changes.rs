//! Turns a `RepoStatus` into the rows of the change list. Independent of GPUI, so the window
//! only draws what this module decides.

use tenon_model::{FileChange, RepoStatus, StatusEntry};

use crate::text;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Section {
    Staged,
    Unstaged,
}

impl Section {
    fn change(self, entry: &StatusEntry) -> Option<&FileChange> {
        match self {
            Self::Staged => entry.staged.as_ref(),
            Self::Unstaged => entry.unstaged.as_ref(),
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Staged => "staged",
            Self::Unstaged => "unstaged",
        }
    }
}

/// The color family of a change marker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    Added,
    Modified,
    Deleted,
    Conflicted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Row {
    Header {
        id: String,
        title: String,
        count: usize,
    },
    Change(ChangeRow),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChangeRow {
    /// Stable across refreshes: derived from the section and the path.
    pub(crate) id: String,
    /// Path relative to the repository root.
    pub(crate) path: String,
    pub(crate) file_name: String,
    /// The parent directory, empty at the repository root.
    pub(crate) directory: String,
    /// The one-letter code `git status --short` uses.
    pub(crate) code: &'static str,
    /// Only the window colors rows, and it is Windows-only for now.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) tone: Tone,
    /// Localized description, e.g. "Renamed (was old.rs)".
    pub(crate) label: String,
}

/// Staged changes first, then unstaged ones, each under a header. Empty sections are left
/// out, so a clean repository has no rows.
pub(crate) fn rows(status: &RepoStatus) -> Vec<Row> {
    let mut rows = Vec::new();
    for section in [Section::Staged, Section::Unstaged] {
        let changes: Vec<_> = status
            .entries
            .iter()
            .filter_map(|entry| Some((entry, section.change(entry)?)))
            .collect();
        if changes.is_empty() {
            continue;
        }
        let title = match section {
            Section::Staged => text::staged_title(),
            Section::Unstaged => text::unstaged_title(),
        };
        rows.push(Row::Header {
            id: format!("header:{}", section.key()),
            title,
            count: changes.len(),
        });
        rows.extend(
            changes
                .into_iter()
                .map(|(entry, change)| Row::Change(change_row(section, entry, change))),
        );
    }
    rows
}

/// The rows of one section, in path order, without a header.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn section_rows(status: &RepoStatus, section: Section) -> Vec<ChangeRow> {
    status
        .entries
        .iter()
        .filter_map(|entry| Some((entry, section.change(entry)?)))
        .map(|(entry, change)| change_row(section, entry, change))
        .collect()
}

fn change_row(section: Section, entry: &StatusEntry, change: &FileChange) -> ChangeRow {
    let (directory, file_name) = entry.path.rsplit_once('/').unwrap_or(("", &entry.path));
    let (code, tone) = match change {
        FileChange::Added | FileChange::IntentToAdd => ("A", Tone::Added),
        FileChange::Untracked => ("?", Tone::Added),
        FileChange::Modified => ("M", Tone::Modified),
        FileChange::TypeChange => ("T", Tone::Modified),
        FileChange::Renamed { .. } => ("R", Tone::Modified),
        FileChange::Copied { .. } => ("C", Tone::Modified),
        FileChange::Deleted => ("D", Tone::Deleted),
        FileChange::Conflicted(_) => ("U", Tone::Conflicted),
    };
    ChangeRow {
        id: format!("{}:{}", section.key(), entry.path),
        path: entry.path.clone(),
        file_name: file_name.to_owned(),
        directory: directory.to_owned(),
        code,
        tone,
        label: text::change(change),
    }
}

/// What an "Ignore" menu entry adds to `.gitignore`.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum IgnoreRule {
    /// Just this file: `/src/app.log`.
    File(String),
    /// Every file with this extension: `*.log`.
    Extension(String),
    /// The file's folder: `/src/logs/`.
    Folder(String),
}

#[cfg_attr(not(windows), allow(dead_code))]
impl IgnoreRule {
    pub(crate) fn pattern(&self) -> &str {
        match self {
            IgnoreRule::File(p) | IgnoreRule::Extension(p) | IgnoreRule::Folder(p) => p,
        }
    }
}

/// The ways to ignore `path` (relative, `/`-separated), most specific first. Characters
/// that mean something in `.gitignore` are escaped.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn ignore_rules(path: &str) -> Vec<IgnoreRule> {
    let path = path.trim_matches('/');
    if path.is_empty() {
        return Vec::new();
    }
    let mut rules = vec![IgnoreRule::File(format!("/{}", escape_glob(path)))];
    let (folder, name) = match path.rsplit_once('/') {
        Some((folder, name)) => (Some(folder), name),
        None => (None, path),
    };
    if let Some((stem, extension)) = name.rsplit_once('.')
        && !stem.is_empty()
        && !extension.is_empty()
    {
        rules.push(IgnoreRule::Extension(format!(
            "*.{}",
            escape_glob(extension)
        )));
    }
    if let Some(folder) = folder {
        rules.push(IgnoreRule::Folder(format!("/{}/", escape_glob(folder))));
    }
    rules
}

#[cfg_attr(not(windows), allow(dead_code))]
fn escape_glob(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '*' | '?' | '[' | '\\') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    // Trailing spaces are dropped by git unless escaped.
    let trimmed = escaped.trim_end_matches(' ').len();
    let spaces = escaped.len() - trimmed;
    escaped.truncate(trimmed);
    for _ in 0..spaces {
        escaped.push_str("\\ ");
    }
    escaped
}

#[cfg(test)]
mod tests {
    use tenon_model::Head;

    use super::*;

    #[test]
    fn ignore_rules_go_from_file_to_folder() {
        assert_eq!(
            ignore_rules("src/logs/app.log"),
            [
                IgnoreRule::File("/src/logs/app.log".into()),
                IgnoreRule::Extension("*.log".into()),
                IgnoreRule::Folder("/src/logs/".into()),
            ]
        );
        assert_eq!(
            ignore_rules("Makefile"),
            [IgnoreRule::File("/Makefile".into())]
        );
        assert_eq!(ignore_rules(".env"), [IgnoreRule::File("/.env".into())]);
        assert_eq!(
            ignore_rules("a [1]*.txt "),
            [
                IgnoreRule::File("/a \\[1]\\*.txt\\ ".into()),
                IgnoreRule::Extension("*.txt\\ ".into()),
            ]
        );
        assert!(ignore_rules("").is_empty());
    }

    fn entry(path: &str, staged: Option<FileChange>, unstaged: Option<FileChange>) -> StatusEntry {
        StatusEntry {
            path: path.into(),
            staged,
            unstaged,
        }
    }

    #[test]
    fn clean_repository_has_no_rows() {
        let status = RepoStatus {
            head: Head::Branch("main".into()),
            entries: vec![],
        };
        assert!(rows(&status).is_empty());
    }

    #[test]
    fn groups_by_section_and_splits_paths() {
        let status = RepoStatus {
            head: Head::Branch("main".into()),
            entries: vec![
                entry("README.md", None, Some(FileChange::Modified)),
                entry(
                    "src/new.rs",
                    Some(FileChange::Added),
                    Some(FileChange::Modified),
                ),
                entry(
                    "src/old/lib.rs",
                    Some(FileChange::Renamed {
                        from: "lib.rs".into(),
                    }),
                    None,
                ),
            ],
        };
        let rows = rows(&status);
        let summary: Vec<String> = rows
            .iter()
            .map(|row| match row {
                Row::Header { title, count, .. } => format!("# {title} {count}"),
                Row::Change(c) => {
                    format!("{} {} [{}] {}", c.code, c.file_name, c.directory, c.label)
                }
            })
            .collect();
        assert_eq!(
            summary,
            [
                "# Staged 2",
                "A new.rs [src] Added",
                "R lib.rs [src/old] Renamed (was lib.rs)",
                "# Not staged 2",
                "M README.md [] Modified",
                "M new.rs [src] Modified",
            ]
        );
        // The same path appears once per section, with distinct ids.
        let ids: Vec<&str> = rows
            .iter()
            .filter_map(|row| match row {
                Row::Change(c) => Some(c.id.as_str()),
                Row::Header { .. } => None,
            })
            .collect();
        assert!(ids.contains(&"staged:src/new.rs") && ids.contains(&"unstaged:src/new.rs"));
    }
}

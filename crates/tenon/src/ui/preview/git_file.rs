//! A band above a file's diff saying what git knows about it beyond its lines: a mode
//! change, a symbolic link's target, a file kept in Git LFS. A submodule gets the commits
//! it moved over instead of its two-line diff.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div,
};
use tenon_backend::Backend;
use tenon_kit::code::CodeFrame;
use tenon_kit::feedback::EmptyState;
use tenon_kit::foundations::{Badge, Tone};
use tenon_kit::git::CommitLine;
use tenon_kit::preview::{FactRow, PaneLabel, Transition};
use tenon_model::RepoId;

use crate::i18n::fl;
use crate::preview::git_file::{Facts, Mode, SubmoduleCommit};

/// The most commits listed for a submodule, each way.
const MAX_COMMITS: usize = 200;

/// What git says about a file, worked out on the background thread.
pub(crate) struct GitPreview {
    facts: Facts,
    /// A submodule's commits: added and removed, or None when they are not in its
    /// checkout (not initialized, or not fetched).
    commits: Option<Commits>,
}

struct Commits {
    added: Vec<Commit>,
    removed: Vec<Commit>,
}

struct Commit {
    id: SharedString,
    author: SharedString,
    subject: SharedString,
}

/// The preview of the file at `path` whose patch said `facts`. For a submodule that moved,
/// reads the commits in between from its checkout. Runs on a background thread.
pub(super) fn load(
    backend: &dyn Backend,
    repo: RepoId,
    path: &str,
    facts: Facts,
) -> Option<GitPreview> {
    if facts.is_empty() {
        return None;
    }
    let commits = match &facts.submodule {
        Some((Some(old), Some(new))) if old.id != new.id => {
            let log = |range: String| -> Option<Vec<Commit>> {
                let args = [
                    "-C",
                    path,
                    "log",
                    "--no-color",
                    "--format=%H%x1f%an%x1f%s",
                    &format!("--max-count={MAX_COMMITS}"),
                    &range,
                    "--",
                ]
                .map(str::to_owned)
                .to_vec();
                let output = backend
                    .run_git(repo, super::super::repo::next_op_id(), args)
                    .ok()?;
                Some(
                    output
                        .lines()
                        .filter_map(|line| {
                            let mut fields = line.split('\u{1f}');
                            Some(Commit {
                                id: fields.next()?.to_owned().into(),
                                author: fields.next()?.to_owned().into(),
                                subject: fields.next().unwrap_or("").to_owned().into(),
                            })
                        })
                        .collect(),
                )
            };
            match (
                log(format!("{}..{}", old.id, new.id)),
                log(format!("{}..{}", new.id, old.id)),
            ) {
                (Some(added), Some(removed)) => Some(Commits { added, removed }),
                _ => None,
            }
        }
        _ => None,
    };
    Some(GitPreview { facts, commits })
}

/// The file's diff under its band; a submodule's commits instead of its diff.
pub(super) fn with_diff(preview: &GitPreview, diff: AnyElement, _: &App) -> AnyElement {
    let body = match &preview.facts.submodule {
        Some(_) => submodule_commits(preview),
        None => diff,
    };
    band(&preview.facts)
        .into_iter()
        .fold(CodeFrame::new("git-facts"), CodeFrame::band)
        .body(body)
        .into_any_element()
}

/// One line per thing worth saying.
fn band(facts: &Facts) -> Vec<FactRow> {
    let text = |text: String| Some(SharedString::from(text));
    let mut lines = Vec::new();

    if let Some((old, new)) = facts.mode_change() {
        let note = match (old, new) {
            (_, Mode::Executable) => Some(fl!("preview-now-executable")),
            (Mode::Executable, _) => Some(fl!("preview-no-longer-executable")),
            _ => None,
        };
        let row = FactRow::new(fl!("preview-mode"))
            .value(Transition::new(text(old.octal()), text(new.octal())).mono(true));
        lines.push(match note {
            Some(note) => row.badge(Badge::new(note).tone(Tone::Warning).small()),
            None => row,
        });
    }

    if let Some((old, new)) = &facts.link {
        lines.push(FactRow::new(fl!("preview-symlink")).value(
            Transition::new(old.clone().map(Into::into), new.clone().map(Into::into)).mono(true),
        ));
    }

    if let Some((old, new)) = &facts.lfs {
        let size = |pointer: &Option<crate::preview::git_file::LfsPointer>| {
            pointer
                .as_ref()
                .map(|pointer| SharedString::from(crate::text::file_size(pointer.size)))
        };
        let oid = new
            .as_ref()
            .or(old.as_ref())
            .map(|pointer| pointer.oid.chars().take(12).collect::<String>());
        lines.push(
            FactRow::new(fl!("preview-lfs")).value(
                h_flex()
                    .gap_2()
                    .child(Transition::new(size(old), size(new)))
                    .children(
                        oid.map(|oid| Transition::value(format!("sha256:{oid}…")).mono(true)),
                    ),
            ),
        );
    }

    if let Some((old, new)) = &facts.submodule {
        let short = |commit: &SubmoduleCommit| {
            SharedString::from(commit.id.chars().take(10).collect::<String>())
        };
        let dirty = new.as_ref().is_some_and(|commit| commit.dirty);
        let row = FactRow::new(fl!("preview-submodule"))
            .value(Transition::new(old.as_ref().map(short), new.as_ref().map(short)).mono(true));
        lines.push(if dirty {
            row.badge(
                Badge::new(fl!("preview-submodule-dirty"))
                    .tone(Tone::Warning)
                    .small(),
            )
        } else {
            row
        });
    }
    lines
}

/// A submodule's commits between its old and new commit.
fn submodule_commits(preview: &GitPreview) -> AnyElement {
    let Some(commits) = &preview.commits else {
        let moved =
            matches!(&preview.facts.submodule, Some((Some(old), Some(new))) if old.id != new.id);
        let text = if moved {
            fl!("preview-submodule-commits-missing")
        } else {
            fl!("preview-submodule-no-move")
        };
        return EmptyState::line("submodule-commits-none", text).into_any_element();
    };
    let section =
        |title: String, list: &[Commit], kind: &'static str, letter: &'static str, tone: Tone| {
            v_flex()
                .child(PaneLabel::new(title))
                .children(list.iter().enumerate().map(|(ix, commit)| {
                    CommitLine::new(ElementId::named_usize(kind, ix), commit.subject.clone())
                        .leading(Badge::new(letter).tone(tone).small())
                        .sha(commit.id.clone())
                        .sha_length(10)
                        .author(commit.author.clone())
                }))
        };
    let mut body = v_flex().pb_3();
    if !commits.added.is_empty() {
        body = body.child(section(
            fl!("preview-submodule-added", count = commits.added.len()),
            &commits.added,
            "submodule-added",
            "+",
            Tone::Success,
        ));
    }
    if !commits.removed.is_empty() {
        body = body.child(section(
            fl!("preview-submodule-removed", count = commits.removed.len()),
            &commits.removed,
            "submodule-removed",
            "−",
            Tone::Danger,
        ));
    }
    div()
        .id("submodule-commits")
        .size_full()
        .overflow_y_scroll()
        .child(body)
        .into_any_element()
}

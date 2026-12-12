//! A band above a file's diff saying what git knows about it beyond its lines: a mode
//! change, a symbolic link's target, a file kept in Git LFS. A submodule gets the commits
//! it moved over instead of its two-line diff.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _, rems,
};
use tenon_backend::Backend;
use tenon_model::RepoId;

use crate::i18n::fl;
use crate::preview::git_file::{Facts, Mode, SubmoduleCommit};
use crate::ui::theme::TenonColors;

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
pub(super) fn with_diff(preview: &GitPreview, diff: AnyElement, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let band = band(&preview.facts, cx);
    let body = match &preview.facts.submodule {
        Some(_) => submodule_commits(preview, cx),
        None => diff,
    };
    v_flex()
        .size_full()
        .min_h_0()
        .child(
            v_flex()
                .flex_none()
                .px_4()
                .py_2()
                .gap_1p5()
                .border_b_1()
                .border_color(theme.border)
                .text_sm()
                .children(band),
        )
        .child(v_flex().flex_1().min_h_0().size_full().child(body))
        .into_any_element()
}

/// One line per thing worth saying.
fn band(facts: &Facts, cx: &App) -> Vec<AnyElement> {
    let theme = cx.theme();
    let colors = TenonColors::get(cx);
    let mono = theme.mono_font_family.clone();
    let code = |text: String| {
        div()
            .font_family(mono.clone())
            .text_xs()
            .px_1()
            .rounded(gpui_kit::px(3.))
            .bg(theme.muted)
            .child(text)
    };
    let line = || h_flex().gap_2().items_center().flex_wrap();
    let label = |text: String| div().text_color(theme.muted_foreground).child(text);
    let arrow = || div().text_color(theme.muted_foreground).child("→");
    let mut lines = Vec::new();

    if let Some((old, new)) = facts.mode_change() {
        let note = match (old, new) {
            (_, Mode::Executable) => Some(fl!("preview-now-executable")),
            (Mode::Executable, _) => Some(fl!("preview-no-longer-executable")),
            _ => None,
        };
        lines.push(
            line()
                .child(label(fl!("preview-mode")))
                .child(code(old.octal()))
                .child(arrow())
                .child(code(new.octal()))
                .when_some(note, |line, note| {
                    line.child(crate::ui::style::status_badge(colors.modified, 0.16).child(note))
                })
                .into_any_element(),
        );
    }

    if let Some((old, new)) = &facts.link {
        let row = line().child(label(fl!("preview-symlink")));
        let row = match (old, new) {
            (Some(old), Some(new)) => row
                .child(code(old.clone()))
                .child(arrow())
                .child(code(new.clone())),
            (None, Some(target)) | (Some(target), None) => row.child(code(target.clone())),
            (None, None) => row,
        };
        lines.push(row.into_any_element());
    }

    if let Some((old, new)) = &facts.lfs {
        let size = |pointer: &Option<crate::preview::git_file::LfsPointer>| {
            pointer
                .as_ref()
                .map(|pointer| crate::text::file_size(pointer.size))
        };
        let row = line().child(label(fl!("preview-lfs")));
        let row = match (size(old), size(new)) {
            (Some(old), Some(new)) if old != new => row.child(old).child(arrow()).child(new),
            (_, Some(size)) | (Some(size), None) => row.child(size),
            (None, None) => row,
        };
        let oid = new
            .as_ref()
            .or(old.as_ref())
            .map(|pointer| pointer.oid.chars().take(12).collect::<String>());
        lines.push(
            row.when_some(oid, |row, oid| row.child(code(format!("sha256:{oid}…"))))
                .into_any_element(),
        );
    }

    if let Some((old, new)) = &facts.submodule {
        let short = |commit: &SubmoduleCommit| commit.id.chars().take(10).collect::<String>();
        let row = line().child(label(fl!("preview-submodule")));
        let row = match (old, new) {
            (Some(old), Some(new)) if old.id != new.id => row
                .child(code(short(old)))
                .child(arrow())
                .child(code(short(new))),
            (_, Some(commit)) | (Some(commit), None) => row.child(code(short(commit))),
            (None, None) => row,
        };
        let dirty = new.as_ref().is_some_and(|commit| commit.dirty);
        lines.push(
            row.when(dirty, |row| {
                row.child(
                    crate::ui::style::status_badge(colors.modified, 0.16)
                        .child(fl!("preview-submodule-dirty")),
                )
            })
            .into_any_element(),
        );
    }
    lines
}

/// A submodule's commits between its old and new commit.
fn submodule_commits(preview: &GitPreview, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let colors = TenonColors::get(cx);
    let Some(commits) = &preview.commits else {
        let moved =
            matches!(&preview.facts.submodule, Some((Some(old), Some(new))) if old.id != new.id);
        let text = if moved {
            fl!("preview-submodule-commits-missing")
        } else {
            fl!("preview-submodule-no-move")
        };
        return crate::ui::style::centered_text(text, theme);
    };
    let mono = theme.mono_font_family.clone();
    let section = |title: String, list: &[Commit], letter: &'static str, color| {
        v_flex()
            .child(
                div()
                    .px_4()
                    .pt_3()
                    .pb_1()
                    .text_xs()
                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                    .text_color(theme.muted_foreground)
                    .child(title),
            )
            .children(list.iter().map(|commit| {
                h_flex()
                    .h(rems(1.75))
                    .px_4()
                    .gap_3()
                    .text_sm()
                    .child(crate::ui::style::status_badge(color, 0.16).child(letter))
                    .child(
                        div()
                            .flex_none()
                            .font_family(mono.clone())
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(commit.id.chars().take(10).collect::<String>()),
                    )
                    .child(div().min_w_0().truncate().child(commit.subject.clone()))
                    .child(
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(commit.author.clone()),
                    )
            }))
    };
    let mut body = v_flex().pb_3();
    if !commits.added.is_empty() {
        body = body.child(section(
            fl!("preview-submodule-added", count = commits.added.len()),
            &commits.added,
            "+",
            colors.added,
        ));
    }
    if !commits.removed.is_empty() {
        body = body.child(section(
            fl!("preview-submodule-removed", count = commits.removed.len()),
            &commits.removed,
            "−",
            colors.deleted,
        ));
    }
    div()
        .id("submodule-commits")
        .size_full()
        .overflow_y_scroll()
        .child(body)
        .into_any_element()
}

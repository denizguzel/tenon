//! Lockfiles as the packages a change added, removed, upgraded or downgraded.

use std::sync::Arc;

use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::{
    AnyElement, App, IntoElement, ParentElement as _, SharedString, Styled as _,
    UniformListScrollHandle, div,
};
use tenon_model::{DiffSides, FileDiff};

use super::data::{Kind as LineKind, Line, change_list};
use crate::i18n::fl;
use crate::preview::lockfile::{self, Kind, MAX_READ_BYTES, PackageChange};
use crate::settings::PreviewMode;

/// A lockfile's package changes, worked out on the background thread.
pub(crate) struct LockfilePreview {
    path: String,
    outcome: Outcome,
}

enum Outcome {
    Changes {
        lines: Arc<Vec<Line>>,
        /// Added, upgraded or downgraded, removed.
        counts: (usize, usize, usize),
    },
    Unreadable {
        old: bool,
        detail: String,
    },
}

/// A lockfile preview on screen; a refresh of the same file keeps its scroll position.
pub(crate) struct LockfileView {
    preview: LockfilePreview,
    scroll: UniformListScrollHandle,
}

impl LockfileView {
    pub(super) fn new(preview: LockfilePreview, previous: Option<&LockfileView>) -> Self {
        let scroll = previous
            .filter(|previous| previous.preview.path == preview.path)
            .map_or_else(UniformListScrollHandle::new, |previous| {
                previous.scroll.clone()
            });
        Self { preview, scroll }
    }
}

/// The package changes between the two versions of `diff`'s lockfile. Runs on a
/// background thread.
pub(super) fn load(diff: &FileDiff, kind: Kind, sides: DiffSides) -> Option<LockfilePreview> {
    if [&sides.old, &sides.new]
        .into_iter()
        .flatten()
        .any(|bytes| bytes.len() > MAX_READ_BYTES)
        || (sides.old.is_none() && sides.new.is_none())
    {
        return None;
    }
    let read = |bytes: &Option<Vec<u8>>| {
        bytes.as_ref().map_or(Ok(Default::default()), |bytes| {
            lockfile::packages(kind, &String::from_utf8_lossy(bytes))
        })
    };
    let direct: std::collections::BTreeSet<String> = [&sides.old, &sides.new]
        .into_iter()
        .flatten()
        .flat_map(|bytes| lockfile::direct(kind, &String::from_utf8_lossy(bytes)))
        .collect();
    let outcome = match (read(&sides.old), read(&sides.new)) {
        (Err(detail), _) => Outcome::Unreadable { old: true, detail },
        (_, Err(detail)) => Outcome::Unreadable { old: false, detail },
        (Ok(old), Ok(new)) => {
            let mut changes = lockfile::changes(&old, &new);
            // The project's own dependencies first.
            changes.sort_by_key(|change| !direct.contains(change.name()));
            let mut counts = (0, 0, 0);
            let lines = changes
                .into_iter()
                .map(|change| {
                    let label = Some(SharedString::from(change.name().to_owned()));
                    let is_direct = direct.contains(change.name());
                    match change {
                        PackageChange::Added { version, .. } => {
                            counts.0 += 1;
                            Line {
                                kind: LineKind::Added,
                                label,
                                old: None,
                                new: Some(version.into()),
                                direct: is_direct,
                            }
                        }
                        PackageChange::Removed { version, .. } => {
                            counts.2 += 1;
                            Line {
                                kind: LineKind::Removed,
                                label,
                                old: Some(version.into()),
                                new: None,
                                direct: is_direct,
                            }
                        }
                        PackageChange::Upgraded { old, new, .. } => {
                            counts.1 += 1;
                            Line {
                                kind: LineKind::Upgraded {
                                    major: lockfile::is_major(&old, &new),
                                },
                                label,
                                old: Some(old.into()),
                                new: Some(new.into()),
                                direct: is_direct,
                            }
                        }
                        PackageChange::Downgraded { old, new, .. } => {
                            counts.1 += 1;
                            Line {
                                kind: LineKind::Downgraded,
                                label,
                                old: Some(old.into()),
                                new: Some(new.into()),
                                direct: is_direct,
                            }
                        }
                    }
                })
                .collect();
            Outcome::Changes {
                lines: Arc::new(lines),
                counts,
            }
        }
    };
    Some(LockfilePreview {
        path: diff.path.clone(),
        outcome,
    })
}

/// The lockfile's pane: its text diff, or its package changes.
pub(super) fn with_diff(view: &LockfileView, diff: AnyElement, cx: &App) -> AnyElement {
    let mode = super::mode(false, cx);
    let body = match mode {
        PreviewMode::Changes => diff,
        _ => packages(view, cx),
    };
    super::pane(
        mode,
        &[
            (PreviewMode::Changes, fl!("preview-changes")),
            (PreviewMode::Preview, fl!("preview-packages")),
        ],
        body,
        cx,
    )
}

fn packages(view: &LockfileView, cx: &App) -> AnyElement {
    let theme = cx.theme();
    match &view.preview.outcome {
        Outcome::Unreadable { old, detail } => {
            let message = if *old {
                fl!("preview-unreadable-lockfile-old")
            } else {
                fl!("preview-unreadable-lockfile-new")
            };
            v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_2()
                .p_6()
                .text_sm()
                .child(div().text_color(theme.foreground).child(message))
                .child(
                    div()
                        .font_family(theme.mono_font_family.clone())
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(detail.clone()),
                )
                .into_any_element()
        }
        Outcome::Changes { lines, .. } if lines.is_empty() => {
            super::super::style::centered_text(fl!("preview-same-packages"), theme)
        }
        Outcome::Changes {
            lines,
            counts: (added, updated, removed),
        } => {
            let summary = fl!(
                "preview-package-counts",
                added = added,
                updated = updated,
                removed = removed
            );
            change_list("lockfile-changes", lines, &view.scroll, summary, None, cx)
        }
    }
}

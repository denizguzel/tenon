//! Compares a commit with `HEAD` or with the working tree: every changed file in one diff,
//! in a large dialog.

use gpui_kit::component::{ActiveTheme as _, WindowExt as _, diff::DiffState, v_flex};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div, prelude::FluentBuilder as _, px,
};
use tenon_kit::feedback::EmptyState;
use tenon_model::{CommitId, DiffOptions};

use super::diff_settings;
use super::diff_view::{self, ParsedPatch};
use super::repo::{RepoHandle, next_op_id};
use crate::i18n::fl;
use crate::text;

/// Larger diffs are not shown; they would freeze the window.
const MAX_PATCH_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum CompareWith {
    Head,
    WorkingTree,
    /// Another commit; the diff goes from the first commit to this one.
    Commit(CommitId),
    /// The first commit is a checkpoint, this one the worktree as it is now.
    Checkpoint(CommitId),
}

pub(super) fn open(
    repo: RepoHandle,
    id: CommitId,
    with: CompareWith,
    window: &mut Window,
    cx: &mut App,
) {
    let short = id.short(7).to_owned();
    let viewport = window.viewport_size();
    let width = viewport.width * 0.9;
    let height = (viewport.height - px(128.)).max(px(320.));
    let title = SharedString::from(match &with {
        CompareWith::Head => fl!("compare-head-title", commit = short.as_str()),
        CompareWith::WorkingTree => fl!("compare-worktree-title", commit = short.as_str()),
        CompareWith::Commit(other) => fl!(
            "compare-commits-title",
            commit = short.as_str(),
            other = other.short(7)
        ),
        CompareWith::Checkpoint(_) => fl!("checkpoint-changes-title"),
    });
    let view = cx.new(|cx| CompareView::new(repo, id, with, cx));
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title(title.clone())
            .w(width)
            .max_w(width)
            .margin_top(px(24.))
            .child(div().h(height).child(view.clone()))
    });
}

enum Shown {
    Loading,
    Text,
    Same,
    TooLarge,
    Failed(String),
}

/// What git answered, read on the background thread.
enum Compared {
    Same,
    TooLarge,
    Text(Result<ParsedPatch, String>),
}

struct CompareView {
    repo: RepoHandle,
    id: CommitId,
    with: CompareWith,
    diff: Entity<DiffState>,
    /// The keyboard's line cursor in the diff.
    diff_keys: diff_view::DiffKeys,
    shown: Shown,
    /// The options the shown diff was made with.
    options: DiffOptions,
    _settings: Subscription,
}

impl CompareView {
    fn new(repo: RepoHandle, id: CommitId, with: CompareWith, cx: &mut Context<Self>) -> Self {
        let settings = cx.observe_global::<diff_settings::DiffSettings>(|this, cx| {
            if diff_view::follow_settings(&this.diff, &mut this.options, cx) {
                this.load(cx);
            }
            cx.notify();
        });
        let mut this = Self {
            repo,
            id,
            with,
            diff: diff_view::new_state(cx),
            diff_keys: diff_view::DiffKeys::default(),
            shown: Shown::Loading,
            options: diff_settings::options(cx),
            _settings: settings,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let options = &self.options;
        let mut args: Vec<String> = ["diff", "--no-color", "--no-ext-diff", "--find-renames"]
            .map(str::to_owned)
            .into();
        args.push(format!("--unified={}", options.context_lines));
        if options.ignore_whitespace {
            args.push("--ignore-all-space".to_owned());
        }
        args.push(self.id.0.clone());
        match &self.with {
            CompareWith::Head => args.push("HEAD".to_owned()),
            CompareWith::WorkingTree => {}
            CompareWith::Commit(other) | CompareWith::Checkpoint(other) => {
                args.push(other.0.clone());
            }
        }
        args.push("--".to_owned());
        let op = next_op_id();
        let task = self.repo.call(cx, move |backend, repo| {
            let patch = backend.run_git(repo, op, args)?;
            Ok(if patch.trim().is_empty() {
                Compared::Same
            } else if patch.len() > MAX_PATCH_BYTES {
                Compared::TooLarge
            } else {
                Compared::Text(ParsedPatch::parse(patch))
            })
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.shown = match result {
                    Ok(Compared::Same) => Shown::Same,
                    Ok(Compared::TooLarge) => Shown::TooLarge,
                    Ok(Compared::Text(Ok(ParsedPatch { files, lines }))) => {
                        this.diff_keys.set_patch(lines, false);
                        this.diff.update(cx, |state, cx| state.set_files(files, cx));
                        Shown::Text
                    }
                    Ok(Compared::Text(Err(error))) => Shown::Failed(error),
                    Err(error) => Shown::Failed(text::error(&error)),
                };
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for CompareView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let centered = |message: String| -> AnyElement {
            EmptyState::line("compare-notice", message).into_any_element()
        };
        let body = match &self.shown {
            Shown::Loading => div().into_any_element(),
            // Several files: their headers stay.
            Shown::Text => {
                let diff = diff_view::diff(&self.diff, cx).header_visible(true);
                diff_view::keyboard(diff, &self.diff_keys, &self.diff, window, cx)
                    .into_any_element()
            }
            Shown::Same if matches!(self.with, CompareWith::Checkpoint(_)) => {
                centered(fl!("checkpoint-same"))
            }
            Shown::Same => centered(fl!("compare-same")),
            Shown::TooLarge => centered(fl!("diff-too-large-title")),
            Shown::Failed(message) => centered(message.clone()),
        };
        let files = self.diff.read(cx).files().len();
        let title = div()
            .text_xs()
            .text_color(muted)
            .when(matches!(self.shown, Shown::Text), |this| {
                this.child(fl!("commit-detail-files", count = files))
            });
        v_flex()
            .size_full()
            .child(diff_view::header(
                title,
                super::diff_toolbar::DiffToolbar::new(&self.diff, &self.diff_keys).kind(
                    if matches!(self.shown, Shown::Text) {
                        crate::diff_toolbar::PaneKind::Text
                    } else {
                        crate::diff_toolbar::PaneKind::Opaque
                    },
                ),
                &self.diff_keys,
                cx,
            ))
            .child(div().flex_1().min_h_0().child(body))
    }
}

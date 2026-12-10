//! Compares a commit with `HEAD` or with the working tree: every changed file in one diff,
//! in a large dialog.

use gpui_kit::component::{
    ActiveTheme as _, WindowExt as _,
    diff::{Diff, DiffFile, DiffState},
};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window, div, px,
};
use tenon_model::CommitId;

use super::diff_settings;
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

struct CompareView {
    diff: Entity<DiffState>,
    shown: Shown,
}

impl CompareView {
    fn new(repo: RepoHandle, id: CommitId, with: CompareWith, cx: &mut Context<Self>) -> Self {
        let options = diff_settings::options(cx);
        let mut args: Vec<String> = ["diff", "--no-color", "--no-ext-diff", "--find-renames"]
            .map(str::to_owned)
            .into();
        args.push(format!("--unified={}", options.context_lines));
        if options.ignore_whitespace {
            args.push("--ignore-all-space".to_owned());
        }
        args.push(id.0.clone());
        match with {
            CompareWith::Head => args.push("HEAD".to_owned()),
            CompareWith::WorkingTree => {}
            CompareWith::Commit(other) => args.push(other.0),
        }
        args.push("--".to_owned());
        let op = next_op_id();
        let task = repo.call(cx, move |backend, repo| backend.run_git(repo, op, args));
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.shown = match result {
                    Ok(patch) if patch.trim().is_empty() => Shown::Same,
                    Ok(patch) if patch.len() > MAX_PATCH_BYTES => Shown::TooLarge,
                    Ok(patch) => match DiffFile::parse(&patch) {
                        Ok(files) => {
                            this.diff.update(cx, |state, cx| state.set_files(files, cx));
                            Shown::Text
                        }
                        Err(error) => Shown::Failed(format!("{error}")),
                    },
                    Err(error) => Shown::Failed(text::error(&error)),
                };
                cx.notify();
            });
        })
        .detach();
        Self {
            diff: cx.new(|cx| DiffState::new(Vec::<DiffFile>::new(), cx)),
            shown: Shown::Loading,
        }
    }
}

impl Render for CompareView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let centered = |message: String| -> AnyElement {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .p_4()
                .text_sm()
                .text_color(muted)
                .child(message)
                .into_any_element()
        };
        match &self.shown {
            Shown::Loading => div().into_any_element(),
            Shown::Text => Diff::new(&self.diff)
                .change_indicator(diff_settings::change_indicator(cx))
                .syntax_highlight(diff_settings::get(cx).syntax_highlight)
                .soft_wrap(diff_settings::get(cx).wrap_lines)
                .size_full()
                .into_any_element(),
            Shown::Same => centered(fl!("compare-same")),
            Shown::TooLarge => centered(fl!("diff-too-large-title")),
            Shown::Failed(message) => centered(message.clone()),
        }
    }
}

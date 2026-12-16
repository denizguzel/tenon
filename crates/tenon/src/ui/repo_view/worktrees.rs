//! The Worktrees overview: every worktree of the repository at a glance, kept up to date
//! while it is open. Made for watching several coding agents, each in its own worktree:
//! which branch, how many files changed, how far from the upstream, the last commit.

use std::time::Duration;

use gpui_kit::component::{ActiveTheme as _, StyledExt as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, AppContext as _, ClickEvent, Context, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity,
    Window, div, prelude::FluentBuilder as _, px,
};
use tenon_kit::controls::ActionButton;
use tenon_kit::dialog::DialogFooter;
use tenon_kit::feedback::{Banner, Kind};
use tenon_kit::foundations::{Badge, Tone};
use tenon_kit::git::{AheadBehind, DiffStat};
use tenon_kit::layout::Card;
use tenon_model::WorktreeStatus;

use super::{RepoView, RepoViewEvent};
use crate::i18n::fl;
use crate::ui::dialogs;
use crate::ui::icons::Ph;
use crate::ui::repo::RepoHandle;

/// How often the overview is read again while it is open.
const REFRESH: Duration = Duration::from_millis(1500);

struct Overview {
    handle: RepoHandle,
    repo_view: WeakEntity<RepoView>,
    /// `None` until the first answer.
    worktrees: Option<Vec<WorktreeStatus>>,
    _refresh: Task<()>,
}

impl RepoView {
    /// Opens the Worktrees overview.
    pub(in crate::ui) fn show_worktrees(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let handle = self.handle.clone();
        let repo_view = cx.weak_entity();
        let view = cx.new(|cx| Overview::new(handle, repo_view, cx));
        window.open_dialog(cx, move |dialog, _, cx| {
            dialog
                .title(dialogs::heading_with(
                    Ph::SquaresFour,
                    fl!("worktrees-title"),
                    Some(fl!("worktrees-hint").into()),
                    cx,
                ))
                .w(crate::ui::theme::zoomed(760., cx))
                .child(view.clone())
                .footer(DialogFooter::close(fl!("dialog-close")))
        });
    }
}

impl RepoView {
    /// The main worktree when this tab shows a linked one, with its folder's name.
    fn main_worktree(&self) -> Option<(&tenon_model::WorktreeInfo, &str)> {
        let worktrees = &self.refs.as_ref()?.worktrees;
        let current = worktrees.iter().find(|worktree| worktree.is_current)?;
        if current.is_main {
            return None;
        }
        let main = worktrees.iter().find(|worktree| worktree.is_main)?;
        let name = main
            .path
            .trim_end_matches(['/', '\\'])
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&main.path);
        Some((main, name))
    }

    /// The repository this tab's worktree belongs to, when it is a linked worktree; the
    /// tab shows it before its own name.
    pub(in crate::ui) fn main_repo_name(&self) -> Option<String> {
        self.main_worktree().map(|(_, name)| name.to_owned())
    }

    /// A band across the top of a linked worktree's tab: that it is one, of which
    /// repository, and the way there. Nothing else tells the two apart at a glance.
    pub(super) fn render_worktree_band(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (main, name) = self.main_worktree()?;
        let muted = cx.theme().muted_foreground;
        let main_path = crate::paths::from_backend(self.handle.distro.as_deref(), &main.path);
        let message = h_flex()
            .gap_2()
            .child(
                div()
                    .flex_none()
                    .font_medium()
                    .child(fl!("worktree-band", repo = name)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(muted)
                    .child(main.path.clone()),
            );
        Some(
            Banner::new("worktree-band", Kind::Info, message)
                .icon(Ph::TreeStructure)
                .action(
                    ActionButton::outline("worktree-band-main", fl!("worktree-band-open-main"))
                        .small()
                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                            cx.emit(RepoViewEvent::Switch(main_path.clone()));
                        })),
                )
                .action(
                    ActionButton::ghost("worktree-band-all", fl!("worktree-band-all"))
                        .small()
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.show_worktrees(window, cx);
                        })),
                )
                .into_any_element(),
        )
    }
}

impl Overview {
    fn new(handle: RepoHandle, repo_view: WeakEntity<RepoView>, cx: &mut Context<Self>) -> Self {
        // Reads again and again until the dialog (and with it this view) is gone.
        let refresh = cx.spawn(async move |this, cx| {
            loop {
                let Ok(task) = this.update(cx, |this, cx| {
                    this.handle
                        .call(cx, |backend, repo| backend.worktrees(repo))
                }) else {
                    break;
                };
                let result = task.await;
                let updated = this.update(cx, |this, cx| {
                    if let Ok(worktrees) = result
                        && this.worktrees.as_ref() != Some(&worktrees)
                    {
                        this.worktrees = Some(worktrees);
                        cx.notify();
                    }
                });
                if updated.is_err() {
                    break;
                }
                cx.background_executor().timer(REFRESH).await;
            }
        });
        Self {
            handle,
            repo_view,
            worktrees: None,
            _refresh: refresh,
        }
    }

    /// One worktree as a card: its branch, how far from the upstream, its changes and
    /// Switch in the header; its folder and last commit below.
    fn render_row(
        &self,
        ix: usize,
        worktree: &WorktreeStatus,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let (muted, current_fill, radius) =
            (theme.muted_foreground, theme.list_active, theme.radius_lg);
        let info = &worktree.info;
        let name = match (&info.branch, &info.head) {
            (Some(branch), _) => branch.clone(),
            (None, Some(head)) => fl!("head-detached-short", commit = head.short(7)),
            (None, None) => info.path.clone(),
        };
        let icon = match (info.missing, info.locked) {
            (true, _) => Ph::FolderDashed,
            (false, true) => Ph::FolderLock,
            (false, false) => Ph::Folder,
        };
        let changes = match worktree.uncommitted {
            Some(0) => div()
                .text_xs()
                .text_color(muted)
                .child(fl!("worktrees-clean"))
                .into_any_element(),
            Some(count) => Badge::new(fl!("worktrees-changes", count = count))
                .tone(Tone::Warning)
                .small()
                .into_any_element(),
            None => div()
                .text_xs()
                .text_color(muted)
                .child(fl!("worktree-missing"))
                .into_any_element(),
        };
        // Lines of tracked files only: untracked ones are not counted.
        let lines = worktree
            .lines
            .filter(|lines| lines.added > 0 || lines.removed > 0)
            .map(|lines| DiffStat::new(lines.added as usize, lines.removed as usize));
        let (ahead, behind) = worktree
            .upstream
            .as_ref()
            .map(|upstream| (upstream.ahead.unwrap_or(0), upstream.behind.unwrap_or(0)))
            .unwrap_or_default();
        let ui_path = crate::paths::from_backend(self.handle.distro.as_deref(), &info.path);
        let repo_view = self.repo_view.clone();
        let commit = worktree.last_commit.as_ref().map(|commit| {
            h_flex()
                .gap_1p5()
                .min_w_0()
                .child(div().min_w_0().truncate().child(commit.summary.clone()))
                .child(
                    div()
                        .flex_none()
                        .child(crate::ui::start::age_text(commit.author.time)),
                )
        });
        let trailing = h_flex()
            .gap_2()
            .when(info.is_current, |this| {
                this.child(
                    Badge::new(fl!("worktrees-current"))
                        .tone(Tone::Accent)
                        .small(),
                )
            })
            .child(AheadBehind::new(ahead, behind))
            .children(lines)
            .child(changes)
            .child(
                ActionButton::outline(("worktree-open", ix), fl!("worktrees-open"))
                    .xsmall()
                    .disabled(info.is_current || info.missing)
                    .on_click(move |_: &ClickEvent, window, cx| {
                        let path = ui_path.clone();
                        let _ = repo_view.update(cx, |_, cx| cx.emit(RepoViewEvent::Switch(path)));
                        window.close_dialog(cx);
                    }),
            );
        let card = Card::new().title(name).icon(icon).trailing(trailing).child(
            h_flex()
                .px_3()
                .py_2()
                .gap_3()
                .text_xs()
                .text_color(muted)
                .child(
                    div()
                        .flex_none()
                        .max_w_1_2()
                        .truncate()
                        .child(info.path.clone()),
                )
                .children(commit),
        );
        // The worktree shown in this tab stands out.
        div()
            .rounded(radius)
            .when(info.is_current, |this| this.bg(current_fill))
            .child(card)
            .into_any_element()
    }
}

impl Render for Overview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<AnyElement> = match self.worktrees.clone() {
            Some(worktrees) => worktrees
                .iter()
                .enumerate()
                .map(|(ix, worktree)| self.render_row(ix, worktree, cx))
                .collect(),
            None => Vec::new(),
        };
        v_flex()
            .id("worktrees-overview")
            .gap_2()
            .min_h(px(120.))
            .max_h(px(480.))
            .overflow_y_scroll()
            .children(rows)
    }
}

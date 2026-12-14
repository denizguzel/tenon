//! The context menu of a commit row: the commit's refs, the quick actions of Interactive
//! Rebase and everything that can be done with the commit itself.

use crate::ui::icons::Ph;
use gpui_kit::component::{
    Icon,
    menu::{PopupMenu, PopupMenuItem},
};
use gpui_kit::{App, Context, Entity, Window, prelude::FluentBuilder as _};
use tenon_model::{CommitId, Operation, ResetMode};

use super::{CopyCommitInfo, HistoryView, Selected, dialogs};
use crate::commits;
use crate::i18n::fl;

/// The context menu of the commit `id`.
pub(super) fn commit_menu(
    menu: PopupMenu,
    id: CommitId,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
    view: &Entity<HistoryView>,
) -> PopupMenu {
    let compare_selected = compare_selected_item(view, &id, cx);
    let open_in_browser = open_in_browser_item(view, &id, cx);
    let bisect_items = view.read(cx).bisecting.then(|| bisect_items(view, &id));
    let rebase_menu = rebase_submenu(view, &id, cx);
    let head = crate::ui::repo_view::head_name(view.read(cx).refs.as_ref());
    let is_head_commit = view.read(cx).head_commit.as_ref() == Some(&id);
    let menu = ref_submenus(menu, view, &id, window, cx);
    let (rebase_view, rebase_id) = (view.clone(), id.clone());
    menu.item(new_branch_item(view, &id))
        .item(new_tag_item(view, &id))
        .submenu_with_icon(
            Some(Icon::new(Ph::List)),
            fl!("menu-commit-interactive-rebase-submenu"),
            window,
            cx,
            move |sub, _, _| {
                rebase_menu(sub.item(interactive_rebase_item(&rebase_view, &rebase_id)))
            },
        )
        .separator()
        .item(operation_item(
            view,
            Ph::Check,
            fl!("menu-commit-checkout"),
            Operation::Checkout {
                target: id.0.clone(),
            },
        ))
        // Merging or rebasing the current branch onto its own tip does nothing.
        .when(!is_head_commit, |menu| {
            menu.item(merge_item(view, &id, &head)).item(operation_item(
                view,
                Ph::GitBranch,
                fl!("menu-commit-rebase", head = head.as_str()),
                Operation::Rebase { onto: id.0.clone() },
            ))
        })
        .item(operation_item(
            view,
            Ph::GitCommit,
            fl!("menu-commit-cherry-pick"),
            Operation::CherryPick { id: id.clone() },
        ))
        .item(operation_item(
            view,
            Ph::ArrowCounterClockwise,
            fl!("menu-commit-revert"),
            Operation::Revert { id: id.clone() },
        ))
        .separator()
        .item(save_patch_item(view, &id))
        .item(compare_item(
            view,
            &id,
            fl!("menu-commit-compare-worktree"),
            super::super::compare::CompareWith::WorkingTree,
        ))
        .item(compare_item(
            view,
            &id,
            fl!("menu-commit-compare-head"),
            super::super::compare::CompareWith::Head,
        ))
        .when_some(compare_selected, |menu, item| menu.item(item))
        .separator()
        .when_some(bisect_items, |menu, (good, bad)| {
            menu.item(good).item(bad).separator()
        })
        .item(copy_sha_item(&id))
        .item(copy_info_item(view, &id))
        .item(copy_message_item(view, &id))
        .when_some(open_in_browser, |menu, item| menu.item(item))
        // Moving the branch last, on its own: it can throw work away.
        .separator()
        .submenu_with_icon(
            Some(Icon::new(Ph::ArrowUUpLeft)),
            fl!("menu-commit-reset", head = head.as_str()),
            window,
            cx,
            {
                let (view, id) = (view.clone(), id.clone());
                move |sub, _, _| reset_items(sub, &view, &id)
            },
        )
}

/// An item that runs `operation` (every item has an icon, like the ref submenus).
fn operation_item(
    view: &Entity<HistoryView>,
    icon: Ph,
    label: String,
    operation: Operation,
) -> PopupMenuItem {
    let view = view.clone();
    PopupMenuItem::new(label)
        .icon(icon)
        .on_click(move |_, window, cx| {
            view.read(cx).run(operation.clone(), window, cx);
        })
}

/// "Merge into the current branch…": opens the Merge dialog with this commit picked.
fn merge_item(view: &Entity<HistoryView>, id: &CommitId, head: &str) -> PopupMenuItem {
    let (view, id) = (view.clone(), id.clone());
    PopupMenuItem::new(fl!("menu-commit-merge", head = head))
        .icon(Ph::GitMerge)
        .on_click(move |_, window, cx| {
            let history = view.read(cx);
            let summary = history
                .rows
                .iter()
                .find(|row| row.summary.id == id)
                .map(|row| row.summary.summary.clone());
            let (repo, refs) = (history.repo.clone(), history.refs.clone());
            super::super::merge_dialog::open(repo, refs, Some(id.0.clone()), summary, window, cx);
        })
}

fn new_branch_item(view: &Entity<HistoryView>, id: &CommitId) -> PopupMenuItem {
    let (view, id) = (view.clone(), id.clone());
    PopupMenuItem::new(fl!("menu-commit-new-branch"))
        .icon(Ph::GitBranch)
        .on_click(move |_, window, cx| {
            let history = view.read(cx);
            let (repo, refs) = (history.repo.clone(), history.refs.clone());
            super::super::branch_dialog::open(repo, refs.as_ref(), Some(id.0.clone()), window, cx);
        })
}

fn new_tag_item(view: &Entity<HistoryView>, id: &CommitId) -> PopupMenuItem {
    let (view, id) = (view.clone(), id.clone());
    let short = id.short(7).to_owned();
    PopupMenuItem::new(fl!("menu-commit-new-tag"))
        .icon(Ph::Tag)
        .on_click(move |_, window, cx| {
            let history = view.read(cx);
            let repo = history.repo.clone();
            let remote = history.refs.as_ref().and_then(|refs| {
                refs.remotes
                    .iter()
                    .find(|remote| remote.name == "origin")
                    .or_else(|| refs.remotes.first())
                    .map(|remote| remote.name.clone())
            });
            super::super::tag_dialog::open(repo, id.0.clone(), short.clone(), remote, window, cx);
        })
}

/// The item that opens the Interactive Rebase dialog at `id`.
fn interactive_rebase_item(view: &Entity<HistoryView>, id: &CommitId) -> PopupMenuItem {
    let (view, id) = (view.clone(), id.clone());
    PopupMenuItem::new(fl!("menu-commit-interactive-rebase"))
        .icon(Ph::List)
        .on_click(move |_, window, cx| {
            let repo = view.read(cx).repo.clone();
            crate::ui::rebase::open(repo, id.clone(), window, cx);
        })
}

fn save_patch_item(view: &Entity<HistoryView>, id: &CommitId) -> PopupMenuItem {
    let (view, id) = (view.clone(), id.clone());
    PopupMenuItem::new(fl!("menu-commit-save-patch"))
        .icon(Ph::DownloadSimple)
        .on_click(move |_, window, cx| {
            let repo = view.read(cx).repo.clone();
            super::super::patch::save_commit(repo, id.clone(), window, cx);
        })
}

/// An item that compares `id` with `with`.
fn compare_item(
    view: &Entity<HistoryView>,
    id: &CommitId,
    label: String,
    with: super::super::compare::CompareWith,
) -> PopupMenuItem {
    let (view, id) = (view.clone(), id.clone());
    PopupMenuItem::new(label)
        .icon(Ph::GitDiff)
        .on_click(move |_, window, cx| {
            let repo = view.read(cx).repo.clone();
            super::super::compare::open(repo, id.clone(), with.clone(), window, cx);
        })
}

/// Compare with the selected commit (or, after the right click selected this row, the
/// previously selected one), when it is another commit.
fn compare_selected_item(
    view: &Entity<HistoryView>,
    id: &CommitId,
    cx: &App,
) -> Option<PopupMenuItem> {
    let history = view.read(cx);
    let other = [&history.selected, &history.previous]
        .into_iter()
        .find_map(|selected| match selected {
            Some(Selected::Commit(other)) if other != id => Some(other.clone()),
            _ => None,
        })?;
    Some(compare_item(
        view,
        id,
        fl!("menu-commit-compare-selected", commit = other.short(7)),
        super::super::compare::CompareWith::Commit(other),
    ))
}

/// Opens the commit's page on the hosting service of `origin` (or the first remote).
fn open_in_browser_item(
    view: &Entity<HistoryView>,
    id: &CommitId,
    cx: &App,
) -> Option<PopupMenuItem> {
    let url = view.read(cx).refs.as_ref().and_then(|refs| {
        let remote = refs
            .remotes
            .iter()
            .find(|remote| remote.name == "origin")
            .or(refs.remotes.first())?;
        crate::hosting::commit_url(
            remote.fetch_url.as_deref()?,
            &id.0,
            super::super::host_services(cx),
        )
    })?;
    Some(
        PopupMenuItem::new(fl!("menu-commit-open-in-browser"))
            .icon(Ph::ArrowSquareOut)
            .on_click(move |_, _, cx| cx.open_url(&url)),
    )
}

fn copy_sha_item(id: &CommitId) -> PopupMenuItem {
    let id = id.clone();
    PopupMenuItem::new(fl!("menu-commit-copy-sha"))
        .icon(Ph::Copy)
        .on_click(move |_, window, cx| {
            super::super::copy_to_clipboard(id.0.clone(), window, cx);
        })
}

fn copy_info_item(view: &Entity<HistoryView>, id: &CommitId) -> PopupMenuItem {
    let (view, id) = (view.clone(), id.clone());
    PopupMenuItem::new(fl!("menu-commit-copy-info"))
        .icon(Ph::Copy)
        .action(Box::new(CopyCommitInfo))
        .on_click(move |_, window, cx| {
            if let Some(info) = view.read(cx).info_of(&id) {
                super::super::copy_to_clipboard(info, window, cx);
            }
        })
}

fn copy_message_item(view: &Entity<HistoryView>, id: &CommitId) -> PopupMenuItem {
    let (view, id) = (view.clone(), id.clone());
    PopupMenuItem::new(fl!("menu-commit-copy-message"))
        .icon(Ph::Copy)
        .on_click(move |_, window, cx| {
            if let Some(message) = view.read(cx).message_of(&id) {
                super::super::copy_to_clipboard(message, window, cx);
            }
        })
}

/// The "mark as good" and "mark as bad" items of a running bisect.
fn bisect_items(view: &Entity<HistoryView>, id: &CommitId) -> (PopupMenuItem, PopupMenuItem) {
    let item = |label: String, step: crate::bisect::Step| {
        let (view, id) = (view.clone(), id.clone());
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
            let handle = view.read(cx).repo.clone();
            crate::ui::repo_view::run_bisect(
                handle,
                true,
                view.downgrade(),
                step,
                Some(id.0.clone()),
                window,
                cx,
            );
        })
    };
    (
        item(fl!("bisect-mark-good"), crate::bisect::Step::Good),
        item(fl!("bisect-mark-bad"), crate::bisect::Step::Bad),
    )
}

/// The Soft, Mixed and Hard items of the Reset submenu, the last one in danger colors.
fn reset_items(menu: PopupMenu, view: &Entity<HistoryView>, id: &CommitId) -> PopupMenu {
    let short = id.short(7).to_owned();
    let item = |label: String, mode: ResetMode| {
        let (view, id, short) = (view.clone(), id.clone(), short.clone());
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
            let operation = Operation::Reset {
                target: id.0.clone(),
                mode,
            };
            if mode == ResetMode::Hard {
                let repo = view.read(cx).repo.clone();
                dialogs::confirm(
                    window,
                    cx,
                    fl!("history-reset-hard-title"),
                    fl!("history-reset-hard-description", commit = short.as_str()),
                    fl!("history-reset-hard-ok"),
                    true,
                    move |window, cx| repo.run(operation.clone(), window, cx).detach(),
                );
            } else {
                view.read(cx).run(operation, window, cx);
            }
        })
    };
    menu.item(item(fl!("menu-commit-reset-soft"), ResetMode::Soft))
        .item(item(fl!("menu-commit-reset-mixed"), ResetMode::Mixed))
        .separator()
        .item(item(fl!("menu-commit-reset-hard"), ResetMode::Hard).danger())
}

fn ref_submenus(
    mut menu: PopupMenu,
    view: &Entity<HistoryView>,
    id: &CommitId,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let history = view.read(cx);
    let Some(repo_view) = history.repo_view.upgrade() else {
        return menu;
    };
    let Some(refs) = history.refs.clone() else {
        return menu;
    };
    let labels = history.labels.get(id).cloned().unwrap_or_default();
    let head_branch = match &refs.head {
        tenon_model::Head::Branch(name) => Some(name.clone()),
        _ => None,
    };
    let remotes: Vec<String> = refs.remotes.iter().map(|r| r.name.clone()).collect();
    let mut any = false;
    for label in labels {
        // A local branch's badge also stands for its remote branch at the same commit.
        let names: Vec<(commits::RefKind, String)> = match label.kind {
            commits::RefKind::Head | commits::RefKind::Branch => {
                let mut names = Vec::new();
                if refs.branches.iter().any(|branch| branch.name == label.name) {
                    names.push((commits::RefKind::Branch, label.name.clone()));
                }
                names.extend(
                    label
                        .in_sync_remote
                        .iter()
                        .map(|remote| (commits::RefKind::Remote, remote.clone())),
                );
                names
            }
            commits::RefKind::Remote | commits::RefKind::Tag => vec![(label.kind, label.name)],
            commits::RefKind::Stash => Vec::new(),
        };
        for (kind, name) in names {
            let repo_view = repo_view.clone();
            any = true;
            match kind {
                commits::RefKind::Branch => {
                    let is_head = head_branch.as_deref() == Some(name.as_str());
                    let icon = Some(gpui_kit::component::Icon::new(Ph::GitBranch));
                    menu = menu.submenu_with_icon(
                        icon,
                        name.clone(),
                        window,
                        cx,
                        move |sub, window, cx| {
                            crate::ui::repo_view::branch_menu(
                                sub, &repo_view, &name, is_head, window, cx,
                            )
                        },
                    );
                }
                commits::RefKind::Remote => {
                    let Some(branch) = refs
                        .remote_branches
                        .iter()
                        .find(|branch| format!("{}/{}", branch.remote, branch.name) == name)
                    else {
                        continue;
                    };
                    let (remote, branch) = (branch.remote.clone(), branch.name.clone());
                    let icon = Some(gpui_kit::component::Icon::new(Ph::Cloud));
                    menu = menu.submenu_with_icon(
                        icon,
                        name.clone(),
                        window,
                        cx,
                        move |sub, _, cx| {
                            crate::ui::repo_view::remote_branch_menu(
                                sub, &repo_view, &remote, &branch, cx,
                            )
                        },
                    );
                }
                _ => {
                    let remotes = remotes.clone();
                    let icon = Some(gpui_kit::component::Icon::new(Ph::Tag));
                    menu =
                        menu.submenu_with_icon(icon, name.clone(), window, cx, move |sub, _, _| {
                            crate::ui::repo_view::tag_menu(sub, &repo_view, &name, &remotes)
                        });
                }
            }
        }
    }
    if any { menu.separator() } else { menu }
}

/// The quick actions of the Interactive Rebase submenu for commit `id`, after the item
/// that opens the dialog. Merge and root commits get none: a rebase would flatten or
/// cannot reach them.
fn rebase_submenu(
    view: &Entity<HistoryView>,
    id: &CommitId,
    cx: &App,
) -> impl Fn(PopupMenu) -> PopupMenu + 'static {
    let history = view.read(cx);
    let parents = |id: &CommitId| {
        history
            .rows
            .iter()
            .find(|row| &row.summary.id == id)
            .map(|row| row.summary.parents.clone())
    };
    // `None` outside: a merge (a rebase would flatten it) or a commit not loaded.
    // `Some(None)` is the root commit.
    let parent: Option<Option<CommitId>> =
        parents(id).and_then(|parents| match parents.as_slice() {
            [] => Some(None),
            [parent] => Some(Some(parent.clone())),
            _ => None,
        });
    // Melding into the parent needs the parent to be an ordinary commit too;
    // `Some(None)` is a parent that is the root commit.
    let grandparent: Option<Option<CommitId>> = parent.clone().flatten().and_then(|parent| {
        parents(&parent).and_then(|parents| match parents.as_slice() {
            [] => Some(None),
            [grandparent] => Some(Some(grandparent.clone())),
            _ => None,
        })
    });
    let is_head = history.head_commit.as_ref() == Some(id);
    let view = view.clone();
    let id = id.clone();
    move |menu: PopupMenu| {
        let Some(parent) = parent.clone() else {
            return menu;
        };
        let melds = grandparent.is_some();
        let item = |label: String, quick: crate::ui::rebase::Quick, enabled: bool| {
            let view = view.clone();
            let id = id.clone();
            let parent = parent.clone();
            let grandparent = grandparent.clone();
            PopupMenuItem::new(label)
                .disabled(!enabled)
                .on_click(move |_, window, cx| {
                    let history = view.read(cx);
                    let repo = history.repo.clone();
                    let message = history.message_of(&id).unwrap_or_default();
                    if quick == crate::ui::rebase::Quick::Reword && is_head {
                        // `HEAD`'s message changes in place, with local changes around.
                        dialogs::prompt_message(
                            window,
                            cx,
                            fl!("commit-reword-title"),
                            message,
                            fl!("commit-reword-ok"),
                            move |message, window, cx| {
                                repo.run(Operation::RewordHead { message }, window, cx)
                                    .detach();
                            },
                        );
                        return;
                    }
                    let target = crate::ui::rebase::QuickTarget {
                        commit: id.clone(),
                        parent: parent.clone(),
                        grandparent: grandparent.clone().flatten(),
                        message,
                    };
                    crate::ui::rebase::quick(repo, target, quick, window, cx);
                })
        };
        use crate::ui::rebase::Quick;
        menu.separator()
            .item(item(fl!("menu-commit-quick-reword"), Quick::Reword, true))
            .item(item(fl!("menu-commit-quick-edit"), Quick::Edit, true))
            .item(item(
                fl!("menu-commit-quick-squash"),
                Quick::SquashIntoParent,
                melds,
            ))
            .item(item(
                fl!("menu-commit-quick-fixup"),
                Quick::FixupIntoParent,
                melds,
            ))
            .separator()
            .item(item(fl!("menu-commit-quick-drop"), Quick::Drop, true).danger())
    }
}

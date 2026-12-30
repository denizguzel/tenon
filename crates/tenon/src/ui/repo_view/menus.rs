//! The context menus of the sidebar and History: branches, remotes, tags, stashes,
//! submodules and worktrees.
//!
//! The menus are the kit's [`Menu`]s; callers turn one into a popup with [`Menu::build`].

use crate::ui::icons::Ph;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex};
use gpui_kit::{
    Entity, IntoElement as _, ParentElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};
use tenon_kit::controls::IconButton;
use tenon_kit::foundations::tokens::{icon, width};
use tenon_kit::menu::{Menu, MenuItem};
use tenon_model::{Head, Operation, RefsSnapshot, RemoteInfo, WorktreeInfo};

use super::{RepoView, RepoViewEvent, branch_name, branch_view, local_ref, update_branch_view};
use crate::i18n::fl;
use crate::settings::BranchMark;
use crate::ui::{dialogs, tag_dialog};

/// The first row of a branch's menu: its name and the Pin, Filter and Hide toggles,
/// which leave the menu open.
fn branch_marks_item(path: String, reference: &str, name: &str) -> MenuItem {
    let (reference, label) = (reference.to_owned(), name.to_owned());
    let name = label.clone();
    MenuItem::element(label, move |_, cx| {
        let muted = cx.theme().muted_foreground;
        let marks = branch_view(&path, cx);
        let toggle =
            |id: &'static str, mark: BranchMark, on_icon: Ph, off_icon: Ph, tip: String| {
                let on = marks.has(mark, &reference);
                let (path, reference) = (path.clone(), reference.clone());
                IconButton::new(id, if on { on_icon } else { off_icon }, tip)
                    .selected(on)
                    .stop_propagation()
                    .on_click(move |_, window, cx| {
                        update_branch_view(&path, cx, |view| view.toggle(mark, &reference));
                        window.refresh();
                    })
            };
        h_flex()
            .w_full()
            .min_w(width::SELECT)
            .gap_1()
            .child(Icon::new(Ph::GitBranch).size(icon::SMALL).text_color(muted))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_medium()
                    .child(name.clone()),
            )
            .child(toggle(
                "mark-pinned",
                BranchMark::Pinned,
                Ph::PushPin,
                Ph::PushPin,
                fl!("branch-mark-pinned"),
            ))
            .child(toggle(
                "mark-filtered",
                BranchMark::Filtered,
                Ph::Funnel,
                Ph::Funnel,
                fl!("branch-mark-filtered"),
            ))
            .child(toggle(
                "mark-hidden",
                BranchMark::Hidden,
                Ph::EyeSlash,
                Ph::Eye,
                fl!("branch-mark-hidden"),
            ))
            .into_any_element()
    })
}

/// A menu item that runs `operation` in the repository.
fn run_item(view: &Entity<RepoView>, label: String, operation: Operation) -> MenuItem {
    let view = view.clone();
    MenuItem::new(label).on_click(move |_, window, cx| {
        view.update(cx, |this, cx| this.run(operation.clone(), window, cx));
    })
}

/// Opens the Merge dialog with `rev` picked.
fn open_merge(view: &Entity<RepoView>, rev: &str, window: &mut Window, cx: &mut gpui_kit::App) {
    let this = view.read(cx);
    let (repo, refs) = (this.handle.clone(), this.refs.clone());
    crate::ui::merge_dialog::open(repo, refs, Some(rev.to_owned()), None, window, cx);
}

/// A menu item that opens the Merge dialog with `rev` picked.
fn merge_item(view: &Entity<RepoView>, rev: &str, label: String) -> MenuItem {
    let (view, rev) = (view.clone(), rev.to_owned());
    MenuItem::new(label).on_click(move |_, window, cx| open_merge(&view, &rev, window, cx))
}

/// What a branch's menu needs to know about its upstream.
struct UpstreamInfo {
    /// The branch's upstream, if it has one.
    current: Option<String>,
    /// The remote branches to pick an upstream from.
    remote_branches: Vec<String>,
    /// The upstream the branch can be fast-forwarded to.
    fast_forward: Option<String>,
}

fn upstream_info(refs: Option<&RefsSnapshot>, name: &str, is_head: bool) -> UpstreamInfo {
    let tracked = refs
        .and_then(|refs| refs.branches.iter().find(|branch| branch.name == name))
        .and_then(|branch| branch.upstream.as_ref());
    let current = tracked.map(|upstream| upstream.name.clone());
    // Only behind its upstream, and not checked out: can move forward without a checkout.
    let fast_forward = tracked
        .filter(|upstream| {
            !is_head && upstream.ahead == Some(0) && upstream.behind.is_some_and(|n| n > 0)
        })
        .map(|upstream| upstream.name.clone());
    let remote_branches: Vec<String> = refs
        .map(|refs| {
            refs.remote_branches
                .iter()
                .filter(|branch| branch.name != "HEAD")
                .map(|branch| format!("{}/{}", branch.remote, branch.name))
                .collect()
        })
        .unwrap_or_default();
    UpstreamInfo {
        current,
        remote_branches,
        fast_forward,
    }
}

/// Where Push sends the branch, and the page that opens a pull request from it.
fn push_target(
    refs: Option<&RefsSnapshot>,
    name: &str,
    cx: &gpui_kit::App,
) -> (Option<String>, Option<String>) {
    let target = refs.and_then(|refs| crate::sync::push_default_for(refs, name));
    let url = target.as_ref().and_then(|target| {
        let remote = refs?
            .remotes
            .iter()
            .find(|remote| remote.name == target.target.remote)?;
        crate::hosting::pull_request_url(
            remote.fetch_url.as_deref()?,
            &target.target.branch,
            crate::ui::host_services(cx),
        )
    });
    (target.map(|target| target.target.remote), url)
}

/// "Rename…": asks for the new name, and carries the branch's marks over to it.
fn rename_branch_item(view: &Entity<RepoView>, name: &str) -> MenuItem {
    let view = view.clone();
    let from = name.to_owned();
    MenuItem::new(fl!("menu-rename")).on_click(move |_, window, cx| {
        let handle = view.read(cx).handle.clone();
        let from = from.clone();
        dialogs::prompt(
            window,
            cx,
            fl!("branch-rename-title"),
            None,
            from.clone(),
            fl!("branch-rename-ok"),
            move |to, window, cx| {
                let to = branch_name(&to);
                let operation = Operation::RenameBranch {
                    from: from.clone(),
                    to: to.clone(),
                };
                let task = handle.run(operation, window, cx);
                let (path, from) = (handle.path.to_string(), from.clone());
                cx.spawn(async move |cx| {
                    if task.await {
                        cx.update(|cx| {
                            update_branch_view(&path, cx, |view| {
                                view.rename(&local_ref(&from), &local_ref(&to))
                            })
                        });
                    }
                })
                .detach();
            },
        );
    })
}

/// "Delete": at once with an Undo when nothing would be lost, else after asking.
fn delete_branch_item(view: &Entity<RepoView>, name: &str) -> MenuItem {
    let view = view.clone();
    let name = name.to_owned();
    MenuItem::danger(fl!("menu-delete")).on_click(move |_, window, cx| {
        view.update(cx, |this, cx| this.delete_branch(name.clone(), window, cx));
    })
}

/// "Interactive rebase of HEAD onto the branch".
fn interactive_rebase_item(
    view: &Entity<RepoView>,
    name: &str,
    head: &str,
    cx: &gpui_kit::App,
) -> MenuItem {
    let view = view.clone();
    let target = view
        .read(cx)
        .refs
        .as_ref()
        .and_then(|refs| refs.branches.iter().find(|branch| branch.name == name))
        .map(|branch| branch.target.clone());
    MenuItem::new(fl!(
        "menu-interactive-rebase-onto",
        head = head,
        name = name
    ))
    .disabled(target.is_none())
    .on_click(move |_, window, cx| {
        if let Some(target) = target.clone() {
            let repo = view.read(cx).handle.clone();
            crate::ui::rebase::open(repo, target, window, cx);
        }
    })
}

/// The "Track" submenu: the remote branches to set as upstream, and "Untrack".
fn track_menu(
    view: &Entity<RepoView>,
    branch: &str,
    upstream: Option<&str>,
    remote_branches: &[String],
) -> Menu {
    let set = |label: String, target: Option<String>| {
        let operation = Operation::SetUpstream {
            branch: branch.to_owned(),
            upstream: target,
        };
        run_item(view, label, operation)
    };
    Menu::new()
        .items(remote_branches.iter().map(|remote| {
            set(remote.clone(), Some(remote.clone())).checked(upstream == Some(remote.as_str()))
        }))
        .separator()
        .item(set(fl!("menu-branch-untrack"), None).disabled(upstream.is_none()))
}

/// The sync rows of a branch's menu: fast-forward, pull, push and the pull request page.
fn branch_sync_items(
    view: &Entity<RepoView>,
    name: &str,
    is_head: bool,
    upstream: &UpstreamInfo,
    cx: &gpui_kit::App,
) -> Vec<MenuItem> {
    let (push_remote, pull_request) = push_target(view.read(cx).refs.as_ref(), name, cx);
    let fast_forward = upstream.fast_forward.as_ref().map(|target| {
        run_item(
            view,
            fl!("menu-branch-fast-forward", upstream = target.as_str()),
            Operation::FastForward {
                branch: name.to_owned(),
                upstream: target.clone(),
            },
        )
    });
    let pull = is_head.then(|| {
        let view = view.clone();
        MenuItem::new(fl!("menu-branch-pull")).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| this.pull(window, cx));
        })
    });
    let push = push_remote.map(|remote| {
        let view = view.clone();
        let branch = name.to_owned();
        let rewritten = view
            .read(cx)
            .refs
            .as_ref()
            .is_some_and(|refs| crate::sync::force_push(refs, name).is_some());
        let label = if rewritten {
            fl!("menu-branch-force-push", remote = remote.as_str())
        } else {
            fl!("menu-branch-push", remote = remote.as_str())
        };
        MenuItem::new(label).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| {
                if rewritten {
                    this.force_push_branch(&branch, window, cx);
                } else {
                    this.push_branches(vec![branch.clone()], None, window, cx);
                }
            });
        })
    });
    let pull_request = pull_request.map(|url| {
        MenuItem::new(fl!("menu-branch-pull-request")).on_click(move |_, _, cx| cx.open_url(&url))
    });
    [fast_forward, pull, push, pull_request]
        .into_iter()
        .flatten()
        .collect()
}

/// The menu of a local branch (sidebar, History and References): switch, sync, combine,
/// manage.
pub(in crate::ui) fn branch_menu(
    view: &Entity<RepoView>,
    name: &str,
    is_head: bool,
    cx: &gpui_kit::App,
) -> Menu {
    let head = head_name(view.read(cx).refs.as_ref());
    let new_from = {
        let view = view.clone();
        let start = name.to_owned();
        MenuItem::new(fl!("menu-new-branch")).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| {
                this.new_branch(Some(start.clone()), window, cx)
            });
        })
    };
    let new_worktree = {
        let view = view.clone();
        let branch = name.to_owned();
        MenuItem::new(fl!("menu-branch-worktree"))
            .disabled(is_head)
            .on_click(move |_, window, cx| {
                view.update(cx, |this, cx| {
                    this.add_worktree(Some(branch.clone()), window, cx)
                });
            })
    };
    let upstream = upstream_info(view.read(cx).refs.as_ref(), name, is_head);
    let sync_items = branch_sync_items(view, name, is_head, &upstream, cx);
    let interactive = interactive_rebase_item(view, name, &head, cx);
    let tracking = track_menu(
        view,
        name,
        upstream.current.as_deref(),
        &upstream.remote_branches,
    );
    // Switch to it, sync it, combine it with the current branch, manage it. `Menu::build`
    // drops the separators a missing group leaves behind.
    Menu::new()
        .item(branch_marks_item(
            view.read(cx).handle.path.to_string(),
            &local_ref(name),
            name,
        ))
        .separator()
        .when(!is_head, |menu| {
            menu.item(run_item(
                view,
                fl!("menu-checkout"),
                Operation::Checkout {
                    target: name.to_owned(),
                },
            ))
            .item(new_worktree)
            .separator()
        })
        .items(sync_items)
        .separator()
        .when(!is_head, |menu| {
            menu.item(merge_item(
                view,
                name,
                fl!("menu-merge-into-head", name = name, head = head.as_str()),
            ))
            .item(run_item(
                view,
                fl!("menu-rebase-onto", head = head.as_str(), name = name),
                Operation::Rebase {
                    onto: name.to_owned(),
                },
            ))
            .item(interactive)
            .separator()
        })
        .item(new_from)
        .item(rename_branch_item(view, name))
        .submenu(fl!("menu-branch-track"), tracking)
        .item(copy_name(name))
        .when(!is_head, |menu| {
            menu.separator().item(delete_branch_item(view, name))
        })
}

/// The menu of a remote branch.
pub(in crate::ui) fn remote_branch_menu(
    view: &Entity<RepoView>,
    remote: &str,
    branch: &str,
    cx: &gpui_kit::App,
) -> Menu {
    let full = format!("{remote}/{branch}");
    let delete = {
        let view = view.clone();
        let (remote, branch) = (remote.to_owned(), branch.to_owned());
        let full = full.clone();
        MenuItem::danger(fl!("menu-delete")).on_click(move |_, window, cx| {
            let handle = view.read(cx).handle.clone();
            let (remote, branch) = (remote.clone(), branch.clone());
            dialogs::confirm(
                window,
                cx,
                fl!("branch-delete-title"),
                fl!("branch-delete-remote-description", name = full.as_str()),
                fl!("branch-delete-ok"),
                true,
                move |window, cx| {
                    let operation = Operation::DeleteRemoteBranch {
                        remote: remote.clone(),
                        name: branch.clone(),
                    };
                    handle.run(operation, window, cx).detach();
                },
            );
        })
    };
    // git makes a local branch tracking the remote one when it does not exist yet.
    let worktree = {
        let view = view.clone();
        let branch = branch.to_owned();
        MenuItem::new(fl!("menu-branch-worktree")).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| {
                this.add_worktree(Some(branch.clone()), window, cx)
            });
        })
    };
    let head = head_name(view.read(cx).refs.as_ref());
    Menu::new()
        .item(run_item(
            view,
            fl!("menu-checkout"),
            Operation::Checkout {
                target: full.clone(),
            },
        ))
        .item(worktree)
        .item(merge_item(
            view,
            &full,
            fl!(
                "menu-merge-into-head",
                name = full.as_str(),
                head = head.as_str()
            ),
        ))
        .item(run_item(
            view,
            fl!(
                "menu-rebase-onto",
                head = head.as_str(),
                name = full.as_str()
            ),
            Operation::Rebase { onto: full.clone() },
        ))
        .item(copy_name(&full))
        .separator()
        .item(delete)
}

/// The checked-out branch's name for menu items that change it; `HEAD` when detached.
pub(in crate::ui) fn head_name(refs: Option<&RefsSnapshot>) -> String {
    match refs.map(|refs| &refs.head) {
        Some(Head::Branch(name) | Head::Unborn(name)) => name.clone(),
        _ => "HEAD".to_owned(),
    }
}

/// "Copy name" for a branch, remote branch or tag.
fn copy_name(name: &str) -> MenuItem {
    let name = name.to_owned();
    MenuItem::new(fl!("menu-copy-name")).on_click(move |_, window, cx| {
        crate::ui::copy_to_clipboard(name.clone(), window, cx);
    })
}

/// The menu of a tag: push it to each remote, copy its name, delete it (after asking
/// whether to delete it on the remotes too).
pub(in crate::ui) fn tag_menu(view: &Entity<RepoView>, name: &str, remotes: &[String]) -> Menu {
    Menu::new()
        .items(remotes.iter().map(|remote| {
            let operation = Operation::PushTag {
                remote: remote.clone(),
                name: name.to_owned(),
            };
            run_item(
                view,
                fl!("menu-push-tag", remote = remote.as_str()),
                operation,
            )
        }))
        .item(copy_name(name))
        .separator()
        .item(MenuItem::danger(fl!("menu-delete")).on_click({
            let view = view.clone();
            let name = name.to_owned();
            let remotes = remotes.to_vec();
            move |_, window, cx| {
                let this = view.read(cx);
                let local_only = this.refs.as_ref().is_some_and(|refs| {
                    refs.tags
                        .iter()
                        .any(|tag| tag.name == name && tag.on_remote == Some(false))
                });
                let repo = this.handle.clone();
                tag_dialog::open_delete(repo, name.clone(), &remotes, local_only, window, cx);
            }
        }))
}

/// The menu of a stash: apply, pop, drop.
pub(in crate::ui) fn stash_menu(view: &Entity<RepoView>, index: u32) -> Menu {
    let drop = {
        let view = view.clone();
        MenuItem::danger(fl!("menu-stash-drop")).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| {
                this.run(Operation::StashDrop { index }, window, cx)
            });
        })
    };
    Menu::new()
        .item(run_item(
            view,
            fl!("menu-stash-apply"),
            Operation::StashApply { index, pop: false },
        ))
        .item(run_item(
            view,
            fl!("menu-stash-pop"),
            Operation::StashApply { index, pop: true },
        ))
        .separator()
        .item(drop)
}

/// A remote's menu: fetch it, change it, open it on the host, then its address.
pub(super) fn remote_menu(
    view: &Entity<RepoView>,
    remote: &RemoteInfo,
    cx: &gpui_kit::App,
) -> Menu {
    let fetch = {
        let view = view.clone();
        let name = remote.name.clone();
        MenuItem::new(fl!("menu-fetch")).on_click(move |_, window, cx| {
            let operation = Operation::Fetch {
                remote: Some(name.clone()),
                prune: true,
            };
            view.update(cx, |this, cx| this.run(operation, window, cx));
        })
    };
    let edit = {
        let view = view.clone();
        let name = remote.name.clone();
        let url = remote.fetch_url.clone().unwrap_or_default();
        MenuItem::new(fl!("menu-remote-edit")).on_click(move |_, window, cx| {
            let view = view.clone();
            let old_name = name.clone();
            dialogs::prompt_fields(
                window,
                cx,
                fl!("remote-edit-title"),
                vec![
                    (fl!("remote-name"), name.clone()),
                    (fl!("remote-url"), url.clone()),
                ],
                fl!("remote-edit-ok"),
                move |values, window, cx| {
                    if let [new_name, url] = values.as_slice() {
                        let operation = Operation::EditRemote {
                            name: old_name.clone(),
                            new_name: new_name.clone(),
                            url: url.clone(),
                        };
                        view.update(cx, |this, cx| this.run(operation, window, cx));
                    }
                },
            );
        })
    };
    let remove = {
        let view = view.clone();
        let name = remote.name.clone();
        MenuItem::danger(fl!("menu-delete")).on_click(move |_, window, cx| {
            let view = view.clone();
            let name = name.clone();
            dialogs::confirm(
                window,
                cx,
                fl!("remote-remove-title"),
                fl!("remote-remove-description", remote = name.clone()),
                fl!("remote-remove-ok"),
                true,
                move |window, cx| {
                    let operation = Operation::RemoveRemote { name: name.clone() };
                    view.update(cx, |this, cx| this.run(operation, window, cx));
                },
            );
        })
    };
    let web = remote
        .fetch_url
        .as_deref()
        .and_then(|url| crate::hosting::repo_url(url, crate::ui::host_services(cx)));
    let add = {
        let view = view.clone();
        MenuItem::new(fl!("menu-remote-add")).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| this.add_remote(window, cx));
        })
    };
    let automatic = {
        let path = view.read(cx).handle.path.to_string();
        let name = remote.name.clone();
        let on = !branch_view(&path, cx).manual_fetch.contains(&name);
        MenuItem::new(fl!("menu-remote-auto-fetch"))
            .checked(on)
            .on_click(move |_, _, cx| {
                let name = name.clone();
                update_branch_view(&path, cx, move |view| {
                    if on {
                        view.manual_fetch.push(name);
                    } else {
                        view.manual_fetch.retain(|remote| *remote != name);
                    }
                });
            })
    };
    let url = remote.fetch_url.clone();
    Menu::new()
        .item(fetch)
        .item(automatic)
        .separator()
        .item(edit)
        .item(remove)
        .separator()
        .when_some(web, |menu, web| {
            menu.item(
                MenuItem::new(fl!("menu-commit-open-in-browser"))
                    .on_click(move |_, _, cx| cx.open_url(&web)),
            )
        })
        .item(add)
        .when_some(url, |menu, url| {
            menu.separator()
                .item(
                    MenuItem::new(fl!("menu-remote-copy-url")).on_click(move |_, window, cx| {
                        crate::ui::copy_to_clipboard(url.clone(), window, cx);
                    }),
                )
        })
}

/// The Remotes header's menu.
pub(super) fn remotes_header_menu(view: &Entity<RepoView>) -> Menu {
    let view = view.clone();
    Menu::new().item(
        MenuItem::new(fl!("menu-remote-add")).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| this.add_remote(window, cx));
        }),
    )
}

/// A submodule's menu: open it in a tab, update just it, copy its path, remove it.
pub(super) fn submodule_menu(view: &Entity<RepoView>, path: &str, relative: &str) -> Menu {
    let open = {
        let (view, path) = (view.clone(), path.to_owned());
        MenuItem::new(fl!("menu-submodule-open")).on_click(move |_, _, cx| {
            view.update(cx, |_, cx| cx.emit(RepoViewEvent::Open(path.clone())));
        })
    };
    let update = {
        let (view, relative) = (view.clone(), relative.to_owned());
        MenuItem::new(fl!("menu-submodule-update")).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| {
                this.update_submodules(vec![relative.clone()], window, cx)
            });
        })
    };
    let copy = {
        let path = path.to_owned();
        MenuItem::new(fl!("changes-menu-copy-path")).on_click(move |_, window, cx| {
            crate::ui::copy_to_clipboard(path.clone(), window, cx);
        })
    };
    let remove = {
        let (view, relative) = (view.clone(), relative.to_owned());
        MenuItem::danger(fl!("menu-submodule-remove")).on_click(move |_, window, cx| {
            let (view, relative) = (view.clone(), relative.clone());
            dialogs::confirm(
                window,
                cx,
                fl!("submodule-remove-title"),
                fl!("submodule-remove-description", path = relative.as_str()),
                fl!("submodule-remove-ok"),
                true,
                move |window, cx| {
                    let operation = Operation::SubmoduleRemove {
                        path: relative.clone(),
                    };
                    view.update(cx, |this, cx| this.run(operation, window, cx));
                },
            );
        })
    };
    Menu::new()
        .item(open)
        .item(update)
        .item(copy)
        .separator()
        .item(remove)
}

/// The Submodules header's menu (also under Repository > Submodules).
pub(super) fn submodules_menu(view: &Entity<RepoView>) -> Menu {
    let add = {
        let view = view.clone();
        MenuItem::new(fl!("menu-submodule-add")).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| this.add_submodule(window, cx));
        })
    };
    let update = {
        let view = view.clone();
        MenuItem::new(fl!("menu-submodules-update")).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| {
                this.update_submodules(Vec::new(), window, cx)
            });
        })
    };
    let sync = {
        let view = view.clone();
        MenuItem::new(fl!("menu-submodules-sync")).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| this.sync_submodules(window, cx));
        })
    };
    Menu::new().item(add).separator().item(update).item(sync)
}

pub(super) fn branches_header_menu(view: &Entity<RepoView>) -> Menu {
    let new_branch = view.clone();
    let new_worktree = view.clone();
    let (merged, gone) = (view.clone(), view.clone());
    Menu::new()
        .item(
            MenuItem::new(fl!("menu-new-branch")).on_click(move |_, window, cx| {
                new_branch.update(cx, |this, cx| this.new_branch(None, window, cx));
            }),
        )
        .item(
            MenuItem::new(fl!("menu-new-worktree")).on_click(move |_, window, cx| {
                new_worktree.update(cx, |this, cx| this.add_worktree(None, window, cx));
            }),
        )
        .separator()
        .item(
            MenuItem::new(fl!("menu-select-merged")).on_click(move |_, window, cx| {
                super::bulk::select_merged(&merged, window, cx);
            }),
        )
        .item(
            MenuItem::new(fl!("menu-select-gone")).on_click(move |_, window, cx| {
                super::bulk::select_gone(&gone, window, cx);
            }),
        )
}

/// The Worktrees header's menu.
pub(super) fn worktrees_header_menu(view: &Entity<RepoView>) -> Menu {
    let new_worktree = view.clone();
    let prune = view.clone();
    let overview = view.clone();
    Menu::new()
        .item(
            MenuItem::new(fl!("menu-worktrees-overview"))
                .action(Box::new(crate::ui::app_menu::ShowWorktrees))
                .on_click(move |_, window, cx| {
                    overview.update(cx, |this, cx| this.show_worktrees(window, cx));
                }),
        )
        .item(
            MenuItem::new(fl!("menu-new-worktree")).on_click(move |_, window, cx| {
                new_worktree.update(cx, |this, cx| this.add_worktree(None, window, cx));
            }),
        )
        .separator()
        .item(
            MenuItem::new(fl!("menu-worktrees-prune")).on_click(move |_, window, cx| {
                let handle = prune.read(cx).handle.clone();
                handle.run(Operation::PruneWorktrees, window, cx).detach();
            }),
        )
}

/// The menu of a worktree: switch, open, move, lock, remove.
pub(in crate::ui) fn worktree_menu(
    view: &Entity<RepoView>,
    worktree: &WorktreeInfo,
    ui_path: &str,
) -> Menu {
    let open_view = view.clone();
    let open_path = ui_path.to_owned();
    let switch_view = view.clone();
    let switch_path = ui_path.to_owned();
    let remove_view = view.clone();
    let remove_path = worktree.path.clone();
    // git keeps the main worktree where it is, and a locked one as it is.
    let linked = !worktree.is_main;
    let movable = linked && !worktree.is_current && !worktree.locked && !worktree.missing;
    let move_item = {
        let view = view.clone();
        let path = worktree.path.clone();
        MenuItem::new(fl!("menu-worktree-move"))
            .disabled(!movable)
            .on_click(move |_, window, cx| {
                let handle = view.read(cx).handle.clone();
                let from = path.clone();
                dialogs::prompt(
                    window,
                    cx,
                    fl!("worktree-move-title"),
                    Some(fl!("worktree-move-description", path = from.as_str())),
                    from.clone(),
                    fl!("worktree-move-ok"),
                    move |new_path, window, cx| {
                        let new_path = new_path.trim().to_owned();
                        if new_path.is_empty() || new_path == from {
                            return;
                        }
                        let operation = Operation::MoveWorktree {
                            path: from.clone(),
                            new_path,
                        };
                        handle.run(operation, window, cx).detach();
                    },
                );
            })
    };
    let lock_item = {
        let view = view.clone();
        let path = worktree.path.clone();
        let locked = worktree.locked;
        MenuItem::new(if locked {
            fl!("menu-worktree-unlock")
        } else {
            fl!("menu-worktree-lock")
        })
        .disabled(!linked)
        .on_click(move |_, window, cx| {
            let handle = view.read(cx).handle.clone();
            let path = path.clone();
            let operation = if locked {
                Operation::UnlockWorktree { path }
            } else {
                Operation::LockWorktree { path }
            };
            handle.run(operation, window, cx).detach();
        })
    };
    let prune_item = {
        let view = view.clone();
        MenuItem::new(fl!("menu-worktrees-prune"))
            .disabled(worktree.locked)
            .on_click(move |_, window, cx| {
                let handle = view.read(cx).handle.clone();
                handle.run(Operation::PruneWorktrees, window, cx).detach();
            })
    };
    // A worktree without its folder can only be forgotten (or kept, by locking it).
    if worktree.missing {
        return Menu::new().item(lock_item).separator().item(prune_item);
    }
    Menu::new()
        .item(
            MenuItem::new(fl!("menu-worktree-switch"))
                .disabled(worktree.is_current)
                .on_click(move |_, _, cx| {
                    switch_view.update(cx, |_, cx| {
                        cx.emit(RepoViewEvent::Switch(switch_path.clone()));
                    });
                }),
        )
        .item(
            MenuItem::new(fl!("menu-worktree-open"))
                .disabled(worktree.is_current)
                .on_click(move |_, _, cx| {
                    open_view.update(cx, |_, cx| cx.emit(RepoViewEvent::Open(open_path.clone())));
                }),
        )
        .separator()
        .item(move_item)
        .item(lock_item)
        .separator()
        .item(
            MenuItem::danger(fl!("menu-worktree-remove"))
                .disabled(worktree.is_main || worktree.is_current || worktree.locked)
                .on_click(move |_, window, cx| {
                    let handle = remove_view.read(cx).handle.clone();
                    let path = remove_path.clone();
                    dialogs::confirm(
                        window,
                        cx,
                        fl!("worktree-remove-title"),
                        fl!("worktree-remove-description", path = path.as_str()),
                        fl!("worktree-remove-ok"),
                        true,
                        move |window, cx| {
                            let operation = Operation::RemoveWorktree {
                                path: path.clone(),
                                force: false,
                            };
                            handle.run(operation, window, cx).detach();
                        },
                    );
                }),
        )
}

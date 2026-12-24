//! The repository toolbar: the current branch, Sync, the checkpoint and places. The kit's
//! `Toolbar`.

use crate::ui::icons::Ph;
use gpui_kit::component::h_flex;
use gpui_kit::{
    Action, AnyElement, AppContext as _, ClickEvent, Context, Entity, IntoElement,
    ParentElement as _, SharedString, Styled as _, Window, div,
};
use tenon_kit::chrome::{
    DropdownTrigger, SplitButton, Toolbar, ToolbarButton, ToolbarGroup, ToolbarSeparator,
};
use tenon_kit::controls::IconButton;
use tenon_kit::foundations::tokens::width;
use tenon_kit::git::{SyncChip, SyncDirection};
use tenon_kit::menu::{Menu, MenuItem};
use tenon_model::Head;

use super::{RepoView, RunningKind};
use crate::i18n::fl;
use crate::ui::app_menu;
use crate::ui::branch_picker::BranchPicker;

impl RepoView {
    /// The header above the active view: the sidebar toggle, the current branch, Sync and
    /// the checkpoint on the left (with the views when Preferences puts them in the
    /// toolbar, `rail.rs`); the repository's places on the right. The workspace draws it under the tabs for the active
    /// repository.
    pub(in crate::ui) fn render_toolbar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let sidebar_toggle = self.render_sidebar_toggle(cx);
        let branch_picker = self.render_branch_picker(cx);
        let fetch = self.render_fetch(cx);
        let sync = self.render_sync(cx);
        let checkpoint = self.render_checkpoint(cx);
        let open_in = self.render_open_in(cx);
        let views = self.render_view_switch(cx);
        let tools = self.render_tool_buttons(cx);
        // What acts on the branch sits beside it, where the eye already is: the branch,
        // then Fetch, Sync and the checkpoint. Places stay at the far end.
        let mut toolbar = Toolbar::new("repo-toolbar")
            .start(sidebar_toggle)
            .start(branch_picker)
            .start(fetch)
            .start(sync)
            .start(checkpoint);
        if let Some(views) = views {
            toolbar = toolbar.start(ToolbarSeparator).start(views);
        }
        if !tools.is_empty() {
            toolbar = toolbar.end(
                tools
                    .into_iter()
                    .fold(ToolbarGroup::new(), ToolbarGroup::child),
            );
        }
        toolbar.end(ToolbarGroup::new().framed(true).child(open_in))
    }

    /// Shows or hides the sidebar; the tooltip carries View > Hide sidebar's shortcut.
    fn render_sidebar_toggle(&self, cx: &gpui_kit::App) -> AnyElement {
        let sidebar_hidden = crate::ui::view_options(cx).sidebar_hidden;
        let label = if sidebar_hidden {
            fl!("header-show-sidebar")
        } else {
            fl!("header-hide-sidebar")
        };
        IconButton::new("toggle-sidebar", Ph::SidebarSimple, label.clone())
            .small()
            .selected(!sidebar_hidden)
            .tooltip_action(
                label,
                &crate::ui::app_menu::ToggleSidebar,
                Some("Workspace"),
            )
            .on_click(|_, _, cx| {
                crate::ui::update_view_options(cx, |view| {
                    view.sidebar_hidden = !view.sidebar_hidden
                })
            })
            .into_any_element()
    }

    /// Fetch, a button of its own. While it runs it says so with a spinner and a click
    /// cancels it; while a pull or push runs it waits.
    fn render_fetch(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let no_remote = self.has_no_remote();
        let running = self.running.as_ref().map(|r| r.kind);
        let fetching = running == Some(RunningKind::Fetch);
        let (label, tooltip) = if fetching {
            (fl!("progress-fetching"), fl!("toolbar-cancel-tooltip"))
        } else if no_remote {
            (fl!("header-fetch"), fl!("sync-no-remote"))
        } else {
            (fl!("header-fetch"), fl!("header-fetch-tooltip"))
        };
        ToolbarButton::new("fetch", label)
            .icon(sync_icon(RunningKind::Fetch))
            .busy(fetching)
            .disabled(no_remote || (running.is_some() && !fetching))
            .tooltip(tooltip)
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.run_remote(RunningKind::Fetch, window, cx)
            }))
            .into_any_element()
    }

    /// Whether the repository is known to have no remote; false until its refs are read.
    fn has_no_remote(&self) -> bool {
        self.refs
            .as_ref()
            .is_some_and(|refs| refs.remotes.is_empty())
    }

    /// Sync: one split button that names what a click does, with its count (Force push 3
    /// when the branch was rewritten since it was pushed, Pull 2 when behind, Push 3 when ahead, Publish for a branch no remote has yet, Add remote without
    /// a remote, Pull otherwise);
    /// its caret lists Pull and Push with what waits each way, Pull with options and Stash.
    /// While a pull or push runs the button shows it with a spinner and a click cancels it;
    /// while Fetch runs it waits.
    fn render_sync(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (upstream, ahead, behind, rewritten) = self.head_sync();
        // A branch without an upstream goes to the default remote under its own name.
        let publish = match (&upstream, &self.refs) {
            (None, Some(refs)) => crate::sync::push_default(refs).map(|push| push.target.remote),
            _ => None,
        };
        let running = self.running.as_ref().map(|r| r.kind);
        let has_changes = !self.status.entries.is_empty();
        let (kind, label, count, tooltip) = match running {
            Some(kind @ (RunningKind::Pull | RunningKind::Push)) => (
                kind,
                if kind == RunningKind::Pull {
                    fl!("progress-pulling")
                } else {
                    fl!("progress-pushing")
                },
                0,
                fl!("toolbar-cancel-tooltip"),
            ),
            // What is to pull are the branch's own old commits, which a pull would bring
            // back.
            _ if rewritten => (
                RunningKind::Push,
                fl!("push-force"),
                ahead,
                fl!(
                    "header-force-push-tooltip",
                    upstream = upstream.unwrap_or_default(),
                    count = behind
                ),
            ),
            // Behind first: a branch that went both ways has to pull before it can push.
            _ if behind > 0 => (
                RunningKind::Pull,
                fl!("header-pull"),
                behind,
                fl!("header-pull-tooltip", count = behind),
            ),
            _ if ahead > 0 => (
                RunningKind::Push,
                fl!("header-push"),
                ahead,
                fl!("header-push-tooltip", count = ahead),
            ),
            _ if let Some(remote) = publish => (
                RunningKind::Push,
                fl!("header-publish"),
                0,
                fl!("header-publish-tooltip", remote = remote),
            ),
            _ => (
                RunningKind::Pull,
                fl!("header-pull"),
                0,
                fl!("header-pull-tooltip", count = 0),
            ),
        };
        let busy = running == Some(kind);
        let menu = sync_menu(
            &cx.entity(),
            running,
            has_changes,
            self.has_no_remote(),
            (ahead, behind),
            rewritten,
            cx,
        );
        // There is nothing to pull from or push to, so the button offers the first step.
        if self.has_no_remote() {
            return SplitButton::new("sync", fl!("menu-remote-add"), fl!("header-sync-more"))
                .icon(Ph::Plus)
                .tooltip(fl!("header-add-remote-tooltip"))
                .on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| this.add_remote(window, cx)),
                )
                .menu(menu)
                .into_any_element();
        }
        SplitButton::new("sync", label, fl!("header-sync-more"))
            .icon(sync_icon(kind))
            .count(count as usize)
            .busy(busy)
            .disabled(running.is_some() && !busy)
            .tooltip(tooltip)
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.run_remote(kind, window, cx)
            }))
            .menu(menu)
            .into_any_element()
    }

    /// "Open in": Explorer, the terminal and the installed editors.
    fn render_open_in(&self, cx: &mut Context<Self>) -> AnyElement {
        let editors = crate::editors::installed();
        DropdownTrigger::new("open-in", fl!("header-open-in"))
            .icon(Ph::AppWindow)
            .tooltip(crate::i18n::fl_os!(
                "header-open-in-tooltip",
                "header-open-in-tooltip-macos",
                "header-open-in-tooltip-linux"
            ))
            .menu(open_in_menu(&cx.entity(), &editors))
            .into_any_element()
    }

    /// The current branch at the toolbar's left; a click opens the branch picker.
    fn render_branch_picker(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (glyph, name): (Ph, SharedString) = match &self.status.head {
            Head::Branch(name) | Head::Unborn(name) => (Ph::GitBranch, name.clone().into()),
            Head::Detached(id) => (
                Ph::GitCommit,
                fl!("head-detached-short", commit = id.get(..8).unwrap_or(id)).into(),
            ),
        };
        let view = cx.entity().downgrade();
        DropdownTrigger::new("branch-picker", name)
            .icon(glyph)
            .emphasized(true)
            .tooltip(fl!("header-branch-tooltip"))
            .disabled(self.refs.is_none())
            .popover(
                self.branch_picker.clone().map(Into::into),
                move |open, window, cx| {
                    let _ = view.update(cx, |this, cx| {
                        if open {
                            this.open_branch_picker(window, cx);
                        } else {
                            this.close_branch_picker(cx);
                        }
                    });
                },
            )
            .into_any_element()
    }

    fn open_branch_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(refs) = self.refs.clone() else {
            return;
        };
        let (handle, view) = (self.handle.clone(), cx.weak_entity());
        self.branch_picker = Some(cx.new(|cx| BranchPicker::new(&handle, view, refs, window, cx)));
        cx.notify();
    }

    pub(in crate::ui) fn close_branch_picker(&mut self, cx: &mut Context<Self>) {
        self.branch_picker = None;
        cx.notify();
    }
}

/// The icon of a sync action.
fn sync_icon(kind: RunningKind) -> Ph {
    match kind {
        RunningKind::Fetch => Ph::ArrowsClockwise,
        RunningKind::Pull => Ph::ArrowLineDown,
        RunningKind::Push => Ph::ArrowLineUp,
    }
}

/// The Sync caret's menu: Pull and Push (Force push for a `rewritten` branch) with the
/// commits waiting each way, then
/// pull or push with options, and stash. While one of them runs the others wait; the running one
/// cancels.
fn sync_menu(
    view: &Entity<RepoView>,
    running: Option<RunningKind>,
    has_changes: bool,
    no_remote: bool,
    (ahead, behind): (u32, u32),
    rewritten: bool,
    cx: &Context<RepoView>,
) -> Menu {
    let action = |kind: RunningKind, label: String, waiting: Option<(SyncDirection, u32)>| {
        let item = match waiting.filter(|(_, count)| *count > 0) {
            // The count as the same chip the sidebar shows next to a branch.
            Some((direction, count)) => {
                let shown = label.clone();
                MenuItem::element(label, move |_, _| {
                    h_flex()
                        .w_full()
                        .gap_4()
                        .child(div().flex_1().min_w_0().truncate().child(shown.clone()))
                        .child(SyncChip::new(direction, count))
                        .into_any_element()
                })
            }
            None => MenuItem::new(label),
        };
        let shortcut: Box<dyn Action> = match kind {
            RunningKind::Fetch => Box::new(app_menu::Fetch),
            RunningKind::Pull => Box::new(app_menu::Pull),
            RunningKind::Push => Box::new(app_menu::Push),
        };
        item.icon(sync_icon(kind))
            .action(shortcut)
            .disabled(no_remote || running.is_some_and(|running| running != kind))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.run_remote(kind, window, cx)
            }))
    };
    let (stash_view, message_view) = (view.clone(), view.clone());
    let (options_view, push_view) = (view.clone(), view.clone());
    Menu::new()
        .min_width(width::MENU)
        .item(action(
            RunningKind::Pull,
            fl!("header-pull"),
            Some((SyncDirection::Behind, behind)),
        ))
        .item(action(
            RunningKind::Push,
            if rewritten {
                fl!("push-force")
            } else {
                fl!("header-push")
            },
            Some((SyncDirection::Ahead, ahead)),
        ))
        .separator()
        .item(
            MenuItem::new(fl!("menu-pull-options"))
                .icon(Ph::SlidersHorizontal)
                .disabled(no_remote || running.is_some())
                .on_click(move |_, window, cx| {
                    options_view.update(cx, |this, cx| this.pull_with_options(window, cx));
                }),
        )
        .item(
            MenuItem::new(fl!("menu-push-options"))
                .icon(Ph::SlidersHorizontal)
                .disabled(no_remote || running.is_some())
                .on_click(move |_, window, cx| {
                    push_view.update(cx, |this, cx| this.push_with_options(window, cx));
                }),
        )
        .separator()
        .item(
            MenuItem::new(fl!("menu-stash"))
                .icon(Ph::Archive)
                .action(Box::new(app_menu::Stash))
                .disabled(!has_changes)
                .on_click(move |_, window, cx| {
                    stash_view.update(cx, |this, cx| this.stash(window, cx));
                }),
        )
        .item(
            MenuItem::new(fl!("menu-stash-message"))
                .icon(Ph::NotePencil)
                .disabled(!has_changes)
                .on_click(move |_, window, cx| {
                    message_view.update(cx, |this, cx| this.stash_with_message(window, cx));
                }),
        )
}

/// The "Open in" menu: Explorer, the terminal and each installed editor.
fn open_in_menu(
    view: &Entity<RepoView>,
    editors: &[(crate::editors::Editor, std::path::PathBuf)],
) -> Menu {
    let (explorer, terminal) = (view.clone(), view.clone());
    Menu::new()
        .min_width(width::MENU)
        .item(
            MenuItem::new(crate::i18n::fl_os!(
                "menu-open-explorer",
                "menu-open-explorer-macos",
                "menu-open-explorer-linux"
            ))
            .icon(Ph::FolderOpen)
            .action(Box::new(crate::ui::app_menu::OpenInExplorer))
            .on_click(move |_, window, cx| {
                explorer.update(cx, |this, cx| this.open_in_explorer(window, cx))
            }),
        )
        .item(
            MenuItem::new(fl!("header-open-terminal"))
                .icon(Ph::TerminalWindow)
                .action(Box::new(crate::ui::app_menu::OpenInConsole))
                .on_click(move |_, window, cx| {
                    terminal.update(cx, |this, cx| this.open_terminal(window, cx))
                }),
        )
        .separator()
        .items(editors.iter().map(|(editor, launcher)| {
            let (view, launcher) = (view.clone(), launcher.clone());
            MenuItem::new(editor.name.to_owned())
                .icon(Ph::Code)
                .on_click(move |_, window, cx| {
                    view.update(cx, |this, cx| this.open_in_editor(&launcher, window, cx))
                })
        }))
}

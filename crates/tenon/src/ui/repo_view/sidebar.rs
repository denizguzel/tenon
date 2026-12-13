//! The sidebar: the current-branch card is in `toolbar`; here the sections for branches,
//! remotes, tags, stashes, submodules and worktrees and the rows they share.

use crate::ui::icons::Ph;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::Input,
    menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
    scroll::ScrollableElement as _,
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{
    AnyElement, AppContext as _, ClickEvent, Context, ElementId, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, div, prelude::FluentBuilder as _,
};
use tenon_model::{FileChange, Operation, RefsSnapshot, RepoState};

use super::menus::{
    branches_header_menu, remote_menu, stash_menu, submodule_menu, submodules_menu, worktree_menu,
    worktrees_header_menu,
};
use super::{
    DragPreview, DraggedBranch, DropTarget, RepoView, RepoViewEvent, Section, branch_menu,
    branch_view, local_ref, remote_branch_menu, sidebar_width, sync_chip, tag_menu,
};
use crate::i18n::fl;
use crate::ref_tree::TreeRow;
use crate::settings::{BranchMark, BranchView};

impl RepoView {
    pub(super) fn render_sidebar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let filter = self.filter.read(cx).value().to_lowercase();

        let mut rows: Vec<AnyElement> = Vec::new();
        if let Some(refs) = self.refs.clone() {
            if refs.state != RepoState::Clean {
                rows.push(self.render_state_banner(refs.state, cx));
            }
            self.branches_section(&refs, &filter, &mut rows, cx);
            self.remotes_section(&refs, &filter, &mut rows, cx);
            self.tags_section(&refs, &filter, &mut rows, cx);
            self.stashes_section(&refs, &mut rows, cx);
            self.submodules_section(&refs, &filter, &mut rows, cx);
            self.worktrees_section(&refs, &filter, &mut rows, cx);
        }

        let card = self.render_branch_card(cx);
        // The split's divider draws the right edge.
        v_flex()
            .size_full()
            .bg(theme.sidebar)
            .text_color(theme.sidebar_foreground)
            .child(card)
            .child(
                div().flex_none().px_2().py_1().child(
                    Input::new(&self.filter).small().cleanable(true).prefix(
                        Icon::new(Ph::MagnifyingGlass)
                            .size_3p5()
                            .text_color(theme.muted_foreground),
                    ),
                ),
            )
            .child(
                div()
                    .id("sidebar-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .child(v_flex().w_full().pb_2().children(rows)),
            )
    }

    /// A section header with its context menu.
    fn section_header_with_menu(
        &self,
        section: Section,
        title: String,
        count: usize,
        menu: impl Fn(PopupMenu, &Entity<RepoView>) -> PopupMenu + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = cx.entity();
        div()
            .child(self.section_header(section, title, count, cx))
            .context_menu(move |popup, _, _| menu(popup, &view))
            .into_any_element()
    }

    /// Pushes the rows of a folder tree: folders as folder rows, items through `item`.
    fn push_tree<'a, T>(
        &self,
        out: &mut Vec<AnyElement>,
        tree: Vec<TreeRow<'a, T>>,
        cx: &mut Context<Self>,
        mut item: impl FnMut(&Self, &'a T, &'a str, usize, &mut Context<Self>) -> AnyElement,
    ) {
        for tree_row in tree {
            out.push(match tree_row {
                TreeRow::Folder {
                    key,
                    name,
                    depth,
                    expanded,
                    count,
                } => self
                    .folder_row(key, name, depth, expanded, count, cx)
                    .into_any_element(),
                TreeRow::Item {
                    item: it,
                    label,
                    depth,
                } => item(self, it, label, depth, cx),
            });
        }
    }

    /// The local branches: pinned ones first, then the rest in folders.
    fn branches_section(
        &self,
        refs: &RefsSnapshot,
        filter: &str,
        out: &mut Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) {
        let branches: Vec<_> = refs
            .branches
            .iter()
            .filter(|b| matches_filter(filter, &b.name))
            .collect();
        out.push(self.section_header_with_menu(
            Section::Branches,
            fl!("sidebar-branches"),
            branches.len(),
            branches_header_menu,
            cx,
        ));
        if self.collapsed.contains(&Section::Branches) {
            return;
        }
        // Pinned branches come first, by their full name, outside the folders.
        let marks = branch_view(&self.handle.path, cx);
        let (pinned, rest): (Vec<_>, Vec<_>) = branches
            .iter()
            .copied()
            .partition(|b| marks.has(BranchMark::Pinned, &local_ref(&b.name)));
        let tree = crate::ref_tree::rows(
            &rest,
            |b| b.name.as_str(),
            "branch",
            1,
            !filter.is_empty(),
            |key| self.expanded_folders.contains(key),
        );
        for branch in &pinned {
            out.push(self.branch_row(branch, branch.name.clone(), 1, &marks, cx));
        }
        self.push_tree(out, tree, cx, |this, branch, label, depth, cx| {
            this.branch_row(branch, label.to_owned(), depth, &marks, cx)
        });
    }

    /// The remotes, each with its branches in folders.
    fn remotes_section(
        &self,
        refs: &RefsSnapshot,
        filter: &str,
        out: &mut Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) {
        out.push(self.section_header_with_menu(
            Section::Remotes,
            fl!("sidebar-remotes"),
            refs.remotes.len(),
            |menu, view| {
                let view = view.clone();
                menu.item(PopupMenuItem::new(fl!("menu-remote-add")).on_click(
                    move |_, window, cx| {
                        view.update(cx, |this, cx| this.add_remote(window, cx));
                    },
                ))
            },
            cx,
        ));
        if self.collapsed.contains(&Section::Remotes) {
            return;
        }
        for remote in &refs.remotes {
            let remote_branches: Vec<_> = refs
                .remote_branches
                .iter()
                .filter(|b| b.remote == remote.name)
                .filter(|b| matches_filter(filter, &format!("{}/{}", b.remote, b.name)))
                .collect();
            // A filter shows the matches even in a collapsed remote, as in folders.
            let expanded = !filter.is_empty() || !self.collapsed_remotes.contains(&remote.name);
            out.push(self.remote_row(remote, remote_branches.len(), expanded, cx));
            if !expanded {
                continue;
            }
            let tree = crate::ref_tree::rows(
                &remote_branches,
                |b| b.name.as_str(),
                &format!("remote-{}", remote.name),
                2,
                !filter.is_empty(),
                |key| self.expanded_folders.contains(key),
            );
            self.push_tree(out, tree, cx, |this, branch, label, depth, cx| {
                this.remote_branch_row(branch, label, depth, cx)
            });
        }
    }

    /// A remote in the sidebar: a click folds its branches, a dropped branch pushes there.
    fn remote_row(
        &self,
        remote: &tenon_model::RemoteInfo,
        branch_count: usize,
        expanded: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let target = remote.name.clone();
        let toggle = remote.name.clone();
        let row = self
            .ref_row(
                ElementId::Name(format!("remote-{}", remote.name).into()),
                Ph::Cloud,
                remote.name.clone(),
                branch_count.to_string(),
                false,
                1,
                cx,
            )
            .role(Role::TreeItem)
            .aria_expanded(expanded)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                if !this.collapsed_remotes.remove(&toggle) {
                    this.collapsed_remotes.insert(toggle.clone());
                }
                cx.notify();
            }))
            .drag_over::<DraggedBranch>(|style, _, _, cx| style.bg(cx.theme().drop_target))
            .on_drop(cx.listener(move |this, drag: &DraggedBranch, window, cx| {
                this.branch_dropped(&drag.0, DropTarget::Remote(target.clone()), window, cx)
            }));
        let view = cx.entity();
        let menu_remote = remote.clone();
        div()
            .child(row)
            .context_menu(move |menu, _, cx| remote_menu(menu, &view, &menu_remote, cx))
            .into_any_element()
    }

    /// A remote branch: a click shows its commit, a double click checks it out.
    fn remote_branch_row(
        &self,
        branch: &tenon_model::RemoteBranchInfo,
        label: &str,
        depth: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let full = format!("{}/{}", branch.remote, branch.name);
        let target = full.clone();
        let commit = branch.target.clone();
        let menu_remote = branch.remote.clone();
        let menu_branch = branch.name.clone();
        let row = self
            .ref_row(
                ElementId::Name(format!("remote-branch-{full}").into()),
                Ph::GitBranch,
                label.to_owned(),
                String::new(),
                false,
                depth,
                cx,
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if event.click_count() == 1 {
                    this.reveal(commit.clone(), cx);
                } else {
                    this.run(
                        Operation::Checkout {
                            target: target.clone(),
                        },
                        window,
                        cx,
                    );
                }
            }));
        let view = cx.entity();
        div()
            .child(row)
            .context_menu(move |menu, _, cx| {
                remote_branch_menu(menu, &view, &menu_remote, &menu_branch, cx)
            })
            .into_any_element()
    }

    fn tags_section(
        &self,
        refs: &RefsSnapshot,
        filter: &str,
        out: &mut Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) {
        // A repository without tags has no use for the section.
        if refs.tags.is_empty() {
            return;
        }
        let tags: Vec<_> = refs
            .tags
            .iter()
            .filter(|t| matches_filter(filter, &t.name))
            .collect();
        out.push(
            self.section_header(Section::Tags, fl!("sidebar-tags"), tags.len(), cx)
                .into_any_element(),
        );
        // A filter shows its matches even while the section is closed.
        if self.collapsed.contains(&Section::Tags) && filter.is_empty() {
            return;
        }
        let remotes: Vec<String> = refs.remotes.iter().map(|r| r.name.clone()).collect();
        for tag in tags {
            let menu_name = tag.name.clone();
            let commit = tag.target.clone();
            let row = self
                .ref_row(
                    ElementId::Name(format!("tag-{}", tag.name).into()),
                    Ph::Tag,
                    tag.name.clone(),
                    String::new(),
                    false,
                    1,
                    cx,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.reveal(commit.clone(), cx);
                }));
            let view = cx.entity();
            let remotes = remotes.clone();
            out.push(
                div()
                    .child(row)
                    .context_menu(move |menu, _, _| tag_menu(menu, &view, &menu_name, &remotes))
                    .into_any_element(),
            );
        }
    }

    fn stashes_section(
        &self,
        refs: &RefsSnapshot,
        out: &mut Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) {
        if refs.stashes.is_empty() {
            return;
        }
        out.push(
            self.section_header(
                Section::Stashes,
                fl!("sidebar-stashes"),
                refs.stashes.len(),
                cx,
            )
            .into_any_element(),
        );
        if self.collapsed.contains(&Section::Stashes) {
            return;
        }
        for stash in &refs.stashes {
            let index = stash.index;
            let commit = stash.id.clone();
            let row = self
                .ref_row(
                    ElementId::Name(format!("stash-{}", stash.id).into()),
                    Ph::Archive,
                    stash.message.clone(),
                    String::new(),
                    false,
                    1,
                    cx,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.reveal(commit.clone(), cx);
                }));
            let view = cx.entity();
            out.push(
                div()
                    .child(row)
                    .context_menu(move |menu, _, _| stash_menu(menu, &view, index))
                    .into_any_element(),
            );
        }
    }

    /// The section only exists in repositories with submodules.
    fn submodules_section(
        &self,
        refs: &RefsSnapshot,
        filter: &str,
        out: &mut Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) {
        if refs.submodules.is_empty() {
            return;
        }
        let submodules: Vec<_> = refs
            .submodules
            .iter()
            .filter(|s| matches_filter(filter, &s.path))
            .collect();
        out.push(self.section_header_with_menu(
            Section::Submodules,
            fl!("sidebar-submodules"),
            submodules.len(),
            submodules_menu,
            cx,
        ));
        if self.collapsed.contains(&Section::Submodules) {
            return;
        }
        for submodule in submodules {
            out.push(self.submodule_row(submodule, cx));
        }
    }

    /// A submodule: a double click opens it in a tab.
    fn submodule_row(
        &self,
        submodule: &tenon_model::SubmoduleInfo,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let suffix = if submodule.checked_out.is_none() {
            fl!("submodule-not-initialized")
        } else if submodule.is_modified() {
            fl!("submodule-modified")
        } else {
            String::new()
        };
        let path = submodule_path(&self.handle.path, &submodule.path);
        let open_path = path.clone();
        let row = self
            .ref_row(
                ElementId::Name(format!("submodule-{}", submodule.path).into()),
                Ph::Package,
                submodule.path.clone(),
                suffix,
                false,
                1,
                cx,
            )
            .on_click(cx.listener(move |_, event: &ClickEvent, _, cx| {
                if event.click_count() == 2 {
                    cx.emit(RepoViewEvent::Open(open_path.clone()));
                }
            }));
        let view = cx.entity();
        let relative = submodule.path.clone();
        div()
            .child(row)
            .context_menu(move |menu, _, _| submodule_menu(menu, &view, &path, &relative))
            .into_any_element()
    }

    /// Only once there is more than the main worktree, so most repositories never see
    /// the section; "New worktree…" lives in the branch menus too.
    fn worktrees_section(
        &self,
        refs: &RefsSnapshot,
        filter: &str,
        out: &mut Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) {
        if refs.worktrees.len() <= 1 {
            return;
        }
        let worktrees: Vec<_> = refs
            .worktrees
            .iter()
            .filter(|w| {
                matches_filter(filter, &w.path)
                    || w.branch
                        .as_deref()
                        .is_some_and(|b| matches_filter(filter, b))
            })
            .collect();
        out.push(self.section_header_with_menu(
            Section::Worktrees,
            fl!("sidebar-worktrees"),
            worktrees.len(),
            worktrees_header_menu,
            cx,
        ));
        if self.collapsed.contains(&Section::Worktrees) {
            return;
        }
        for worktree in worktrees {
            out.push(self.worktree_row(worktree, cx));
        }
    }

    /// A worktree: a double click opens it in a tab.
    fn worktree_row(
        &self,
        worktree: &tenon_model::WorktreeInfo,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = worktree
            .path
            .rsplit(['/', '\\'])
            .find(|part| !part.is_empty())
            .unwrap_or(&worktree.path)
            .to_owned();
        let suffix = match (&worktree.branch, &worktree.head) {
            _ if worktree.missing => fl!("worktree-missing"),
            (Some(branch), _) => branch.clone(),
            (None, Some(head)) => head.short(7).to_owned(),
            (None, None) => String::new(),
        };
        let ui_path = crate::paths::from_backend(self.handle.distro.as_deref(), &worktree.path);
        let open_path = ui_path.clone();
        let is_current = worktree.is_current;
        let missing = worktree.missing;
        let row = self
            .ref_row(
                ElementId::Name(format!("worktree-{}", worktree.path).into()),
                if is_current {
                    Ph::Check
                } else if missing {
                    Ph::FolderDashed
                } else if worktree.locked {
                    Ph::FolderLock
                } else {
                    Ph::FolderNotch
                },
                name,
                suffix,
                is_current,
                1,
                cx,
            )
            .on_click(cx.listener(move |_, event: &ClickEvent, _, cx| {
                if event.click_count() == 2 && !is_current && !missing {
                    cx.emit(RepoViewEvent::Switch(open_path.clone()));
                }
            }));
        let view = cx.entity();
        let menu_worktree = worktree.clone();
        div()
            .child(row)
            .context_menu(move |menu, _, _| worktree_menu(menu, &view, &menu_worktree, &ui_path))
            .into_any_element()
    }

    fn section_header(
        &self,
        section: Section,
        title: String,
        count: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let collapsed = self.collapsed.contains(&section);
        let empty = count == 0;
        h_flex()
            .id(ElementId::Name(format!("section-{section:?}").into()))
            .mt_2()
            .mx_1()
            .h_6()
            .px_1()
            .gap_1()
            .text_xs()
            .font_medium()
            .text_color(theme.muted_foreground)
            // An empty section has nothing to open: no caret (its slot stays) and a quieter
            // title.
            .when(empty, |this| this.opacity(0.6))
            .child(div().flex_none().size_3p5().when(!empty, |this| {
                this.child(
                    Icon::new(if collapsed {
                        Ph::CaretRight
                    } else {
                        Ph::CaretDown
                    })
                    .size_3p5(),
                )
            }))
            .child(div().flex_1().child(title))
            // A closed section always says how much it holds.
            .when(
                count > 0 && (collapsed || crate::ui::diff_settings::get(cx).sidebar_counts),
                |this| this.child(count.to_string()),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                if let Some(ix) = this.collapsed.iter().position(|s| *s == section) {
                    this.collapsed.remove(ix);
                } else {
                    this.collapsed.push(section);
                }
                cx.notify();
            }))
    }

    /// A branch folder; a click opens or closes it.
    fn folder_row(
        &self,
        key: String,
        name: &str,
        depth: usize,
        expanded: bool,
        count: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        self.ref_row(
            ElementId::Name(format!("folder-{key}").into()),
            if expanded { Ph::FolderOpen } else { Ph::Folder },
            name.to_owned(),
            count.to_string(),
            false,
            depth,
            cx,
        )
        .role(Role::TreeItem)
        .aria_expanded(expanded)
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            if !this.expanded_folders.remove(&key) {
                this.expanded_folders.insert(key.clone());
            }
            cx.notify();
        }))
    }

    /// A local branch in the sidebar, with its marks (pinned, filtered, hidden) and menu.
    fn branch_row(
        &self,
        branch: &tenon_model::BranchInfo,
        label: String,
        depth: usize,
        marks: &BranchView,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let name = branch.name.clone();
        // How far the branch is from its upstream, as the branch card's chips; the current
        // branch shows it on the card already.
        let counts = branch
            .upstream
            .as_ref()
            .filter(|_| !branch.is_head)
            .map(|upstream| {
                [
                    (Ph::ArrowUp, upstream.ahead.unwrap_or(0), theme.success),
                    (Ph::ArrowDown, upstream.behind.unwrap_or(0), theme.warning),
                ]
            })
            .into_iter()
            .flatten()
            .filter(|(_, n, _)| *n > 0)
            .map(|(icon, n, color)| sync_chip(icon, n, color, &theme));
        let icon = if branch.is_head {
            Ph::Check
        } else {
            Ph::GitBranch
        };
        let full = local_ref(&name);
        let shown: Vec<Ph> = [
            (BranchMark::Pinned, Ph::PushPin),
            (BranchMark::Filtered, Ph::Funnel),
            (BranchMark::Hidden, Ph::EyeSlash),
        ]
        .into_iter()
        .filter(|(mark, _)| marks.has(*mark, &full))
        .map(|(_, icon)| icon)
        .collect();
        let is_head = branch.is_head;
        let commit = branch.target.clone();
        let menu_name = name.clone();
        let row = self
            .ref_row(
                ElementId::Name(format!("branch-{name}").into()),
                icon,
                label,
                String::new(),
                is_head,
                depth,
                cx,
            )
            .children(counts)
            .children(shown.into_iter().map(|icon| {
                Icon::new(icon)
                    .size_3()
                    .flex_none()
                    .text_color(theme.muted_foreground)
            }))
            .on_drag(DraggedBranch(name.clone()), move |drag, _, window, cx| {
                // The sidebar's width less the row's margins.
                let width = gpui_kit::rems(sidebar_width(cx)).to_pixels(window.rem_size())
                    - gpui_kit::px(8.);
                cx.new(|_| DragPreview {
                    name: drag.0.clone().into(),
                    icon,
                    width,
                })
            })
            .drag_over::<DraggedBranch>(|style, _, _, cx| style.bg(cx.theme().drop_target))
            .on_drop(cx.listener({
                let target = name.clone();
                move |this, drag: &DraggedBranch, window, cx| {
                    this.branch_dropped(&drag.0, DropTarget::Branch(target.clone()), window, cx)
                }
            }))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if event.click_count() == 1 {
                    this.reveal(commit.clone(), cx);
                } else if !is_head {
                    this.run(
                        Operation::Checkout {
                            target: name.clone(),
                        },
                        window,
                        cx,
                    );
                }
            }));
        let view = cx.entity();
        div()
            .child(row)
            .context_menu(move |menu, window, cx| {
                branch_menu(menu, &view, &menu_name, is_head, window, cx)
            })
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn ref_row(
        &self,
        id: ElementId,
        icon: Ph,
        label: String,
        suffix: String,
        emphasized: bool,
        depth: usize,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let theme = cx.theme().clone();
        // Only names too long for the sidebar get a tooltip; a short one would just cover
        // the rows below.
        let tooltip: Option<SharedString> =
            (label.chars().count() + 2 * depth > 30).then(|| label.clone().into());
        h_flex()
            .id(id)
            .role(Role::ListItem)
            .aria_label(label.clone())
            .mx_1()
            .h_6()
            .pr_2()
            .pl_1()
            .gap_1p5()
            .rounded(theme.radius)
            .text_sm()
            .hover(|this| this.bg(theme.list_hover))
            .when(emphasized, |this| this.font_medium())
            // One `w_4` column per level below the first, with a guide line, as in the file
            // trees.
            .child(crate::ui::local_changes::indent_guides(
                depth.saturating_sub(1),
                theme.border,
            ))
            .child(Icon::new(icon).size_3p5().text_color(if emphasized {
                theme.primary
            } else {
                theme.muted_foreground
            }))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .when(!suffix.is_empty(), |this| {
                // At most half the row, so a long suffix (a worktree's branch) never
                // squeezes the name away.
                this.child(
                    div()
                        .flex_shrink(1.)
                        .min_w_0()
                        .max_w_1_2()
                        .truncate()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(suffix),
                )
            })
            .when_some(tooltip, |this, tooltip| {
                this.tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
            })
    }

    fn render_state_banner(&self, state: RepoState, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let label = match state {
            RepoState::Merging => fl!("state-merging"),
            RepoState::Rebasing => fl!("state-rebasing"),
            RepoState::CherryPicking => fl!("state-cherry-picking"),
            RepoState::Reverting => fl!("state-reverting"),
            RepoState::Bisecting => fl!("state-bisecting"),
            RepoState::ApplyingPatches => fl!("state-applying-patches"),
            RepoState::Clean => return div().into_any_element(),
        };
        let can_continue = !matches!(state, RepoState::Bisecting);
        // What to do next: resolve conflicts, or (a rebase stopped without any) amend the
        // commit it stopped at.
        let conflicted = self.status.entries.iter().any(|entry| {
            matches!(entry.unstaged, Some(FileChange::Conflicted(_)))
                || matches!(entry.staged, Some(FileChange::Conflicted(_)))
        });
        let hint = if conflicted {
            Some(fl!("state-hint-conflicts"))
        } else if state == RepoState::Rebasing {
            self.refs
                .as_ref()
                .and_then(|refs| refs.head_commit.as_ref())
                .map(|id| fl!("state-hint-rebase-stopped", commit = id.short(7)))
        } else {
            None
        };
        v_flex()
            .m_2()
            .p_2()
            .gap_2()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.warning)
            .text_sm()
            .child(
                h_flex()
                    .gap_1p5()
                    .child(Icon::new(Ph::Warning).size_4().text_color(theme.warning))
                    .child(label),
            )
            .children(hint.map(|hint| {
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(hint)
            }))
            .child(
                h_flex()
                    .gap_1()
                    .when(can_continue, |this| {
                        this.child(
                            Button::new("state-continue")
                                .xsmall()
                                .outline()
                                .label(fl!("state-continue"))
                                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                    this.run(Operation::Continue, window, cx)
                                })),
                        )
                    })
                    .child(
                        Button::new("state-abort")
                            .xsmall()
                            .ghost()
                            .label(fl!("state-abort"))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.run(Operation::Abort, window, cx)
                            })),
                    ),
            )
            .into_any_element()
    }
}

/// The path of submodule `relative` (with `/`) inside the repository at `repo`, in the
/// syntax of `repo`.
pub(super) fn submodule_path(repo: &str, relative: &str) -> String {
    if repo.contains('\\') {
        crate::paths::join(repo, &relative.replace('/', "\\"))
    } else {
        crate::paths::join(repo, relative)
    }
}

/// Whether `name` shows with the sidebar filter (already lower case); everything does
/// while it is empty.
fn matches_filter(filter: &str, name: &str) -> bool {
    filter.is_empty() || name.to_lowercase().contains(filter)
}

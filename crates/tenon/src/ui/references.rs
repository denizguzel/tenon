//! The References view: local branches, remote branches, tags, stashes and worktrees as
//! sortable tables in tabs with their counts, a filter box and clean-up buttons. The rows,
//! their filtering and sorting are in `crate::references`.

use std::ops::Range;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _, WindowExt as _,
    button::Button,
    h_flex,
    input::{Input, InputEvent, InputState},
    menu::ContextMenuExt as _,
    v_flex,
};
use gpui_kit::{
    AnyElement, AppContext as _, ClickEvent, Context, Div, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, TestSupportExt as _,
    UniformListScrollHandle, WeakEntity, Window, div, prelude::FluentBuilder as _, rems,
    uniform_list,
};
use tenon_backend::git_commands::command_lines;
use tenon_model::{Operation, RefDetails, RefsSnapshot};

use super::icons::Ph;
use super::repo::RepoHandle;
use super::repo_view::{RepoView, branch_menu, remote_branch_menu, stash_menu, tag_menu};
use super::repo_view::{sync_chip, worktree_menu};
use super::{dialogs, scroll, style};
use crate::commits;
use crate::i18n::fl;
use crate::references::{self, Column, Kind, Row, Sort, Tab};

pub(super) struct ReferencesView {
    handle: RepoHandle,
    repo_view: WeakEntity<RepoView>,
    refs: Option<RefsSnapshot>,
    details: Option<RefDetails>,
    /// Whether the view is the one shown; the commits behind the rows are read only then.
    active: bool,
    tab: Tab,
    sorts: [Sort; 5],
    filter: Entity<InputState>,
    /// The selected row's key, per tab.
    selected: [Option<String>; 5],
    /// The current tab's rows after filtering and sorting.
    shown: Vec<Row>,
    scrolls: [UniformListScrollHandle; 5],
    load: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl ReferencesView {
    pub(super) fn new(
        handle: RepoHandle,
        repo_view: WeakEntity<RepoView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let filter = cx.new(|cx| {
            InputState::new(window, cx).placeholder(fl!("references-filter-placeholder"))
        });
        let changed = cx.subscribe(&filter, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.rebuild(cx);
            }
        });
        Self {
            handle,
            repo_view,
            refs: None,
            details: None,
            active: false,
            tab: Tab::Branches,
            sorts: Tab::ALL.map(Tab::default_sort),
            filter,
            selected: Default::default(),
            shown: Vec::new(),
            scrolls: Default::default(),
            load: None,
            _subscriptions: vec![changed],
        }
    }

    /// The refs changed: show them, and read their commits again if the view is open.
    pub(super) fn set_refs(&mut self, refs: &RefsSnapshot, cx: &mut Context<Self>) {
        if self.refs.as_ref() == Some(refs) {
            return;
        }
        self.refs = Some(refs.clone());
        self.rebuild(cx);
        self.reload(cx);
    }

    pub(super) fn set_active(&mut self, active: bool, cx: &mut Context<Self>) {
        if self.active == active {
            return;
        }
        self.active = active;
        if active {
            self.reload(cx);
        } else {
            self.load = None;
        }
    }

    pub(super) fn pane_focuses(&self, cx: &gpui_kit::App) -> Vec<FocusHandle> {
        vec![self.filter.focus_handle(cx)]
    }

    /// Reads the commits behind the rows; the rows show without them until they arrive.
    fn reload(&mut self, cx: &mut Context<Self>) {
        if !self.active {
            return;
        }
        let task = self
            .handle
            .call(cx, |backend, repo| backend.ref_details(repo));
        // Replacing the task drops (and so cancels) an older read.
        self.load = Some(cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(details) => {
                    if this.details.as_ref() != Some(&details) {
                        this.details = Some(details);
                        this.rebuild(cx);
                    }
                }
                Err(error) => tracing::warn!("cannot read the refs' commits: {error}"),
            });
        }));
    }

    /// Recomputes the rows of the current tab.
    fn rebuild(&mut self, cx: &mut Context<Self>) {
        self.shown = match &self.refs {
            Some(refs) => {
                let rows = references::rows(self.tab, refs, self.details.as_ref());
                let filter = self.filter.read(cx).value().to_string();
                references::visible(&rows, &filter, self.sorts[self.tab.index()])
            }
            None => Vec::new(),
        };
        cx.notify();
    }

    fn set_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if self.tab != tab {
            self.tab = tab;
            self.rebuild(cx);
        }
    }

    fn sort_by(&mut self, column: Column, cx: &mut Context<Self>) {
        let ix = self.tab.index();
        self.sorts[ix] = self.sorts[ix].clicked(column);
        self.rebuild(cx);
    }

    /// A double click: check out a branch, open a worktree, show a tag's or stash's commit.
    fn activate(&mut self, row: &Row, window: &mut Window, cx: &mut Context<Self>) {
        match &row.kind {
            Kind::Branch { is_head: false } => {
                let target = row.name.clone();
                self.checkout(target, window, cx);
            }
            Kind::RemoteBranch { .. } => self.checkout(row.name.clone(), window, cx),
            Kind::Worktree(worktree) if !worktree.is_current && !worktree.missing => {
                let path =
                    crate::paths::from_backend(self.handle.distro.as_deref(), &worktree.path);
                let _ = self
                    .repo_view
                    .update(cx, |view, cx| view.switch_to(path, cx));
            }
            Kind::Tag | Kind::Stash { .. } => {
                if let Some(commit) = row.commit.clone() {
                    let _ = self
                        .repo_view
                        .update(cx, |view, cx| view.reveal(commit, cx));
                }
            }
            _ => {}
        }
    }

    fn checkout(&self, target: String, window: &mut Window, cx: &mut Context<Self>) {
        self.handle
            .run(Operation::Checkout { target }, window, cx)
            .detach();
    }

    fn merged(&self) -> Vec<String> {
        self.refs
            .as_ref()
            .map(|refs| references::merged_branches(refs, self.details.as_ref()))
            .unwrap_or_default()
    }

    fn prunable(&self) -> Vec<String> {
        self.refs
            .as_ref()
            .map(|refs| {
                references::prunable_worktrees(refs)
                    .iter()
                    .map(|worktree| worktree.path.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// "Delete merged branches (N)": lists them and the commands, then deletes one by one
    /// with `git branch -d`, which refuses a branch that turned out not to be merged.
    fn delete_merged(&self, window: &mut Window, cx: &mut Context<Self>) {
        let names = self.merged();
        if names.is_empty() {
            return;
        }
        let operations: Vec<Operation> = names
            .iter()
            .map(|name| Operation::DeleteBranch {
                name: name.clone(),
                force: false,
            })
            .collect();
        let handle = self.handle.clone();
        let count = names.len();
        cleanup_dialog(
            window,
            cx,
            Cleanup {
                title: fl!("references-delete-merged-title"),
                description: fl!("references-delete-merged-description", count = count),
                list_label: fl!("references-delete-merged-list"),
                items: names,
                notes: Vec::new(),
                commands: operations
                    .iter()
                    .flat_map(|operation| command_lines(operation).unwrap_or_default())
                    .collect(),
                ok: fl!("references-delete-merged-ok"),
            },
            move |window, cx| {
                let handle = handle.clone();
                let operations = operations.clone();
                window
                    .spawn(cx, async move |cx| {
                        let mut deleted = 0;
                        for operation in operations {
                            let Ok(task) =
                                cx.update(|window, cx| handle.run(operation, window, cx))
                            else {
                                return;
                            };
                            if !task.await {
                                break;
                            }
                            deleted += 1;
                        }
                        if deleted > 0 {
                            let _ = cx.update(|window, cx| {
                                window.push_notification(
                                    super::toast::success(fl!(
                                        "references-deleted-merged",
                                        count = deleted
                                    )),
                                    cx,
                                );
                            });
                        }
                    })
                    .detach();
            },
        );
    }

    /// "Prune stale worktrees (N)": lists them, then runs `git worktree prune`.
    fn prune_worktrees(&self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = self.prunable();
        if paths.is_empty() {
            return;
        }
        let handle = self.handle.clone();
        let count = paths.len();
        cleanup_dialog(
            window,
            cx,
            Cleanup {
                title: fl!("references-prune-title"),
                description: fl!("references-prune-description", count = count),
                list_label: fl!("references-prune-list"),
                items: paths,
                notes: Vec::new(),
                commands: command_lines(&Operation::PruneWorktrees).unwrap_or_default(),
                ok: fl!("references-prune-ok"),
            },
            move |window, cx| {
                handle.run(Operation::PruneWorktrees, window, cx).detach();
            },
        );
    }
}

/// What the clean-up confirmation shows (also the sidebar's bulk Delete).
pub(super) struct Cleanup {
    pub(super) title: String,
    pub(super) description: String,
    pub(super) list_label: String,
    /// What would go, one per line.
    pub(super) items: Vec<String>,
    /// Warnings under the list (what stays, what may be lost).
    pub(super) notes: Vec<String>,
    /// The git commands it runs.
    pub(super) commands: Vec<String>,
    pub(super) ok: String,
}

pub(super) fn cleanup_dialog(
    window: &mut Window,
    cx: &mut gpui_kit::App,
    cleanup: Cleanup,
    on_ok: impl Fn(&mut Window, &mut gpui_kit::App) + 'static,
) {
    let on_ok = std::rc::Rc::new(on_ok);
    let cleanup = std::rc::Rc::new(cleanup);
    window.open_dialog(cx, move |dialog, _, cx| {
        let on_ok = std::rc::Rc::clone(&on_ok);
        dialog
            .title(dialogs::heading(
                cleanup.title.clone(),
                Some(cleanup.description.clone().into()),
                cx,
            ))
            .w(dialogs::width(cx))
            .child(
                v_flex()
                    .gap_3()
                    .child(dialogs::code_block(
                        cleanup.list_label.clone(),
                        cleanup.items.clone(),
                        None,
                        cx,
                    ))
                    .children(cleanup.notes.iter().map(|note| {
                        div()
                            .text_sm()
                            .text_color(cx.theme().warning)
                            .child(note.clone())
                    }))
                    .child(dialogs::will_run(cleanup.commands.clone(), cx)),
            )
            .footer(dialogs::footer(cleanup.ok.clone(), true, true))
            .on_ok(move |_, window, cx| {
                on_ok(window, cx);
                true
            })
    });
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64)
}

/// A cell of a column; the widths line the header and the rows up.
fn cell(column: Column) -> Div {
    let cell = h_flex().min_w_0().gap_1().px_1().overflow_hidden();
    match column {
        Column::Name => cell.flex_none().w(rems(17.)),
        Column::Tracking => cell.flex_none().w(rems(12.)),
        Column::Message => cell.flex_1().min_w(rems(6.)),
        Column::Author => cell.flex_none().w(rems(9.)),
        Column::Time => cell.flex_none().w(rems(9.5)),
        Column::Sha => cell.flex_none().w(rems(5.)),
    }
}

fn column_label(tab: Tab, column: Column) -> String {
    match column {
        Column::Name => fl!("references-col-name"),
        Column::Tracking if tab == Tab::Worktrees => fl!("references-col-branch"),
        Column::Tracking => fl!("references-col-tracking"),
        Column::Message if tab == Tab::Stashes => fl!("references-col-stash-message"),
        Column::Message => fl!("references-col-message"),
        Column::Author => fl!("references-col-author"),
        Column::Time => fl!("references-col-time"),
        Column::Sha => fl!("references-col-sha"),
    }
}

fn tab_label(tab: Tab) -> String {
    match tab {
        Tab::Branches => fl!("sidebar-branches"),
        Tab::Remotes => fl!("sidebar-remotes"),
        Tab::Tags => fl!("sidebar-tags"),
        Tab::Stashes => fl!("sidebar-stashes"),
        Tab::Worktrees => fl!("sidebar-worktrees"),
    }
}

impl ReferencesView {
    fn render_tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let counts = self
            .refs
            .as_ref()
            .map(references::counts)
            .unwrap_or_default();
        let mut tabs = style::segmented(cx);
        for tab in Tab::ALL {
            let selected = self.tab == tab;
            let label = tab_label(tab);
            tabs = tabs.child(
                h_flex()
                    .id(("references-tab", tab.index()))
                    .test_support()
                    .role(Role::Tab)
                    .aria_label(label.clone())
                    .aria_selected(selected)
                    .map(|this| style::segment(this, selected, cx))
                    .child(label)
                    .child(
                        div()
                            .px_1p5()
                            .rounded_full()
                            .text_xs()
                            .bg(if selected { theme.primary } else { theme.muted })
                            .text_color(if selected {
                                theme.primary_foreground
                            } else {
                                theme.muted_foreground
                            })
                            .child(counts[tab.index()].to_string()),
                    )
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.set_tab(tab, cx);
                    })),
            );
        }
        tabs.into_any_element()
    }

    fn render_cleanup(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        match self.tab {
            Tab::Branches => {
                let count = self.merged().len();
                Some(
                    Button::new("references-delete-merged")
                        .outline()
                        .small()
                        .icon(Icon::new(Ph::Trash))
                        .label(fl!("references-delete-merged", count = count))
                        .disabled(count == 0)
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.delete_merged(window, cx);
                        }))
                        .into_any_element(),
                )
            }
            Tab::Worktrees => {
                let count = self.prunable().len();
                Some(
                    Button::new("references-prune")
                        .outline()
                        .small()
                        .icon(Icon::new(Ph::Trash))
                        .label(fl!("references-prune", count = count))
                        .disabled(count == 0)
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.prune_worktrees(window, cx);
                        }))
                        .into_any_element(),
                )
            }
            _ => None,
        }
    }

    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let sort = self.sorts[self.tab.index()];
        let mut header = style::pane_bar(cx).gap_0().pr_3p5().text_xs().font_medium();
        for (ix, column) in self.tab.columns().iter().copied().enumerate() {
            let label = column_label(self.tab, column);
            let sorted = sort.column == column;
            header = header.child(
                cell(column)
                    .id(("references-column", ix))
                    .test_support()
                    .role(Role::Button)
                    .aria_label(label.clone())
                    .h_full()
                    .cursor_pointer()
                    .text_color(if sorted {
                        theme.foreground
                    } else {
                        theme.muted_foreground
                    })
                    .child(label)
                    .when(sorted, |this| {
                        this.child(
                            Icon::new(if sort.ascending {
                                Ph::ArrowUp
                            } else {
                                Ph::ArrowDown
                            })
                            .size_3(),
                        )
                    })
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.sort_by(column, cx);
                    })),
            );
        }
        header.into_any_element()
    }

    fn render_rows(&mut self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let now = now();
        let tab = self.tab;
        let view = self.repo_view.upgrade();
        let remotes: Vec<String> = self
            .refs
            .as_ref()
            .map(|refs| refs.remotes.iter().map(|r| r.name.clone()).collect())
            .unwrap_or_default();
        let selected = self.selected[tab.index()].clone();
        range
            .filter_map(|ix| self.shown.get(ix).map(|row| (ix, row.clone())))
            .map(|(ix, row)| {
                let is_selected = selected.as_deref() == Some(row.key.as_str());
                self.render_row(
                    ix,
                    &row,
                    is_selected,
                    now,
                    view.clone(),
                    remotes.clone(),
                    cx,
                )
            })
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_row(
        &self,
        ix: usize,
        row: &Row,
        selected: bool,
        now: i64,
        view: Option<Entity<RepoView>>,
        remotes: Vec<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let tab = self.tab;
        let mono = theme.mono_font_family.clone();
        let muted = theme.muted_foreground;
        let mut line = style::list_row(h_flex(), selected, true, cx)
            .id(("references-row", ix))
            .test_support()
            .role(Role::Row)
            .aria_label(row.name.clone())
            .aria_selected(selected)
            .gap_0()
            .cursor_pointer();
        for column in tab.columns().iter().copied() {
            let content = cell(column);
            let content = match column {
                Column::Name => content
                    .child(
                        Icon::new(name_icon(row))
                            .size_3p5()
                            .flex_none()
                            .text_color(if row.current { theme.primary } else { muted }),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .when(row.current, |this| this.font_semibold())
                            .child(row.name.clone()),
                    )
                    .when(
                        matches!(&row.kind, Kind::Worktree(w) if w.missing),
                        |this| {
                            this.child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(theme.warning)
                                    .child(fl!("worktree-missing")),
                            )
                        },
                    ),
                Column::Tracking => match &row.upstream {
                    Some(upstream) => {
                        let (ahead, behind) = (upstream.ahead, upstream.behind);
                        content
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_color(muted)
                                    .child(upstream.name.clone()),
                            )
                            .when(ahead.is_none() && behind.is_none(), |this| {
                                this.child(
                                    div()
                                        .flex_none()
                                        .text_xs()
                                        .text_color(theme.warning)
                                        .child(fl!("references-upstream-gone")),
                                )
                            })
                            .when(ahead.unwrap_or(0) > 0, |this| {
                                this.child(sync_chip(
                                    Ph::ArrowUp,
                                    ahead.unwrap_or(0),
                                    theme.success,
                                    &theme,
                                ))
                            })
                            .when(behind.unwrap_or(0) > 0, |this| {
                                this.child(sync_chip(
                                    Ph::ArrowDown,
                                    behind.unwrap_or(0),
                                    theme.warning,
                                    &theme,
                                ))
                            })
                    }
                    None => content
                        .text_color(muted)
                        .child(div().min_w_0().truncate().child(row.detail.clone())),
                },
                Column::Message => {
                    content.child(div().min_w_0().truncate().child(row.message.clone()))
                }
                Column::Author => content
                    .text_color(muted)
                    .child(div().min_w_0().truncate().child(row.author.clone())),
                Column::Time => content.text_color(muted).child(
                    div().min_w_0().truncate().child(
                        row.when
                            .as_ref()
                            .map(|when| commits::short_date(when, now))
                            .unwrap_or_default(),
                    ),
                ),
                Column::Sha => content
                    .font_family(mono.clone())
                    .text_xs()
                    .text_color(muted)
                    .child(
                        row.commit
                            .as_ref()
                            .map(|id| id.short(7).to_owned())
                            .unwrap_or_default(),
                    ),
            };
            line = line.child(content);
        }
        let key = row.key.clone();
        let activated = row.clone();
        let line = line.on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
            this.selected[this.tab.index()] = Some(key.clone());
            if event.click_count() >= 2 {
                this.activate(&activated, window, cx);
            }
            cx.notify();
        }));
        let kind = row.kind.clone();
        let name = row.name.clone();
        let distro = self.handle.distro.clone();
        let row = div().child(line);
        let Some(view) = view else {
            return row.into_any_element();
        };
        row.context_menu(move |menu, window, cx| match &kind {
            Kind::Branch { is_head } => branch_menu(menu, &view, &name, *is_head, window, cx),
            Kind::RemoteBranch { remote, branch } => {
                remote_branch_menu(menu, &view, remote, branch, cx)
            }
            Kind::Tag => tag_menu(menu, &view, &name, &remotes),
            Kind::Stash { index } => stash_menu(menu, &view, *index),
            Kind::Worktree(worktree) => {
                let ui_path = crate::paths::from_backend(distro.as_deref(), &worktree.path);
                worktree_menu(menu, &view, worktree, &ui_path)
            }
        })
        .into_any_element()
    }
}

fn name_icon(row: &Row) -> Ph {
    match &row.kind {
        Kind::Branch { is_head: true } => Ph::Check,
        Kind::Branch { .. } => Ph::GitBranch,
        Kind::RemoteBranch { .. } => Ph::Cloud,
        Kind::Tag => Ph::Tag,
        Kind::Stash { .. } => Ph::Archive,
        Kind::Worktree(worktree) if worktree.is_current => Ph::Check,
        Kind::Worktree(worktree) if worktree.missing => Ph::FolderDashed,
        Kind::Worktree(worktree) if worktree.locked => Ph::FolderLock,
        Kind::Worktree(_) => Ph::FolderNotch,
    }
}

impl Render for ReferencesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let tab = self.tab;
        let empty = if self.shown.is_empty() {
            let filtered = !self.filter.read(cx).value().trim().is_empty();
            Some(if filtered {
                fl!("references-no-match")
            } else {
                fl!("references-empty")
            })
        } else {
            None
        };
        let scroll = self.scrolls[tab.index()].clone();
        let body = match empty {
            Some(text) => style::centered_text(text, &theme),
            None => scroll::with_scrollbar(
                uniform_list(
                    SharedString::from(format!("references-{}", tab.index())),
                    self.shown.len(),
                    cx.processor(|this, range: Range<usize>, _, cx| this.render_rows(range, cx)),
                )
                .track_scroll(&scroll)
                .size_full(),
                &scroll,
            ),
        };
        let toolbar = h_flex()
            .flex_none()
            .gap_3()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(theme.border)
            .child(self.render_tabs(cx))
            .child(
                div().w(rems(16.)).child(
                    Input::new(&self.filter).small().cleanable(true).prefix(
                        Icon::new(Ph::MagnifyingGlass)
                            .size_3p5()
                            .text_color(theme.muted_foreground),
                    ),
                ),
            )
            .child(div().flex_1())
            .children(self.render_cleanup(cx));
        v_flex()
            .id("references")
            .size_full()
            .min_h_0()
            .bg(theme.background)
            .child(toolbar)
            .child(self.render_header(cx))
            .child(div().flex_1().min_h_0().child(body))
    }
}

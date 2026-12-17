//! The References view: local branches, remote branches, tags, stashes and worktrees as
//! sortable tables in tabs with their counts, a filter box and clean-up buttons. The rows,
//! their filtering and sorting are in `crate::references`.

use crate::ui::toast::ToastExt as _;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _, WindowExt as _, h_flex,
    input::{InputEvent, InputState},
    v_flex,
};
use gpui_kit::{
    AnyElement, AppContext as _, ClickEvent, Context, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString, Styled as _,
    Subscription, Task, UniformListScrollHandle, WeakEntity, Window, div,
    prelude::FluentBuilder as _, rems,
};
use tenon_backend::git_commands::command_lines;
use tenon_kit::controls::{ActionButton, SearchField, Segment, Segmented};
use tenon_kit::feedback::EmptyState;
use tenon_kit::foundations::tokens::{icon, width};
use tenon_kit::git::AheadBehind;
use tenon_kit::menu::Menu;
use tenon_kit::table::{Column as TableColumn, DataTable, SortDirection, SortState, TableRow};
use tenon_model::{Operation, RefDetails, RefsSnapshot};

use super::dialogs;
use super::icons::Ph;
use super::repo::RepoHandle;
use super::repo_view::worktree_menu;
use super::repo_view::{RepoView, branch_menu, remote_branch_menu, stash_menu, tag_menu};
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
    shown: Rc<Vec<Row>>,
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
            shown: Rc::default(),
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
        self.shown = Rc::new(match &self.refs {
            Some(refs) => {
                let rows = references::rows(self.tab, refs, self.details.as_ref());
                let filter = self.filter.read(cx).value().to_string();
                references::visible(&rows, &filter, self.sorts[self.tab.index()])
            }
            None => Vec::new(),
        });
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
                                window.push_toast(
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
        let counts = self
            .refs
            .as_ref()
            .map(references::counts)
            .unwrap_or_default();
        let segments = Tab::ALL
            .iter()
            .map(|tab| Segment::new(tab_label(*tab)).count(counts[tab.index()]));
        let entity = cx.entity();
        Segmented::new("references-tabs", segments)
            .selected(self.tab.index())
            .on_change(move |ix, _, cx| {
                if let Some(tab) = Tab::ALL.get(ix).copied() {
                    entity.update(cx, |this, cx| this.set_tab(tab, cx));
                }
            })
            .into_any_element()
    }

    fn render_cleanup(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        match self.tab {
            Tab::Branches => {
                let count = self.merged().len();
                Some(
                    ActionButton::outline(
                        "references-delete-merged",
                        fl!("references-delete-merged", count = count),
                    )
                    .small()
                    .icon(Ph::Trash)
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
                    ActionButton::outline(
                        "references-prune",
                        fl!("references-prune", count = count),
                    )
                    .small()
                    .icon(Ph::Trash)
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

    /// The tab's columns as the table draws them, in the widths the cells line up by.
    fn table_columns(&self) -> Vec<TableColumn> {
        let tab = self.tab;
        tab.columns()
            .iter()
            .map(|column| {
                let spec = TableColumn::new(column_label(tab, *column)).sortable();
                match column {
                    Column::Name => spec.width(rems(17.)),
                    Column::Tracking => spec.width(rems(12.)),
                    Column::Message => spec.min_width(rems(6.)),
                    Column::Author => spec.width(rems(9.)),
                    Column::Time => spec.width(rems(9.5)),
                    Column::Sha => spec.width(rems(5.)),
                }
            })
            .collect()
    }

    /// The table of the current tab: header, sorting, rows, selection and the empty text.
    fn render_table(&self, cx: &mut Context<Self>) -> AnyElement {
        let tab = self.tab;
        let sort = self.sorts[tab.index()];
        let state = tab
            .columns()
            .iter()
            .position(|column| *column == sort.column)
            .map(|ix| {
                SortState::new(
                    ix,
                    if sort.ascending {
                        SortDirection::Ascending
                    } else {
                        SortDirection::Descending
                    },
                )
            });
        let selected = self.selected[tab.index()]
            .as_deref()
            .and_then(|key| self.shown.iter().position(|row| row.key == key));
        let empty = if self.filter.read(cx).value().trim().is_empty() {
            fl!("references-empty")
        } else {
            fl!("references-no-match")
        };
        let context = RowContext {
            tab,
            now: now(),
            view: self.repo_view.upgrade(),
            remotes: Rc::new(
                self.refs
                    .as_ref()
                    .map(|refs| refs.remotes.iter().map(|r| r.name.clone()).collect())
                    .unwrap_or_default(),
            ),
            distro: self.handle.distro.as_ref().map(ToString::to_string),
        };
        let shown = Rc::clone(&self.shown);
        let (menu_rows, menu_context) = (Rc::clone(&self.shown), context.clone());
        let (sort_view, click_view) = (cx.entity(), cx.entity());
        let click_rows = Rc::clone(&self.shown);
        DataTable::new(
            SharedString::from(format!("references-{}", tab.index())),
            self.table_columns(),
        )
        .sort(state)
        .on_sort(move |ix, _, cx| {
            if let Some(column) = tab.columns().get(ix).copied() {
                sort_view.update(cx, |this, cx| this.sort_by(column, cx));
            }
        })
        .selected(selected)
        .scroll(&self.scrolls[tab.index()])
        .rows(shown.len(), move |range, _, cx| {
            range
                .filter_map(|ix| shown.get(ix))
                .map(|row| table_row(row, &context, cx))
                .collect()
        })
        .row_menu(move |ix, _, cx| match menu_rows.get(ix) {
            Some(row) => row_menu(row, &menu_context, cx),
            None => Menu::new(),
        })
        .on_row_click(move |ix, event, window, cx| {
            let Some(row) = click_rows.get(ix).cloned() else {
                return;
            };
            click_view.update(cx, |this, cx| {
                this.selected[this.tab.index()] = Some(row.key.clone());
                if event.click_count() >= 2 {
                    this.activate(&row, window, cx);
                }
                cx.notify();
            });
        })
        .empty(EmptyState::line("references-empty", empty))
        .into_any_element()
    }
}

/// What a row's cells and menu need besides the row.
#[derive(Clone)]
struct RowContext {
    tab: Tab,
    now: i64,
    view: Option<Entity<RepoView>>,
    remotes: Rc<Vec<String>>,
    distro: Option<String>,
}

/// The cells of one row, one per column of its tab, and its context menu.
fn table_row(row: &Row, context: &RowContext, cx: &gpui_kit::App) -> TableRow {
    let theme = cx.theme();
    let (muted, primary, warning) = (theme.muted_foreground, theme.primary, theme.warning);
    let mono = theme.mono_font_family.clone();
    let text = |text: String| div().min_w_0().truncate().child(text);
    let mut line = TableRow::new().label(row.name.clone());
    for column in context.tab.columns().iter().copied() {
        let cell = match column {
            Column::Name => h_flex()
                .min_w_0()
                .gap_1()
                .child(
                    gpui_kit::component::Icon::new(name_icon(row))
                        .size(icon::SMALL)
                        .flex_none()
                        .text_color(if row.current { primary } else { muted }),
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
                                .text_color(warning)
                                .child(fl!("worktree-missing")),
                        )
                    },
                )
                .into_any_element(),
            Column::Tracking => match &row.upstream {
                Some(upstream) => {
                    let (ahead, behind) = (upstream.ahead, upstream.behind);
                    let mut counts = AheadBehind::new(ahead.unwrap_or(0), behind.unwrap_or(0));
                    if ahead.is_none() && behind.is_none() {
                        counts = counts.gone(fl!("references-upstream-gone"));
                    }
                    h_flex()
                        .min_w_0()
                        .gap_1()
                        .text_color(muted)
                        .child(text(upstream.name.clone()))
                        .child(counts)
                        .into_any_element()
                }
                None => text(row.detail.clone())
                    .text_color(muted)
                    .into_any_element(),
            },
            Column::Message => text(row.message.clone()).into_any_element(),
            Column::Author => text(row.author.clone())
                .text_color(muted)
                .into_any_element(),
            Column::Time => text(
                row.when
                    .as_ref()
                    .map(|when| commits::short_date(when, context.now))
                    .unwrap_or_default(),
            )
            .text_color(muted)
            .into_any_element(),
            Column::Sha => div()
                .font_family(mono.clone())
                .text_xs()
                .text_color(muted)
                .child(
                    row.commit
                        .as_ref()
                        .map(|id| id.short(7).to_owned())
                        .unwrap_or_default(),
                )
                .into_any_element(),
        };
        line = line.cell(cell);
    }
    line
}

/// The context menu of a row; empty while the repository's view is gone.
fn row_menu(row: &Row, context: &RowContext, cx: &gpui_kit::App) -> Menu {
    let Some(view) = context.view.as_ref() else {
        return Menu::new();
    };
    let name = row.name.as_str();
    match &row.kind {
        Kind::Branch { is_head } => branch_menu(view, name, *is_head, cx),
        Kind::RemoteBranch { remote, branch } => remote_branch_menu(view, remote, branch, cx),
        Kind::Tag => tag_menu(view, name, &context.remotes),
        Kind::Stash { index } => stash_menu(view, *index),
        Kind::Worktree(worktree) => {
            let ui_path = crate::paths::from_backend(context.distro.as_deref(), &worktree.path);
            worktree_menu(view, worktree, &ui_path)
        }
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
        let theme = cx.theme();
        let (background, border) = (theme.background, theme.border);
        let toolbar = h_flex()
            .flex_none()
            .gap_3()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(border)
            .child(self.render_tabs(cx))
            .child(
                SearchField::new(&self.filter, fl!("references-filter-placeholder"))
                    .width(width::SEARCH_FIELD),
            )
            .child(div().flex_1())
            .children(self.render_cleanup(cx));
        v_flex()
            .id("references")
            .size_full()
            .min_h_0()
            .bg(background)
            .child(toolbar)
            .child(div().flex_1().min_h_0().child(self.render_table(cx)))
    }
}

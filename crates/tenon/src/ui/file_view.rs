//! The history and blame of one file, in a large dialog with two tabs.

use std::ops::Range;

use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, Theme, WindowExt as _,
    diff::{DiffFile, DiffState},
    h_flex,
    tab::{Tab, TabBar},
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, ElementId, Entity,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollStrategy, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, UniformListScrollHandle, Window,
    div, prelude::FluentBuilder as _, px, rems, uniform_list,
};
use tenon_model::{
    Blame, CommitId, CommitSummary, DiffContent, DiffOptions, DiffTarget, Error, ErrorKind,
    LogQuery,
};

use super::code_view::{CodeText, CodeView, Margin};
use super::diff_settings;
use super::diff_view;
use super::repo::RepoHandle;
use crate::blame::{self, LineMeta};
use crate::commits;
use crate::i18n::fl;
use crate::text;

/// Commits per request of the file's history.
const PAGE: u32 = 100;
/// How close to the end of the list the next page is requested.
const PREFETCH: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FileTab {
    History,
    Blame,
}

enum Load<T> {
    Idle,
    Loading,
    Ready(T),
    Failed(Error),
}

struct HistoryRow {
    summary: CommitSummary,
    date: SharedString,
    /// The file's path in this commit; differs from the dialog's path before a rename.
    path: String,
}

struct HistoryList {
    rows: Vec<HistoryRow>,
    has_more: bool,
    loading_more: bool,
}

enum DiffShown {
    Idle,
    Loading,
    /// The text is in the view's `DiffState`; an SVG also has its pictures.
    Text(Option<super::preview::PreviewView>),
    Binary,
    Preview(super::preview::PreviewView),
    TooLarge,
    Unchanged,
    Failed(Error),
}

struct Blamed {
    blame: Blame,
    text: CodeText,
    meta: Vec<LineMeta>,
}

pub(super) struct FileView {
    repo: RepoHandle,
    path: String,
    /// The commit the blame is taken at; `None` blames the worktree.
    rev: Option<CommitId>,
    tab: FileTab,

    history: Load<HistoryList>,
    history_scroll: UniformListScrollHandle,
    selected: Option<CommitId>,
    /// A commit to scroll to once the history has loaded far enough to contain it.
    reveal: Option<CommitId>,
    diff: Entity<DiffState>,
    diff_shown: DiffShown,
    /// The options the shown diff was made with.
    diff_options: DiffOptions,
    /// The keyboard's line cursor in the diff.
    diff_keys: diff_view::DiffKeys,
    _settings: Subscription,

    blamed: Load<Blamed>,
    blame_scroll: UniformListScrollHandle,
}

/// Opens the dialog for `path` (relative to the repository root).
pub(super) fn open(
    repo: RepoHandle,
    path: String,
    tab: FileTab,
    rev: Option<CommitId>,
    window: &mut Window,
    cx: &mut App,
) {
    let view = cx.new(|cx| FileView::new(repo, path.clone(), rev, tab, cx));
    let viewport = window.viewport_size();
    let width = viewport.width * 0.9;
    let height = (viewport.height - px(128.)).max(px(320.));
    let title = SharedString::from(path);
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title(title.clone())
            .w(width)
            .max_w(width)
            .margin_top(px(24.))
            .child(div().h(height).child(view.clone()))
    });
}

impl FileView {
    fn new(
        repo: RepoHandle,
        path: String,
        rev: Option<CommitId>,
        tab: FileTab,
        cx: &mut Context<Self>,
    ) -> Self {
        let diff = diff_view::new_state(cx);
        let settings = cx.observe_global::<diff_settings::DiffSettings>(|this, cx| {
            if diff_view::follow_settings(&this.diff, &mut this.diff_options, cx)
                && let Some(id) = this.selected.clone()
            {
                this.select(id, cx);
            }
            cx.notify();
        });
        let mut this = Self {
            repo,
            path,
            rev,
            tab,
            history: Load::Idle,
            history_scroll: UniformListScrollHandle::new(),
            selected: None,
            reveal: None,
            diff,
            diff_shown: DiffShown::Idle,
            diff_options: diff_settings::options(cx),
            diff_keys: diff_view::DiffKeys::default(),
            _settings: settings,
            blamed: Load::Idle,
            blame_scroll: UniformListScrollHandle::new(),
        };
        this.prepare(cx);
        this
    }

    /// Loads what the visible tab needs.
    fn prepare(&mut self, cx: &mut Context<Self>) {
        match self.tab {
            FileTab::History if matches!(self.history, Load::Idle) => self.load_history(cx),
            FileTab::Blame if matches!(self.blamed, Load::Idle) => self.load_blame(cx),
            _ => {}
        }
    }

    fn set_tab(&mut self, tab: FileTab, cx: &mut Context<Self>) {
        self.tab = tab;
        self.prepare(cx);
        cx.notify();
    }

    fn log_query(&self, offset: usize) -> LogQuery {
        LogQuery {
            offset: offset as u32,
            limit: PAGE,
            path: Some(self.path.clone()),
            search: None,
            ..Default::default()
        }
    }

    fn history_rows(&self, page: tenon_model::LogPage) -> Vec<HistoryRow> {
        let mut paths = page.paths.into_iter();
        page.commits
            .into_iter()
            .map(|summary| HistoryRow {
                date: commits::format_date(&summary.author).into(),
                summary,
                path: paths.next().unwrap_or_else(|| self.path.clone()),
            })
            .collect()
    }

    fn load_history(&mut self, cx: &mut Context<Self>) {
        self.history = Load::Loading;
        let query = self.log_query(0);
        let task = self
            .repo
            .call(cx, move |backend, id| backend.log(id, query));
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(page) => {
                        let first = page.commits.first().map(|c| c.id.clone());
                        let has_more = page.has_more;
                        this.history = Load::Ready(HistoryList {
                            rows: this.history_rows(page),
                            has_more,
                            loading_more: false,
                        });
                        if this.selected.is_none()
                            && let Some(first) = first
                        {
                            this.select(first, cx);
                        }
                        this.try_reveal(cx);
                    }
                    Err(error) => {
                        tracing::warn!("reading the file history failed: {error}");
                        this.history = Load::Failed(error);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn load_more(&mut self, cx: &mut Context<Self>) {
        let Load::Ready(list) = &self.history else {
            return;
        };
        if list.loading_more || !list.has_more {
            return;
        }
        let query = self.log_query(list.rows.len());
        if let Load::Ready(list) = &mut self.history {
            list.loading_more = true;
        }
        let task = self
            .repo
            .call(cx, move |backend, id| backend.log(id, query));
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let rows = result.map(|page| (page.has_more, this.history_rows(page)));
                let Load::Ready(list) = &mut this.history else {
                    return;
                };
                list.loading_more = false;
                match rows {
                    Ok((has_more, rows)) => {
                        list.has_more = has_more;
                        list.rows.extend(rows);
                    }
                    Err(error) => {
                        tracing::warn!("reading more of the file history failed: {error}");
                        list.has_more = false;
                    }
                }
                this.try_reveal(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Shows the changes one commit made to the file.
    fn select(&mut self, id: CommitId, cx: &mut Context<Self>) {
        self.selected = Some(id.clone());
        self.diff_shown = DiffShown::Loading;
        let path = match &self.history {
            Load::Ready(list) => list
                .rows
                .iter()
                .find(|row| row.summary.id == id)
                .map(|row| row.path.clone()),
            _ => None,
        };
        let target = DiffTarget::Commit {
            id: id.clone(),
            path: path.unwrap_or_else(|| self.path.clone()),
        };
        let options = self.diff_options.clone();
        let task = self.repo.call(cx, move |backend, repo| {
            super::preview::diff(backend, repo, target, options)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let root = this.repo.path.clone();
                if this.selected.as_ref() != Some(&id) {
                    return;
                }
                this.diff_shown = match result {
                    Ok((diff, image)) => match diff.content {
                        DiffContent::Text { patch } => match DiffFile::parse(&patch) {
                            Ok(files) => {
                                this.diff_keys.set_patch(&patch, false);
                                this.diff.update(cx, |state, cx| state.set_files(files, cx));
                                DiffShown::Text(image.map(|image| image.into_view(&root, None, cx)))
                            }
                            Err(error) => DiffShown::Failed(Error::new(
                                ErrorKind::Internal,
                                format!("cannot parse the diff of {}: {error}", this.path),
                            )),
                        },
                        DiffContent::Binary => image.map_or(DiffShown::Binary, |image| {
                            DiffShown::Preview(image.into_view(&root, None, cx))
                        }),
                        DiffContent::TooLarge { .. } => DiffShown::TooLarge,
                        DiffContent::Unchanged => DiffShown::Unchanged,
                    },
                    Err(error) => DiffShown::Failed(error),
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Switches to the history with `id` selected.
    fn show_commit(&mut self, id: CommitId, cx: &mut Context<Self>) {
        self.tab = FileTab::History;
        self.select(id.clone(), cx);
        self.prepare(cx);
        self.reveal = Some(id);
        self.try_reveal(cx);
        cx.notify();
    }

    /// Scrolls to the commit to reveal, loading further pages while it is not there yet.
    fn try_reveal(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.reveal.clone() else {
            return;
        };
        let Load::Ready(list) = &self.history else {
            return;
        };
        if let Some(ix) = list.rows.iter().position(|row| row.summary.id == id) {
            self.history_scroll
                .scroll_to_item(ix, ScrollStrategy::Center);
            self.reveal = None;
        } else if list.has_more {
            self.load_more(cx);
        } else {
            self.reveal = None;
        }
    }

    fn load_blame(&mut self, cx: &mut Context<Self>) {
        self.blamed = Load::Loading;
        let path = self.path.clone();
        let rev = self.rev.clone();
        let path_for_colors = path.clone();
        let theme = cx.theme().highlight_theme.clone();
        let task = self
            .repo
            .call(cx, move |backend, id| backend.blame(id, path, rev));
        cx.spawn(async move |this, cx| {
            let result = task.await;
            // Syntax colors, computed in the background while the plain text shows.
            let colors = result.as_ref().ok().map(|blame| {
                let (path, lines) = (path_for_colors.clone(), blame.lines.clone());
                let theme = theme.clone();
                cx.background_spawn(async move {
                    super::code_view::syntax_styles(&path, &lines, &theme)
                })
            });
            let _ = this.update(cx, |this, cx| {
                this.blamed = match result {
                    Ok(blame) => Load::Ready(Blamed {
                        meta: blame::line_meta(&blame),
                        text: CodeText::from_lines(&blame.lines),
                        blame,
                    }),
                    Err(error) => {
                        tracing::warn!("blaming the file failed: {error}");
                        Load::Failed(error)
                    }
                };
                cx.notify();
            });
            if let Some(colors) = colors {
                let styles = colors.await;
                let _ = this.update(cx, |this, cx| {
                    if let Load::Ready(blamed) = &mut this.blamed {
                        blamed.text = std::mem::take(&mut blamed.text).with_styles(styles);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
        cx.notify();
    }
}

impl Render for FileView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let view = cx.entity();
        let selected_tab = match self.tab {
            FileTab::History => 0,
            FileTab::Blame => 1,
        };
        let tabs = TabBar::new("file-tabs")
            .underline()
            .large()
            .selected_index(selected_tab)
            .on_click(move |ix, _, cx| {
                let tab = if *ix == 0 {
                    FileTab::History
                } else {
                    FileTab::Blame
                };
                view.update(cx, |this, cx| this.set_tab(tab, cx));
            })
            .child(Tab::new().label(fl!("file-tab-history")))
            .child(Tab::new().label(fl!("file-tab-blame")));
        let body = match self.tab {
            FileTab::History => self.render_history(&theme, window, cx),
            FileTab::Blame => self.render_blame(&theme, window, cx),
        };
        v_flex()
            .size_full()
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius)
            .overflow_hidden()
            .child(
                div()
                    .flex_none()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(tabs),
            )
            .child(div().flex_1().min_h_0().child(body))
    }
}

impl FileView {
    fn render_history(
        &mut self,
        theme: &Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let list: AnyElement = match &self.history {
            Load::Idle | Load::Loading => div().into_any_element(),
            Load::Failed(error) => crate::ui::style::centered_text(text::error(error), theme),
            Load::Ready(list) if list.rows.is_empty() => {
                crate::ui::style::centered_text(fl!("file-history-empty"), theme)
            }
            Load::Ready(list) => super::scroll::with_scrollbar(
                uniform_list(
                    "file-history",
                    list.rows.len(),
                    cx.processor(|this, range: Range<usize>, _, cx| {
                        this.render_commit_rows(range, cx)
                    }),
                )
                .track_scroll(&self.history_scroll)
                .size_full(),
                &self.history_scroll,
            ),
        };
        // The selected commit and the file's path in it (it differs before a rename).
        let selected = match (&self.history, &self.selected) {
            (Load::Ready(list), Some(id)) => list.rows.iter().find(|row| &row.summary.id == id),
            _ => None,
        };
        let title = h_flex()
            .min_w_0()
            .gap_2()
            .text_sm()
            .children(selected.map(|row| {
                div()
                    .flex_none()
                    .font_family(theme.mono_font_family.clone())
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(row.summary.id.short(7).to_owned())
            }))
            .children(selected.map(|row| div().min_w_0().truncate().child(row.path.clone())));
        let right = match &self.diff_shown {
            DiffShown::Idle => crate::ui::style::centered_text(fl!("file-history-select"), theme),
            DiffShown::Loading => div().into_any_element(),
            DiffShown::Text(image) => {
                let diff = diff_view::diff(&self.diff, cx);
                let diff = diff_view::keyboard(diff, &self.diff_keys, &self.diff, window, cx);
                super::preview::with_diff(image.as_ref(), diff, cx)
            }
            DiffShown::Binary => {
                crate::ui::style::centered_text(fl!("commit-detail-binary"), theme)
            }
            DiffShown::Preview(view) => super::preview::alone(view, cx),
            DiffShown::TooLarge => {
                crate::ui::style::centered_text(fl!("diff-too-large-title"), theme)
            }
            DiffShown::Unchanged => {
                crate::ui::style::centered_text(fl!("commit-detail-unchanged"), theme)
            }
            DiffShown::Failed(error) => crate::ui::style::centered_text(text::error(error), theme),
        };
        h_flex()
            .size_full()
            .child(
                div()
                    .w(rems(26.))
                    .flex_none()
                    .h_full()
                    .border_r_1()
                    .border_color(theme.border)
                    .child(list),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(diff_view::header(title, None, &self.diff, cx))
                    .child(div().flex_1().min_h_0().child(right)),
            )
            .into_any_element()
    }

    fn render_commit_rows(
        &mut self,
        range: Range<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let count = match &self.history {
            Load::Ready(list) => list.rows.len(),
            _ => 0,
        };
        if range.end + PREFETCH >= count {
            self.load_more(cx);
        }
        let theme = cx.theme().clone();
        let Load::Ready(list) = &self.history else {
            return Vec::new();
        };
        range
            .filter_map(|ix| {
                let row = list.rows.get(ix)?;
                let id = row.summary.id.clone();
                let selected = self.selected.as_ref() == Some(&id);
                Some(
                    v_flex()
                        .id(ElementId::from(("file-commit", ix)))
                        .w_full()
                        .h_10()
                        .px_2()
                        .justify_center()
                        .when(selected, |this| this.bg(theme.list_active))
                        .when(!selected, |this| {
                            this.hover(|this| this.bg(theme.list_hover))
                        })
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.select(id.clone(), cx);
                        }))
                        .child(
                            div()
                                .truncate()
                                .text_sm()
                                .child(row.summary.summary.clone()),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .gap_2()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .child(row.summary.author.name.clone()),
                                )
                                .child(div().flex_none().child(row.date.clone()))
                                .child(
                                    div()
                                        .flex_none()
                                        .font_family(theme.mono_font_family.clone())
                                        .child(row.summary.id.short(7).to_owned()),
                                ),
                        )
                        .into_any_element(),
                )
            })
            .collect()
    }

    fn render_blame(
        &mut self,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match &self.blamed {
            Load::Idle | Load::Loading => div().into_any_element(),
            Load::Failed(error) => crate::ui::style::centered_text(text::error(error), theme),
            Load::Ready(blamed) if blamed.text.is_empty() => {
                crate::ui::style::centered_text(fl!("file-blame-empty"), theme)
            }
            Load::Ready(blamed) => CodeView::new("file-blame", &blamed.text, &self.blame_scroll)
                .margin(
                    rems(18.).to_pixels(window.rem_size()),
                    |this: &mut Self, ix, _, cx| this.blame_margin(ix, cx),
                )
                .render(window, cx),
        }
    }

    /// Blame's column left of a line: the commit, author and date on a hunk's first line,
    /// the whole hunk clickable, hunks shaded in turns.
    fn blame_margin(&mut self, ix: usize, cx: &mut Context<Self>) -> Margin {
        let theme = cx.theme().clone();
        let Load::Ready(blamed) = &self.blamed else {
            return Margin::default();
        };
        let Some((meta, hunk)) = blamed
            .meta
            .get(ix)
            .and_then(|meta| Some((meta, blamed.blame.hunks.get(meta.hunk)?)))
        else {
            return Margin::default();
        };
        let uncommitted = blame::is_uncommitted(&hunk.commit);
        let id = hunk.commit.clone();
        let summary = if uncommitted {
            fl!("file-blame-uncommitted")
        } else {
            fl!(
                "file-blame-tooltip",
                summary = hunk.summary.as_str(),
                author = hunk.author.name.as_str(),
                date = blame::short_date(&hunk.author)
            )
        };
        let gutter = h_flex()
            .id(ElementId::from(("blame-gutter", ix)))
            .size_full()
            .px_2()
            .gap_2()
            .text_color(theme.muted_foreground)
            .when(!uncommitted, |this| {
                this.hover(|this| this.bg(theme.list_hover))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.show_commit(id.clone(), cx);
                    }))
            })
            .tooltip(move |window, cx| Tooltip::new(summary.clone()).build(window, cx))
            .when(meta.first, |this| {
                if uncommitted {
                    this.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(fl!("file-blame-uncommitted")),
                    )
                } else {
                    this.child(
                        div()
                            .flex_none()
                            .text_color(theme.foreground)
                            .child(hunk.commit.short(7).to_owned()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(hunk.author.name.clone()),
                    )
                    .child(div().flex_none().child(blame::short_date(&hunk.author)))
                }
            });
        Margin {
            element: Some(gutter.into_any_element()),
            background: Some(if meta.shaded {
                theme.muted
            } else {
                theme.background
            }),
        }
    }
}

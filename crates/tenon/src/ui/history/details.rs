//! The details pane below the commit list: Commit, Changes and File Tree tabs.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use tenon_kit::menu::ContextMenuExt as _;

use crate::ui::icons::Ph;
use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _, diff::DiffFile, h_flex, text::TextView, tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, Role, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, relative, rems,
};
use tenon_kit::code::{BinaryFilePlaceholder, LargeFileNotice};
use tenon_kit::controls::{ActionButton, Segment, Segmented};
use tenon_kit::feedback::EmptyState;
use tenon_kit::foundations::tokens::height;
use tenon_kit::foundations::{FileStatus, StatusLetter};
use tenon_kit::git::{LONG_SHA, ShortSha};
use tenon_kit::layout::{ScrollArea, Split, SplitSize};
use tenon_kit::list::PaneBar;
use tenon_kit::menu::{Menu, MenuItem};
use tenon_kit::table::VirtualList;
use tenon_kit::tree::TreeRow as KitTreeRow;
use tenon_model::{
    CommitDetails, CommitId, DiffContent, DiffTarget, FileChange, FileContent, Signature,
    TreeEntry, TreeEntryKind,
};

use super::{DetailTab, HistoryView, Loadable, Selected, ShowLocalChanges, paint};
use crate::commits;
use crate::i18n::fl;
use crate::text;
use crate::ui::code_view::{CodeText, CodeView};
use crate::ui::file_view::{self, FileTab};
use crate::ui::repo::RepoHandle;
use crate::ui::{avatars, diff_settings, diff_view, pane_sizes};

/// The most of the details' height an open commit message takes; it scrolls past that.
const MESSAGE_MAX_SHARE: f32 = 0.4;
/// The refs the closed summary shows before `+N`.
const SUMMARY_MAX_REFS: usize = 3;
/// A subject longer than this many characters is cut after [`SUBJECT_LINES`] lines until
/// the summary is opened.
const SUBJECT_MAX_CHARS: usize = 240;
const SUBJECT_LINES: usize = 3;
/// The files column's least and most width beside the diff, in rems.
const COMMIT_MIN_REMS: f32 = 15.;
const COMMIT_MAX_REMS: f32 = 56.25;
/// The author's avatar in the commit's summary, in rems.
const AVATAR_REMS: f32 = 2.25;

/// Opens or closes the commit message, for every commit and repository.
fn toggle_message(cx: &mut App) {
    crate::ui::update_view_options(cx, |view| view.message_shown = !view.message_shown);
}

/// Whether a click ended a drag over the subject, or is a further click of a double one:
/// both select text and must not open or close the message.
fn selects_text(event: &ClickEvent) -> bool {
    const SLOP: f32 = 3.;
    match event {
        ClickEvent::Mouse(click) => {
            let moved = click.up.position - click.down.position;
            click.up.click_count > 1
                || moved.x.as_f32().abs() > SLOP
                || moved.y.as_f32().abs() > SLOP
        }
        _ => false,
    }
}

pub(super) struct Details {
    pub(super) id: CommitId,
    pub(super) data: Loadable<CommitDetails>,
    /// The file selected in the Changes tab.
    file: Option<String>,
    diff: DiffShown,
    tree: TreeState,
    /// The Changes tab's rows: the files, with their folders between them in the tree
    /// view.
    lines: Vec<FileLine>,
    lines_tree: bool,
    /// Folders closed in the tree view, by path.
    collapsed: std::collections::BTreeSet<String>,
}

use crate::changes::TreeLine as FileLine;

impl Details {
    /// Whether the Changes tab shows a text diff.
    pub(super) fn shows_text_diff(&self) -> bool {
        matches!(self.diff, DiffShown::Text(_))
    }

    /// Lays out the Changes tab's rows as a list or a folder tree.
    pub(super) fn arrange_files(&mut self, tree: bool) {
        self.lines_tree = tree;
        let Loadable::Ready(data) = &self.data else {
            self.lines.clear();
            return;
        };
        if !tree {
            self.lines = (0..data.files.len())
                .map(|ix| FileLine::File { ix, depth: 0 })
                .collect();
            return;
        }
        let items: Vec<(usize, &str)> = data
            .files
            .iter()
            .enumerate()
            .map(|(ix, file)| (ix, file.path.as_str()))
            .collect();
        let refs: Vec<&(usize, &str)> = items.iter().collect();
        let lines = crate::ref_tree::rows(&refs, |item| item.1, "", 0, true, |_| true)
            .into_iter()
            .map(|row| match row {
                crate::ref_tree::TreeRow::Folder {
                    key, name, depth, ..
                } => FileLine::Folder {
                    name: name.to_owned(),
                    // Keys are `<prefix>:<path>`, with an empty prefix here.
                    path: key.strip_prefix(':').unwrap_or(&key).to_owned(),
                    depth,
                },
                crate::ref_tree::TreeRow::Item { item, depth, .. } => {
                    FileLine::File { ix: item.0, depth }
                }
            })
            .collect();
        self.lines =
            crate::changes::hide_collapsed(crate::changes::compact_folders(lines), &self.collapsed);
    }

    /// Opens or closes `folder` in the tree view.
    fn toggle_folder(&mut self, folder: &str) {
        if !self.collapsed.remove(folder) {
            self.collapsed.insert(folder.to_owned());
        }
        self.arrange_files(self.lines_tree);
    }

    pub(super) fn lines_tree(&self) -> bool {
        self.lines_tree
    }

    /// The file whose diff is shown.
    pub(super) fn selected_file(&self) -> Option<String> {
        self.file.clone()
    }
}

enum DiffShown {
    Idle,
    Loading,
    /// The text is in the view's `DiffState`; an SVG also has its pictures.
    Text(Option<crate::ui::preview::PreviewView>),
    Binary,
    Preview(crate::ui::preview::PreviewView),
    TooLarge(u64),
    Unchanged,
    Failed(tenon_model::Error),
}

#[derive(Default)]
struct TreeState {
    dirs: HashMap<String, Loadable<Vec<TreeEntry>>>,
    expanded: HashSet<String>,
    rows: Vec<TreeRow>,
    file: Option<String>,
    content: FileShown,
}

#[derive(Default)]
enum FileShown {
    #[default]
    Idle,
    Loading,
    Text(CodeText),
    Binary,
    TooLarge(u64),
    Failed(tenon_model::Error),
}

struct TreeRow {
    entry: TreeEntry,
    depth: usize,
    expanded: bool,
}

impl TreeState {
    fn rebuild(&mut self) {
        let mut rows = Vec::new();
        self.flatten("", 0, &mut rows);
        self.rows = rows;
    }

    fn flatten(&self, dir: &str, depth: usize, out: &mut Vec<TreeRow>) {
        let Some(Loadable::Ready(entries)) = self.dirs.get(dir) else {
            return;
        };
        let mut sorted: Vec<&TreeEntry> = entries.iter().collect();
        sorted.sort_by_key(|entry| {
            (
                entry.kind != TreeEntryKind::Directory,
                entry.name.to_lowercase(),
            )
        });
        for entry in sorted {
            let expanded =
                entry.kind == TreeEntryKind::Directory && self.expanded.contains(&entry.path);
            out.push(TreeRow {
                entry: entry.clone(),
                depth,
                expanded,
            });
            if expanded {
                self.flatten(&entry.path, depth + 1, out);
            }
        }
    }
}

/// The status letter of a file changed in a commit.
fn file_status(change: &FileChange) -> FileStatus {
    match change {
        FileChange::Added | FileChange::IntentToAdd => FileStatus::Added,
        FileChange::Modified | FileChange::TypeChange => FileStatus::Modified,
        FileChange::Deleted => FileStatus::Deleted,
        FileChange::Renamed { .. } => FileStatus::Renamed,
        FileChange::Copied { .. } => FileStatus::Copied,
        FileChange::Conflicted(_) => FileStatus::Conflicted,
        FileChange::Untracked => FileStatus::Untracked,
    }
}

impl HistoryView {
    /// Starts showing a commit: resets the pane and reads the details.
    pub(super) fn show_commit(&mut self, id: CommitId, cx: &mut Context<Self>) {
        self.details = Some(Details {
            id: id.clone(),
            data: Loadable::Loading,
            file: None,
            diff: DiffShown::Idle,
            tree: TreeState::default(),
            lines: Vec::new(),
            lines_tree: false,
            collapsed: Default::default(),
        });
        let query = id.clone();
        let task = self
            .repo
            .call(cx, move |backend, repo| backend.commit_details(repo, query));
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let Some(details) = this.details.as_mut().filter(|d| d.id == id) else {
                    return;
                };
                details.data = match result {
                    Ok(data) => Loadable::Ready(data),
                    Err(error) => Loadable::Failed(error),
                };
                details.arrange_files(crate::ui::diff_settings::get(cx).changes_tree);
                this.prepare_tab(cx);
                cx.notify();
            });
        })
        .detach();
        self.prepare_tab(cx);
    }

    fn set_tab(&mut self, tab: DetailTab, cx: &mut Context<Self>) {
        self.tab = tab;
        self.prepare_tab(cx);
        cx.notify();
    }

    /// Loads what the visible tab needs.
    fn prepare_tab(&mut self, cx: &mut Context<Self>) {
        match self.tab {
            DetailTab::Changes => {
                let first = self
                    .details
                    .as_ref()
                    .and_then(|details| match &details.data {
                        Loadable::Ready(data) if details.file.is_none() => {
                            data.files.first().map(|file| file.path.clone())
                        }
                        _ => None,
                    });
                if let Some(path) = first {
                    self.select_file(path, cx);
                }
            }
            DetailTab::Tree => self.ensure_dir(String::new(), cx),
        }
    }

    pub(super) fn select_file(&mut self, path: String, cx: &mut Context<Self>) {
        let Some(details) = self.details.as_mut() else {
            return;
        };
        details.file = Some(path.clone());
        details.diff = DiffShown::Loading;
        let id = details.id.clone();
        let target = DiffTarget::Commit {
            id: id.clone(),
            path: path.clone(),
        };
        let options = self.diff_options.clone();
        let task = self.repo.call(cx, move |backend, repo| {
            crate::ui::preview::diff(backend, repo, target, options)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let root = this.repo.path.clone();
                let current = this
                    .details
                    .as_ref()
                    .is_some_and(|d| d.id == id && d.file.as_deref() == Some(path.as_str()));
                if !current {
                    return;
                }
                let shown = match result {
                    Ok((diff, image)) => match diff.content {
                        DiffContent::Text { patch } => match DiffFile::parse(&patch) {
                            Ok(files) => {
                                this.diff_keys.set_patch(&patch, false);
                                this.diff.update(cx, |state, cx| state.set_files(files, cx));
                                DiffShown::Text(image.map(|image| image.into_view(&root, None, cx)))
                            }
                            Err(error) => DiffShown::Failed(tenon_model::Error::new(
                                tenon_model::ErrorKind::Internal,
                                format!("cannot parse the diff of {path}: {error}"),
                            )),
                        },
                        DiffContent::Binary => image.map_or(DiffShown::Binary, |image| {
                            DiffShown::Preview(image.into_view(&root, None, cx))
                        }),
                        DiffContent::TooLarge { old_size, new_size } => {
                            DiffShown::TooLarge(old_size.max(new_size))
                        }
                        DiffContent::Unchanged => DiffShown::Unchanged,
                    },
                    Err(error) => DiffShown::Failed(error),
                };
                if let Some(details) = this.details.as_mut() {
                    details.diff = shown;
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn ensure_dir(&mut self, dir: String, cx: &mut Context<Self>) {
        let Some(details) = self.details.as_mut() else {
            return;
        };
        if details.tree.dirs.contains_key(&dir) {
            return;
        }
        details.tree.dirs.insert(dir.clone(), Loadable::Loading);
        let id = details.id.clone();
        let (query_id, query_dir) = (id.clone(), dir.clone());
        let task = self.repo.call(cx, move |backend, repo| {
            backend.tree(repo, query_id, query_dir)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let Some(details) = this.details.as_mut().filter(|d| d.id == id) else {
                    return;
                };
                details.tree.dirs.insert(
                    dir,
                    match result {
                        Ok(entries) => Loadable::Ready(entries),
                        Err(error) => Loadable::Failed(error),
                    },
                );
                details.tree.rebuild();
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_dir(&mut self, path: String, cx: &mut Context<Self>) {
        let Some(details) = self.details.as_mut() else {
            return;
        };
        if !details.tree.expanded.remove(&path) {
            details.tree.expanded.insert(path.clone());
            self.ensure_dir(path, cx);
        }
        if let Some(details) = self.details.as_mut() {
            details.tree.rebuild();
        }
        cx.notify();
    }

    fn select_tree_file(&mut self, path: String, cx: &mut Context<Self>) {
        let Some(details) = self.details.as_mut() else {
            return;
        };
        details.tree.file = Some(path.clone());
        details.tree.content = FileShown::Loading;
        let id = details.id.clone();
        let (query_id, query_path) = (id.clone(), path.clone());
        let task = self.repo.call(cx, move |backend, repo| {
            backend.file_at(repo, query_id, query_path)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let Some(details) = this
                    .details
                    .as_mut()
                    .filter(|d| d.id == id && d.tree.file.as_deref() == Some(path.as_str()))
                else {
                    return;
                };
                details.tree.content = match result {
                    Ok(FileContent::Text(text)) => FileShown::Text(CodeText::new(&text)),
                    Ok(FileContent::Binary { .. }) => FileShown::Binary,
                    Ok(FileContent::TooLarge { size }) => FileShown::TooLarge(size),
                    Err(error) => FileShown::Failed(error),
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    // Rendering

    pub(super) fn render_details(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let body = match (&self.selected, &self.details) {
            (None, _) => EmptyState::line("history-select-commit", fl!("history-select-commit"))
                .into_any_element(),
            (Some(Selected::Uncommitted), _) => EmptyState::new(
                "history-uncommitted-details",
                fl!("history-uncommitted-description", count = self.uncommitted),
            )
            .action(
                ActionButton::new("history-show-local", fl!("history-show-local-changes"))
                    .small()
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(ShowLocalChanges))),
            )
            .into_any_element(),
            (Some(_), None) => div().into_any_element(),
            (Some(_), Some(details)) => match &details.data {
                Loadable::Loading => div().into_any_element(),
                Loadable::Failed(error) => {
                    EmptyState::line("history-details-failed", text::error(error))
                        .into_any_element()
                }
                Loadable::Ready(data) => self.render_commit(data, details, window, cx),
            },
        };
        div()
            .size_full()
            .min_h_0()
            .bg(theme.background)
            .border_t_1()
            .border_color(theme.border)
            .child(body)
            .into_any_element()
    }

    /// A commit on one panel: a summary over the whole width (message, author, SHA,
    /// parents), under it the files, changed or all of them, beside the selected file's
    /// diff or its content at the commit.
    fn render_commit(
        &self,
        data: &CommitDetails,
        details: &Details,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let summary = self.render_commit_summary(data, cx);
        let (list, body) = match self.tab {
            DetailTab::Changes => (
                self.render_changes_list(data, details, cx),
                self.render_changes_body(details, window, cx),
            ),
            DetailTab::Tree => (
                self.render_tree_list(cx),
                self.render_tree_body(details, window, cx),
            ),
        };
        let view = cx.entity().downgrade();
        let mode = Segmented::new(
            "history-files-mode",
            [
                Segment::new(fl!("commit-detail-files", count = data.files.len())),
                Segment::new(fl!("history-files-all")),
            ],
        )
        .small()
        .selected(match self.tab {
            DetailTab::Changes => 0,
            DetailTab::Tree => 1,
        })
        .on_change(move |index, _, cx| {
            let tab = if index == 0 {
                DetailTab::Changes
            } else {
                DetailTab::Tree
            };
            let _ = view.update(cx, |this, cx| this.set_tab(tab, cx));
        });
        let files_bar = PaneBar::new()
            .leading(mode)
            .child(div().flex_1())
            .when(self.tab == DetailTab::Changes, |this| {
                this.child(diff_settings::tree_toggle("history-files-tree", cx))
            });
        let files = v_flex()
            .size_full()
            .child(files_bar)
            .child(div().flex_1().min_h_0().child(list));
        let files_size = pane_sizes::size(pane_sizes::Pane::HistoryCommit, 360., cx);
        let columns = Split::horizontal(
            "history-detail-columns",
            files,
            // The handle reaches 4px into the diff, whose text selection would take its
            // drag.
            div().size_full().min_w_0().pl(gpui_kit::px(5.)).child(body),
        )
        .size(SplitSize::Pixels(files_size.as_f32()))
        .min_first(COMMIT_MIN_REMS)
        .max_first(COMMIT_MAX_REMS)
        .on_resize(pane_sizes::remember_split(pane_sizes::Pane::HistoryCommit));
        v_flex()
            .size_full()
            .children(summary)
            .child(div().flex_1().min_h_0().child(columns))
            .into_any_element()
    }

    /// The author's large avatar. A generated one changes on a click, for someone who
    /// does not like the picture their email was given; a right click offers to go back.
    fn render_author_avatar(
        &self,
        author: &Signature,
        cx: &mut Context<HistoryView>,
    ) -> AnyElement {
        let picture = avatars::avatar(
            &author.name,
            &author.email,
            rems(AVATAR_REMS).to_pixels(gpui_kit::px(16.))
                * (cx.theme().font_size / gpui_kit::px(16.)),
            cx,
        );
        let email = author.email.clone();
        if !avatars::generated(&email, cx) && !avatars::shuffled(&email, cx) {
            return picture;
        }
        let shuffled = avatars::shuffled(&email, cx);
        let (click, again, back) = (email.clone(), email.clone(), email);
        let menu = Menu::new()
            .item(
                MenuItem::new(fl!("avatar-shuffle"))
                    .on_click(move |_, _, cx| avatars::shuffle(&again, cx)),
            )
            .item(
                MenuItem::new(fl!("avatar-reset"))
                    .disabled(!shuffled)
                    .on_click(move |_, _, cx| avatars::reset(&back, cx)),
            );
        div()
            .flex_none()
            .child(
                div()
                    .id("commit-author-avatar")
                    .test_support()
                    .role(Role::Button)
                    .aria_label(fl!("avatar-shuffle-tooltip"))
                    .cursor_pointer()
                    .tooltip(|window, cx| {
                        Tooltip::new(fl!("avatar-shuffle-tooltip")).build(window, cx)
                    })
                    .on_click(move |_, _, cx| {
                        // Not also a click on the summary around it.
                        cx.stop_propagation();
                        avatars::shuffle(&click, cx);
                    })
                    .child(picture),
            )
            .context_menu(move |popup, window, cx| menu.build(popup, window, cx))
            .into_any_element()
    }

    /// What the commit is, over the files and the diff: the author's avatar, the subject
    /// with the refs, then one line with the author, SHA, parents and committer. The rest
    /// of the message opens under it with the button or a click on the summary, and stays
    /// open for the next commits ([`crate::settings::ViewOptions::message_shown`]).
    fn render_commit_summary(
        &self,
        data: &CommitDetails,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let (subject, body) = super::card::split_message(&data.message);
        let labels = self
            .labels
            .get(&data.id)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let shown = self.view.message_shown;
        let long_subject = subject.chars().count() > SUBJECT_MAX_CHARS;
        let has_more = !body.is_empty() || long_subject || labels.len() > SUMMARY_MAX_REFS;

        let subject = if long_subject && !shown {
            div()
                .line_clamp(SUBJECT_LINES)
                .child(subject.to_owned())
                .into_any_element()
        } else {
            // Selectable, to copy a part of the message.
            TextView::markdown(
                ElementId::Name(format!("details-subject-{}", data.id.0).into()),
                commits::literal_markdown(subject),
            )
            .into_any_element()
        };
        let checkout = self.checkout_ref(cx);
        // The refs follow the subject, on a line of their own when they do not fit.
        let title = h_flex()
            .flex_wrap()
            .gap_x_2()
            .gap_y_1()
            .child(
                div()
                    .max_w_full()
                    .text_base()
                    .font_semibold()
                    .child(subject),
            )
            .when(!labels.is_empty(), |this| {
                this.child(
                    div()
                        .id("history-summary-refs")
                        .max_w_full()
                        // A double click on a badge checks it out, without the summary
                        // opening and closing under it.
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(
                            paint::ref_badges(
                                ElementId::Name(format!("details-{}", data.id.0).into()),
                                labels,
                                if shown { usize::MAX } else { SUMMARY_MAX_REFS },
                                Some(checkout),
                            )
                            .wrap(true),
                        ),
                )
            });

        let top = h_flex()
            .id("history-summary")
            .flex_none()
            .items_start()
            .gap_3()
            .px_3()
            .py_2()
            .child(self.render_author_avatar(&data.author, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(title)
                    .child(self.render_commit_facts(data, cx)),
            )
            .when(has_more, |this| {
                let (label, icon) = if shown {
                    (fl!("commit-detail-hide-message"), Ph::CaretUp)
                } else {
                    (fl!("commit-detail-show-message"), Ph::CaretDown)
                };
                this.cursor_pointer()
                    // Open, the message under it would stay unlit.
                    .when(!shown, |this| this.hover(|this| this.bg(theme.list_hover)))
                    .on_click(|event, _, cx| {
                        if !selects_text(event) {
                            toggle_message(cx);
                        }
                    })
                    .child(
                        ActionButton::ghost("history-message-toggle", label)
                            .small()
                            .icon(icon)
                            .on_click(|_, _, cx| {
                                // The summary's own click would undo it.
                                cx.stop_propagation();
                                toggle_message(cx);
                            }),
                    )
            });
        let message = (shown && !body.is_empty()).then(|| {
            ScrollArea::new(ElementId::Name(
                format!("details-message-{}", data.id.0).into(),
            ))
            .fit()
            .flex_none()
            .max_h(relative(MESSAGE_MAX_SHARE))
            // Under the subject: past the avatar and its gap.
            .pl(rems(0.75 + AVATAR_REMS + 0.75))
            .pr_3()
            .pb_2()
            .text_sm()
            .child(TextView::markdown(
                ElementId::Name(format!("details-body-{}", data.id.0).into()),
                commits::literal_markdown(body),
            ))
            .into_any_element()
        });
        let hairline = div().flex_none().h_px().w_full().bg(theme.border);
        [top.into_any_element()]
            .into_iter()
            .chain(message)
            .chain([hairline.into_any_element()])
            .collect()
    }

    /// The summary's line of facts: author and date, SHA, parents, and who committed it
    /// if that is someone else.
    fn render_commit_facts(&self, data: &CommitDetails, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let when = |who: &Signature| {
            fl!(
                "commit-detail-when",
                date = commits::format_date(who),
                offset = commits::format_offset(who)
            )
        };
        let label = |text: String| {
            div()
                .flex_none()
                .text_color(theme.muted_foreground)
                .child(text)
        };
        // What gives way first when the pane is narrow.
        let shrinking = |text: String| {
            div()
                .min_w_0()
                .truncate()
                .text_color(theme.muted_foreground)
                .child(text)
        };
        let author = &data.author;
        let sha = h_flex()
            .flex_none()
            .gap_1()
            .child(label(fl!("commit-detail-sha")))
            .child(
                ShortSha::new("history-sha", data.id.0.clone())
                    .length(LONG_SHA)
                    .foreground(true)
                    .copyable(fl!("commit-detail-copy-sha")),
            );
        let count = data.parents.len() as i64;
        let parents = if data.parents.is_empty() {
            label(fl!("commit-detail-root")).into_any_element()
        } else {
            h_flex()
                .flex_none()
                .gap_1p5()
                .child(label(fl!("commit-detail-parent-label", count = count)))
                .children(data.parents.iter().enumerate().map(|(ix, parent)| {
                    let target = parent.clone();
                    ShortSha::new(ElementId::from(("history-parent", ix)), parent.0.clone())
                        .foreground(true)
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.reveal(target.clone(), cx);
                        }))
                }))
                .into_any_element()
        };
        // One parent also shows its subject, as far as it fits.
        let parent_subject = match data.parents.as_slice() {
            [parent] => self
                .rows
                .position(parent)
                .and_then(|row| self.rows.get(row))
                .map(|row| row.summary().to_owned()),
            _ => None,
        };
        let committer = (data.committer != data.author).then(|| {
            shrinking(fl!(
                "commit-detail-committed-by",
                name = data.committer.name.as_str(),
                date = when(&data.committer)
            ))
        });
        // One flat row, so the email and the subjects give way and nothing overlaps.
        h_flex()
            .h(height::ICON_BUTTON_SMALL)
            .min_w_0()
            .overflow_hidden()
            .gap_1p5()
            .text_xs()
            .child(div().flex_none().child(author.name.clone()))
            .when(!author.email.is_empty(), |this| {
                this.child(shrinking(format!("<{}>", author.email)))
            })
            .child(label(when(author)))
            .child(sha.ml_1p5())
            .child(div().flex_none().ml_1p5().child(parents))
            .children(parent_subject.map(shrinking))
            .children(committer.map(|committer| committer.ml_1p5()))
            .into_any_element()
    }

    /// The commit's changed files, as a list or a folder tree.
    fn render_changes_list(
        &self,
        data: &CommitDetails,
        details: &Details,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if data.files.is_empty() {
            return EmptyState::line("history-no-files", fl!("commit-detail-no-files"))
                .into_any_element();
        }
        VirtualList::new(
            "history-files",
            details.lines.len(),
            cx.processor(|this, range: Range<usize>, _, cx| this.render_file_rows(range, cx)),
        )
        .scroll(&self.files_scroll)
        .into_any_element()
    }

    /// The selected changed file's diff.
    fn render_changes_body(
        &self,
        details: &Details,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let body = match &details.diff {
            DiffShown::Idle => {
                EmptyState::line("history-select-file", fl!("commit-detail-select-file"))
                    .into_any_element()
            }
            DiffShown::Loading => div().into_any_element(),
            DiffShown::Text(image) => {
                let diff = diff_view::diff(&self.diff, cx);
                let diff = diff_view::keyboard(diff, &self.diff_keys, &self.diff, window, cx);
                crate::ui::preview::with_diff(image.as_ref(), diff, cx)
            }
            DiffShown::Binary => {
                BinaryFilePlaceholder::new("history-binary", fl!("commit-detail-binary"))
                    .into_any_element()
            }
            DiffShown::Preview(view) => crate::ui::preview::alone(view, cx),
            DiffShown::TooLarge(size) => LargeFileNotice::new(
                "history-too-large",
                fl!("commit-detail-too-large", size = bytes(*size)),
            )
            .into_any_element(),
            DiffShown::Unchanged => {
                EmptyState::line("history-unchanged", fl!("commit-detail-unchanged"))
                    .into_any_element()
            }
            DiffShown::Failed(error) => {
                EmptyState::line("history-diff-failed", text::error(error)).into_any_element()
            }
        };
        let title = div()
            .min_w_0()
            .truncate()
            .text_sm()
            .children(details.file.clone());
        // The file's menu: its history and blame at this commit, and its path.
        let file_menu_for = details.file.clone().map(|path| {
            let deleted = matches!(&details.data, Loadable::Ready(data)
                if data.files.iter().any(|file| file.path == path && file.change == FileChange::Deleted));
            let (repo, rev) = (self.repo.clone(), details.id.clone());
            move || {
                let copy = {
                    let path = path.clone();
                    MenuItem::new(fl!("changes-menu-copy-path")).on_click(move |_, window, cx| {
                        crate::ui::copy_to_clipboard(path.clone(), window, cx);
                    })
                };
                file_menu(&repo, &path, &rev, !deleted).separator().item(copy)
            }
        });
        let mut toolbar = crate::ui::diff_toolbar::DiffToolbar::new(&self.diff, &self.diff_keys)
            .kind(if details.shows_text_diff() {
                crate::diff_toolbar::PaneKind::Text
            } else {
                crate::diff_toolbar::PaneKind::Opaque
            });
        if let Some(menu) = file_menu_for {
            toolbar = toolbar.menu(menu);
        }
        v_flex()
            .size_full()
            .child(diff_view::header(title, toolbar, &self.diff_keys, cx))
            .child(div().flex_1().min_h_0().child(body))
            .into_any_element()
    }

    fn render_file_rows(&mut self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let view = cx.entity().downgrade();
        let Some(details) = &self.details else {
            return Vec::new();
        };
        let Loadable::Ready(data) = &details.data else {
            return Vec::new();
        };
        range
            .filter_map(|line_ix| {
                let (ix, depth) = match details.lines.get(line_ix)? {
                    FileLine::File { ix, depth } => (*ix, *depth),
                    FileLine::Folder { name, path, depth } => {
                        // The whole row opens and closes the folder, behind a caret like
                        // the folders in Local Changes.
                        let collapsed = details.collapsed.contains(path);
                        let (click, toggle) = (path.clone(), path.clone());
                        return Some(
                            KitTreeRow::new(
                                ElementId::Name(format!("history-dir:{path}").into()),
                                name.clone(),
                            )
                            .level(*depth)
                            .folder(!collapsed)
                            .chevron(true)
                            .muted(true)
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.toggle_file_folder(&click, cx);
                            }))
                            .on_toggle({
                                let view = view.clone();
                                move |_, _, cx| {
                                    let _ = view.update(cx, |this, cx| {
                                        this.toggle_file_folder(&toggle, cx)
                                    });
                                }
                            })
                            .into_any_element(),
                        );
                    }
                };
                let file = data.files.get(ix)?;
                let selected = details.file.as_deref() == Some(file.path.as_str());
                let (dir, name) = match file.path.rsplit_once('/') {
                    Some((dir, name)) => (dir.to_owned(), name.to_owned()),
                    None => (String::new(), file.path.clone()),
                };
                // The tree shows the folder above the file.
                let dir = if details.lines_tree {
                    String::new()
                } else {
                    dir
                };
                let path = file.path.clone();
                let deleted = file.change == FileChange::Deleted;
                let (menu_repo, menu_path, menu_rev) =
                    (self.repo.clone(), file.path.clone(), details.id.clone());
                Some(
                    div()
                        .w_full()
                        .context_menu(move |popup, window, cx| {
                            file_menu(&menu_repo, &menu_path, &menu_rev, !deleted)
                                .build(popup, window, cx)
                        })
                        .child(
                            KitTreeRow::new(ElementId::from(("history-file", ix)), name)
                                .level(depth)
                                .icon(Ph::File)
                                // The caret's place stays empty so names line up with
                                // folders'.
                                .chevron_gap(details.lines_tree)
                                .strikethrough(deleted)
                                .when(!dir.is_empty(), |this| this.suffix(dir))
                                .trailing(StatusLetter::new(file_status(&file.change)))
                                .selected(selected)
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.select_file(path.clone(), cx);
                                })),
                        )
                        .into_any_element(),
                )
            })
            .collect()
    }

    /// Opens or closes `folder` in the Changes tab's tree.
    fn toggle_file_folder(&mut self, folder: &str, cx: &mut Context<Self>) {
        if let Some(details) = self.details.as_mut() {
            details.toggle_folder(folder);
            cx.notify();
        }
    }

    /// Every file of the commit's tree, folders opening on a click.
    fn render_tree_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let rows = self
            .details
            .as_ref()
            .map_or(0, |details| details.tree.rows.len());
        VirtualList::new(
            "history-tree",
            rows,
            cx.processor(|this, range: Range<usize>, _, cx| this.render_tree_rows(range, cx)),
        )
        .scroll(&self.tree_scroll)
        .into_any_element()
    }

    /// The selected file's content at the commit.
    fn render_tree_body(
        &self,
        details: &Details,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match &details.tree.content {
            FileShown::Idle => EmptyState::line(
                "history-select-tree-file",
                fl!("commit-detail-select-tree-file"),
            )
            .into_any_element(),
            FileShown::Loading => div().into_any_element(),
            FileShown::Binary => {
                BinaryFilePlaceholder::new("history-tree-binary", fl!("commit-detail-binary"))
                    .into_any_element()
            }
            FileShown::TooLarge(size) => LargeFileNotice::new(
                "history-tree-too-large",
                fl!("commit-detail-too-large", size = bytes(*size)),
            )
            .into_any_element(),
            FileShown::Failed(error) => {
                EmptyState::line("history-tree-failed", text::error(error)).into_any_element()
            }
            FileShown::Text(text) => {
                CodeView::new("history-file-content", text, &self.content_scroll).render(window, cx)
            }
        }
    }

    fn render_tree_rows(&mut self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let view = cx.entity().downgrade();
        let Some(details) = &self.details else {
            return Vec::new();
        };
        let tree = &details.tree;
        range
            .filter_map(|ix| {
                let row = tree.rows.get(ix)?;
                let is_dir = row.entry.kind == TreeEntryKind::Directory;
                let selected = !is_dir && tree.file.as_deref() == Some(row.entry.path.as_str());
                let (click, toggle) = (row.entry.path.clone(), row.entry.path.clone());
                let menu_target = (!is_dir).then(|| {
                    (
                        self.repo.clone(),
                        row.entry.path.clone(),
                        details.id.clone(),
                    )
                });
                let item = KitTreeRow::new(
                    ElementId::from(("history-tree-row", ix)),
                    row.entry.name.clone(),
                )
                .level(row.depth)
                .selected(selected)
                .map(|this| {
                    if is_dir {
                        this.folder(row.expanded).chevron(true).on_toggle({
                            let view = view.clone();
                            move |_, _, cx| {
                                let _ =
                                    view.update(cx, |this, cx| this.toggle_dir(toggle.clone(), cx));
                            }
                        })
                    } else {
                        this.icon(Ph::File).chevron_gap(true)
                    }
                })
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if is_dir {
                        this.toggle_dir(click.clone(), cx);
                    } else {
                        this.select_tree_file(click.clone(), cx);
                    }
                }));
                let row = div().w_full().child(item);
                Some(match menu_target {
                    Some((repo, path, rev)) => row
                        .context_menu(move |popup, window, cx| {
                            file_menu(&repo, &path, &rev, true).build(popup, window, cx)
                        })
                        .into_any_element(),
                    None => row.into_any_element(),
                })
            })
            .collect()
    }
}

/// The context menu of a file in a commit: its history and its blame at that commit.
fn file_menu(repo: &RepoHandle, path: &str, rev: &CommitId, blame: bool) -> Menu {
    let item = |label: String, tab: FileTab| {
        let (repo, path, rev) = (repo.clone(), path.to_owned(), rev.clone());
        MenuItem::new(label).on_click(move |_, window, cx| {
            file_view::open(
                repo.clone(),
                path.clone(),
                tab,
                Some(rev.clone()),
                window,
                cx,
            );
        })
    };
    Menu::new()
        .item(item(fl!("file-menu-history"), FileTab::History))
        .when(blame, |menu| {
            menu.item(item(fl!("file-menu-blame"), FileTab::Blame))
        })
}

/// A byte count for messages.
fn bytes(size: u64) -> usize {
    usize::try_from(size).unwrap_or(usize::MAX)
}

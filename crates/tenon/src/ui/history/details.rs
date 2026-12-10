//! The details pane below the commit list: Commit, Changes and File Tree tabs.

use std::collections::{HashMap, HashSet};

use crate::ui::icons::Ph;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    diff::DiffFile,
    h_flex,
    menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
    tab::{Tab, TabBar},
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{
    AnyElement, ClickEvent, ClipboardItem, Context, ElementId, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, rems, uniform_list,
};
use tenon_model::{
    CommitDetails, CommitId, DiffContent, DiffTarget, FileChange, FileContent, Signature,
    TreeEntry, TreeEntryKind,
};

use super::paint::ref_badges;
use super::{DetailTab, HistoryView, Loadable, Selected, ShowLocalChanges};
use crate::commits;
use crate::i18n::fl;
use crate::text;
use crate::ui::code_view::{CodeText, CodeView};
use crate::ui::file_view::{self, FileTab};
use crate::ui::repo::RepoHandle;
use crate::ui::theme::TenonColors;
use crate::ui::{avatars, diff_settings, diff_view, fold_scroll};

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
    /// The Commit tab's diff of every file.
    patch: CommitPatch,
    /// Whether the Commit tab shows every file opened.
    expanded: bool,
}

enum CommitPatch {
    Idle,
    Loading,
    /// The files are in the view's `commit_diff`.
    Ready,
    Empty,
    TooLarge,
    Failed(String),
}

/// Larger commits are not shown in the Commit tab; they would freeze the window.
const MAX_PATCH_BYTES: usize = 8 * 1024 * 1024;

enum FileLine {
    Folder { name: String, depth: usize },
    File { ix: usize, depth: usize },
}

impl Details {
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
        self.lines = crate::ref_tree::rows(&refs, |item| item.1, "", 0, true, |_| true)
            .into_iter()
            .map(|row| match row {
                crate::ref_tree::TreeRow::Folder { name, depth, .. } => FileLine::Folder {
                    name: name.to_owned(),
                    depth,
                },
                crate::ref_tree::TreeRow::Item { item, depth, .. } => {
                    FileLine::File { ix: item.0, depth }
                }
            })
            .collect();
    }

    pub(super) fn lines_tree(&self) -> bool {
        self.lines_tree
    }

    /// Whether the Commit tab's diff has been asked for.
    pub(super) fn has_commit_patch(&self) -> bool {
        !matches!(self.patch, CommitPatch::Idle)
    }

    /// The file whose diff the Changes tab shows.
    pub(super) fn selected_file(&self) -> Option<String> {
        self.file.clone()
    }
}

enum DiffShown {
    Idle,
    Loading,
    /// The text is in the view's `DiffState`.
    Text,
    Binary,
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

fn status_letter(change: &FileChange, colors: &TenonColors) -> (&'static str, Hsla) {
    match change {
        FileChange::Added | FileChange::IntentToAdd => ("A", colors.added),
        FileChange::Modified | FileChange::TypeChange => ("M", colors.modified),
        FileChange::Deleted => ("D", colors.deleted),
        FileChange::Renamed { .. } => ("R", colors.renamed),
        FileChange::Copied { .. } => ("C", colors.renamed),
        FileChange::Conflicted(_) => ("!", colors.conflict),
        FileChange::Untracked => ("?", colors.untracked),
    }
}

impl HistoryView {
    /// Starts showing a commit: resets the pane and reads the details.
    pub(super) fn show_commit(&mut self, id: CommitId, cx: &mut Context<Self>) {
        self.commit_fold.reset();
        self.details = Some(Details {
            id: id.clone(),
            data: Loadable::Loading,
            file: None,
            diff: DiffShown::Idle,
            tree: TreeState::default(),
            lines: Vec::new(),
            lines_tree: false,
            patch: CommitPatch::Idle,
            expanded: false,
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
            DetailTab::Commit => {
                let idle = self.details.as_ref().is_some_and(|details| {
                    matches!(details.data, Loadable::Ready(_))
                        && matches!(details.patch, CommitPatch::Idle)
                });
                if idle {
                    self.load_commit_patch(cx);
                }
            }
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
        let task = self
            .repo
            .call(cx, move |backend, repo| backend.diff(repo, target, options));
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let current = this
                    .details
                    .as_ref()
                    .is_some_and(|d| d.id == id && d.file.as_deref() == Some(path.as_str()));
                if !current {
                    return;
                }
                let shown = match result {
                    Ok(diff) => match diff.content {
                        DiffContent::Text { patch } => match DiffFile::parse(&patch) {
                            Ok(files) => {
                                this.diff.update(cx, |state, cx| state.set_files(files, cx));
                                DiffShown::Text
                            }
                            Err(error) => DiffShown::Failed(tenon_model::Error::new(
                                tenon_model::ErrorKind::Internal,
                                format!("cannot parse the diff of {path}: {error}"),
                            )),
                        },
                        DiffContent::Binary => DiffShown::Binary,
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
            (None, _) => centered_text(fl!("history-select-commit"), &theme),
            (Some(Selected::Uncommitted), _) => v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_2()
                .child(div().text_sm().child(fl!(
                    "history-uncommitted-description",
                    count = self.uncommitted
                )))
                .child(
                    Button::new("history-show-local")
                        .small()
                        .label(fl!("history-show-local-changes"))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(ShowLocalChanges))),
                )
                .into_any_element(),
            (Some(_), None) => div().into_any_element(),
            (Some(_), Some(details)) => match &details.data {
                Loadable::Loading => div().into_any_element(),
                Loadable::Failed(error) => centered_text(text::error(error), &theme),
                Loadable::Ready(data) => match self.tab {
                    DetailTab::Commit => self.render_commit_tab(data, cx),
                    DetailTab::Changes => self.render_changes_tab(data, details, window, cx),
                    DetailTab::Tree => self.render_tree_tab(details, window, cx),
                },
            },
        };
        let selected_tab = match self.tab {
            DetailTab::Commit => 0,
            DetailTab::Changes => 1,
            DetailTab::Tree => 2,
        };
        let view = cx.entity();
        let tabs = TabBar::new("history-tabs")
            .underline()
            .prefix(div().w_2())
            .large()
            .selected_index(selected_tab)
            .on_click(move |ix, _, cx| {
                let tab = match ix {
                    0 => DetailTab::Commit,
                    1 => DetailTab::Changes,
                    _ => DetailTab::Tree,
                };
                view.update(cx, |this, cx| this.set_tab(tab, cx));
            })
            .child(Tab::new().label(fl!("history-tab-commit")))
            .child(Tab::new().label(fl!("history-tab-changes")))
            .child(Tab::new().label(fl!("history-tab-tree")));
        v_flex()
            .size_full()
            .min_h_0()
            .bg(theme.background)
            .border_t_1()
            .border_color(theme.border)
            .child(tabs)
            .child(div().flex_1().min_h_0().child(body))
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
            rems(2.75).to_pixels(gpui_kit::px(16.)) * (cx.theme().font_size / gpui_kit::px(16.)),
            cx,
        );
        let email = author.email.clone();
        if !avatars::generated(&email, cx) && !avatars::shuffled(&email, cx) {
            return picture;
        }
        let shuffled = avatars::shuffled(&email, cx);
        let (click, menu_email) = (email.clone(), email.clone());
        div()
            .flex_none()
            .child(
                div()
                    .id("commit-author-avatar")
                    .cursor_pointer()
                    .tooltip(|window, cx| {
                        Tooltip::new(fl!("avatar-shuffle-tooltip")).build(window, cx)
                    })
                    .on_click(move |_, _, cx| avatars::shuffle(&click, cx))
                    .child(picture),
            )
            .context_menu(move |menu, _, _| {
                let (again, back) = (menu_email.clone(), menu_email.clone());
                menu.item(
                    PopupMenuItem::new(fl!("avatar-shuffle"))
                        .on_click(move |_, _, cx| avatars::shuffle(&again, cx)),
                )
                .item(
                    PopupMenuItem::new(fl!("avatar-reset"))
                        .disabled(!shuffled)
                        .on_click(move |_, _, cx| avatars::reset(&back, cx)),
                )
            })
            .into_any_element()
    }

    fn render_commit_tab(&self, data: &CommitDetails, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let colors = TenonColors::get(cx);
        let Some(details) = &self.details else {
            return div().into_any_element();
        };
        let (subject, body) = match data.message.split_once('\n') {
            Some((subject, body)) => (subject.to_owned(), body.trim_matches('\n').to_owned()),
            None => (data.message.clone(), String::new()),
        };
        let field = |label: String, value: AnyElement| {
            h_flex()
                .items_start()
                .gap_3()
                .child(
                    // A box as tall as one line of the value (and as the badges and the
                    // copy button), with the label centered in it.
                    h_flex()
                        .w_16()
                        .h_5()
                        .flex_none()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(label),
                )
                .child(div().flex_1().min_w_0().text_sm().child(value))
        };
        let when = |who: &Signature| {
            fl!(
                "commit-detail-when",
                date = commits::format_date(who),
                offset = commits::format_offset(who)
            )
        };

        // The author with a large avatar, then who committed it if that is
        // someone else.
        let author = &data.author;
        let person =
            h_flex()
                .gap_3()
                .items_center()
                .child(self.render_author_avatar(author, cx))
                .child(
                    v_flex()
                        .min_w_0()
                        .child(
                            h_flex()
                                .gap_2()
                                .child(div().text_sm().font_semibold().child(author.name.clone()))
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_sm()
                                        .text_color(theme.muted_foreground)
                                        .child(format!("<{}>", author.email)),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(when(author)),
                        )
                        .when(data.committer != data.author, |this| {
                            let committer = &data.committer;
                            this.child(div().text_xs().text_color(theme.muted_foreground).child(
                                fl!(
                                    "commit-detail-committed-by",
                                    name = committer.name.as_str(),
                                    date = when(committer)
                                ),
                            ))
                        }),
                );

        let copy_id = data.id.0.clone();
        let sha_value = h_flex()
            .gap_2()
            .items_center()
            .child(
                div()
                    .font_family(theme.mono_font_family.clone())
                    .text_xs()
                    .child(data.id.0.clone()),
            )
            .child(
                Button::new("history-copy-sha")
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(Ph::Copy))
                    .tooltip(fl!("commit-detail-copy-sha"))
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy_id.clone()));
                    }),
            );

        let parents = if data.parents.is_empty() {
            div()
                .text_color(theme.muted_foreground)
                .child(fl!("commit-detail-root"))
                .into_any_element()
        } else {
            v_flex()
                .children(data.parents.iter().enumerate().map(|(ix, parent)| {
                    let target = parent.clone();
                    let title = self
                        .rows
                        .iter()
                        .find(|row| row.summary.id == *parent)
                        .map(|row| row.summary.summary.clone())
                        .unwrap_or_default();
                    h_flex()
                        .gap_2()
                        .child(
                            div()
                                .id(ElementId::from(("history-parent", ix)))
                                .font_family(theme.mono_font_family.clone())
                                .text_xs()
                                .text_color(theme.link)
                                .cursor_pointer()
                                .child(parent.short(7).to_owned())
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.select_commit(&target, cx);
                                })),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_color(theme.muted_foreground)
                                .child(title),
                        )
                }))
                .into_any_element()
        };

        let labels = self
            .labels
            .get(&data.id)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let info = v_flex()
            .max_w(rems(56.))
            .gap_3()
            .child(person)
            .child(
                v_flex()
                    .gap_1()
                    .when(!labels.is_empty(), |this| {
                        this.child(field(
                            fl!("commit-detail-refs"),
                            h_flex()
                                .flex_wrap()
                                .gap_1()
                                .children(ref_badges(labels, colors, &theme, usize::MAX))
                                .into_any_element(),
                        ))
                    })
                    .child(field(
                        fl!("commit-detail-sha"),
                        sha_value.into_any_element(),
                    ))
                    .child(field(fl!("commit-detail-parents"), parents)),
            )
            .child(
                v_flex()
                    .gap_1()
                    .child(div().text_base().font_semibold().child(subject))
                    .when(!body.is_empty(), |this| {
                        this.child(
                            v_flex().text_sm().children(
                                body.lines()
                                    .map(|line| div().min_h(rems(1.25)).child(line.to_owned()))
                                    .collect::<Vec<_>>(),
                            ),
                        )
                    }),
            );

        // Below: every changed file in one diff, folded to its header until opened.
        let files = match &details.patch {
            CommitPatch::Idle | CommitPatch::Loading => div().into_any_element(),
            CommitPatch::Ready => diff_view::diff(&self.commit_diff, cx)
                .header_visible(true)
                .into_any_element(),
            CommitPatch::Empty => centered_text(fl!("commit-detail-no-files"), &theme),
            CommitPatch::TooLarge => centered_text(fl!("diff-too-large-title"), &theme),
            CommitPatch::Failed(message) => centered_text(message.clone(), &theme),
        };
        let expanded = details.expanded;
        let title = div()
            .text_xs()
            .font_medium()
            .text_color(theme.muted_foreground)
            .child(fl!("commit-detail-files", count = data.files.len()));
        let expand = Button::new("history-expand-all")
            .ghost()
            .xsmall()
            .label(if expanded {
                fl!("commit-detail-collapse-all")
            } else {
                fl!("commit-detail-expand-all")
            })
            .disabled(!matches!(details.patch, CommitPatch::Ready))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.expand_all(!expanded, cx);
            }))
            .into_any_element();
        // The details and the files read as one page: the wheel scrolls the details
        // away before the files, and back once the files are at their top.
        let top = div()
            .w_full()
            .p_3()
            .border_b_1()
            .border_color(theme.border)
            .child(info)
            .into_any_element();
        let bottom = v_flex()
            .size_full()
            .child(diff_view::header(
                title,
                Some(expand),
                &self.commit_diff,
                cx,
            ))
            .child(div().flex_1().min_h_0().child(files))
            .into_any_element();
        fold_scroll::fold_scroll(&self.commit_fold, top, bottom)
    }

    /// Opens or folds every file of the Commit tab's diff.
    fn expand_all(&mut self, expanded: bool, cx: &mut Context<Self>) {
        if let Some(details) = self.details.as_mut() {
            details.expanded = expanded;
        }
        self.commit_diff
            .update(cx, |state, cx| state.set_all_files_collapsed(!expanded, cx));
        cx.notify();
    }

    /// Reads the whole commit's diff (against its first parent) for the Commit tab.
    pub(super) fn load_commit_patch(&mut self, cx: &mut Context<Self>) {
        let Some(details) = self.details.as_mut() else {
            return;
        };
        let Loadable::Ready(data) = &details.data else {
            return;
        };
        details.patch = CommitPatch::Loading;
        let id = details.id.clone();
        let options = self.diff_options.clone();
        let mut args: Vec<String> = ["diff", "--no-color", "--no-ext-diff", "--find-renames"]
            .map(str::to_owned)
            .into();
        args.push(format!("--unified={}", options.context_lines));
        if options.ignore_whitespace {
            args.push("--ignore-all-space".to_owned());
        }
        match data.parents.first() {
            Some(parent) => args.push(parent.0.clone()),
            // A root commit: against the empty tree.
            None => args.push("4b825dc642cb6eb9a060e54bf8d69288fbee4904".to_owned()),
        }
        args.push(id.0.clone());
        args.push("--".to_owned());
        let op = crate::ui::repo::next_op_id();
        let task = self
            .repo
            .call(cx, move |backend, repo| backend.run_git(repo, op, args));
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let Some(details) = this.details.as_mut().filter(|d| d.id == id) else {
                    return;
                };
                let expanded = details.expanded;
                details.patch = match result {
                    Ok(patch) if patch.trim().is_empty() => CommitPatch::Empty,
                    Ok(patch) if patch.len() > MAX_PATCH_BYTES => CommitPatch::TooLarge,
                    Ok(patch) => match DiffFile::parse(&patch) {
                        Ok(files) => {
                            this.commit_diff.update(cx, |state, cx| {
                                state.set_files(files, cx);
                                state.set_all_files_collapsed(!expanded, cx);
                            });
                            CommitPatch::Ready
                        }
                        Err(error) => CommitPatch::Failed(error.to_string()),
                    },
                    Err(error) => CommitPatch::Failed(text::error(&error)),
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn render_changes_tab(
        &self,
        data: &CommitDetails,
        details: &Details,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let list: AnyElement = if data.files.is_empty() {
            centered_text(fl!("commit-detail-no-files"), &theme)
        } else {
            crate::ui::scroll::with_scrollbar(
                uniform_list(
                    "history-files",
                    details.lines.len(),
                    cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                        this.render_file_rows(range, cx)
                    }),
                )
                .track_scroll(&self.files_scroll)
                .size_full(),
                &self.files_scroll,
            )
        };
        let body = match &details.diff {
            DiffShown::Idle => centered_text(fl!("commit-detail-select-file"), &theme),
            DiffShown::Loading => div().into_any_element(),
            DiffShown::Text => diff_view::diff(&self.diff, cx).into_any_element(),
            DiffShown::Binary => centered_text(fl!("commit-detail-binary"), &theme),
            DiffShown::TooLarge(size) => {
                centered_text(fl!("commit-detail-too-large", size = bytes(*size)), &theme)
            }
            DiffShown::Unchanged => centered_text(fl!("commit-detail-unchanged"), &theme),
            DiffShown::Failed(error) => centered_text(text::error(error), &theme),
        };
        let title = div()
            .min_w_0()
            .truncate()
            .text_sm()
            .children(details.file.clone());
        let right = v_flex()
            .size_full()
            .child(diff_view::header(title, None, &self.diff, cx))
            .child(div().flex_1().min_h_0().child(body));
        let tree = diff_settings::get(cx).changes_tree;
        h_flex()
            .size_full()
            .child(
                v_flex()
                    .w(rems(18.))
                    .flex_none()
                    .h_full()
                    .border_r_1()
                    .border_color(theme.border)
                    .child(
                        h_flex()
                            .flex_none()
                            .h_7()
                            .px_2()
                            .border_b_1()
                            .border_color(theme.border)
                            .text_xs()
                            .font_medium()
                            .text_color(theme.muted_foreground)
                            .child(
                                div()
                                    .flex_1()
                                    .child(fl!("commit-detail-files", count = data.files.len())),
                            )
                            .child(
                                Button::new("history-files-tree")
                                    .ghost()
                                    .xsmall()
                                    .icon(if tree { Ph::TreeStructure } else { Ph::List })
                                    .tooltip(if tree {
                                        fl!("changes-view-list")
                                    } else {
                                        fl!("changes-view-tree")
                                    })
                                    .on_click(move |_, _, cx| {
                                        diff_settings::update(cx, |p| p.changes_tree = !tree);
                                    }),
                            ),
                    )
                    .child(div().flex_1().min_h_0().child(list)),
            )
            .child(div().flex_1().min_w_0().h_full().child(right))
            .into_any_element()
    }

    fn render_file_rows(
        &mut self,
        range: std::ops::Range<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let colors = TenonColors::get(cx);
        let Some(details) = &self.details else {
            return Vec::new();
        };
        let Loadable::Ready(data) = &details.data else {
            return Vec::new();
        };
        let focused = true;
        range
            .filter_map(|line_ix| {
                let (ix, depth) = match details.lines.get(line_ix)? {
                    FileLine::File { ix, depth } => (*ix, *depth),
                    FileLine::Folder { name, depth } => {
                        return Some(
                            h_flex()
                                .h_6()
                                .px_2()
                                .gap_1p5()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(div().flex_none().w(rems(*depth as f32)))
                                .child(div().flex_none().w_4())
                                .child(Icon::new(Ph::FolderOpen).size_3p5())
                                .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                                .into_any_element(),
                        );
                    }
                };
                let file = data.files.get(ix)?;
                let selected = details.file.as_deref() == Some(file.path.as_str());
                let (letter, color) = status_letter(&file.change, &colors);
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
                        .context_menu(move |menu, _, _| {
                            file_menu(menu, &menu_repo, &menu_path, &menu_rev, !deleted)
                        })
                        .child(
                            h_flex()
                                .id(ElementId::from(("history-file", ix)))
                                .h_6()
                                .px_2()
                                .gap_1p5()
                                .items_center()
                                .text_sm()
                                .when(selected, |this| {
                                    this.bg(if focused {
                                        theme.list_active
                                    } else {
                                        theme.sidebar_accent
                                    })
                                })
                                .when(!selected, |this| {
                                    this.hover(|this| this.bg(theme.list_hover))
                                })
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.select_file(path.clone(), cx);
                                }))
                                .child(div().flex_none().w(rems(depth as f32)))
                                .child(
                                    div()
                                        .w_4()
                                        .flex_none()
                                        .text_xs()
                                        .font_medium()
                                        .text_color(color)
                                        .child(letter),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .max_w(rems(10.))
                                        .truncate()
                                        .when(deleted, |this| {
                                            this.text_color(theme.muted_foreground).line_through()
                                        })
                                        .child(name),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child(dir),
                                ),
                        )
                        .into_any_element(),
                )
            })
            .collect()
    }

    fn render_tree_tab(
        &self,
        details: &Details,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let tree = &details.tree;
        let right = match &tree.content {
            FileShown::Idle => centered_text(fl!("commit-detail-select-tree-file"), &theme),
            FileShown::Loading => div().into_any_element(),
            FileShown::Binary => centered_text(fl!("commit-detail-binary"), &theme),
            FileShown::TooLarge(size) => {
                centered_text(fl!("commit-detail-too-large", size = bytes(*size)), &theme)
            }
            FileShown::Failed(error) => centered_text(text::error(error), &theme),
            FileShown::Text(text) => {
                CodeView::new("history-file-content", text, &self.content_scroll).render(window, cx)
            }
        };
        h_flex()
            .size_full()
            .child(
                div()
                    .w(rems(18.))
                    .flex_none()
                    .h_full()
                    .border_r_1()
                    .border_color(theme.border)
                    .child(crate::ui::scroll::with_scrollbar(
                        uniform_list(
                            "history-tree",
                            tree.rows.len(),
                            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                                this.render_tree_rows(range, cx)
                            }),
                        )
                        .track_scroll(&self.tree_scroll)
                        .size_full(),
                        &self.tree_scroll,
                    )),
            )
            .child(div().flex_1().min_w_0().h_full().child(right))
            .into_any_element()
    }

    fn render_tree_rows(
        &mut self,
        range: std::ops::Range<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let Some(details) = &self.details else {
            return Vec::new();
        };
        let tree = &details.tree;
        range
            .filter_map(|ix| {
                let row = tree.rows.get(ix)?;
                let is_dir = row.entry.kind == TreeEntryKind::Directory;
                let selected = !is_dir && tree.file.as_deref() == Some(row.entry.path.as_str());
                let path = row.entry.path.clone();
                let icon = if is_dir {
                    if row.expanded {
                        Ph::FolderOpen
                    } else {
                        Ph::Folder
                    }
                } else {
                    Ph::File
                };
                let menu_target = (!is_dir).then(|| {
                    (
                        self.repo.clone(),
                        row.entry.path.clone(),
                        details.id.clone(),
                    )
                });
                let row = div().w_full().child(
                    h_flex()
                        .id(ElementId::from(("history-tree-row", ix)))
                        .h_6()
                        .pr_2()
                        .gap_1p5()
                        .items_center()
                        .text_sm()
                        .pl(rems(0.5 + row.depth as f32 * 1.0))
                        .when(selected, |this| this.bg(theme.list_active))
                        .when(!selected, |this| {
                            this.hover(|this| this.bg(theme.list_hover))
                        })
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            if is_dir {
                                this.toggle_dir(path.clone(), cx);
                            } else {
                                this.select_tree_file(path.clone(), cx);
                            }
                        }))
                        .child(div().w_4().flex_none().when(is_dir, |this| {
                            this.child(
                                Icon::new(if row.expanded {
                                    Ph::CaretDown
                                } else {
                                    Ph::CaretRight
                                })
                                .size_3p5()
                                .text_color(theme.muted_foreground),
                            )
                        }))
                        .child(
                            Icon::new(icon)
                                .size_3p5()
                                .text_color(theme.muted_foreground),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(row.entry.name.clone()),
                        ),
                );
                Some(match menu_target {
                    Some((repo, path, rev)) => row
                        .context_menu(move |menu, _, _| file_menu(menu, &repo, &path, &rev, true))
                        .into_any_element(),
                    None => row.into_any_element(),
                })
            })
            .collect()
    }
}

/// The context menu of a file in a commit: its history and its blame at that commit.
fn file_menu(
    menu: PopupMenu,
    repo: &RepoHandle,
    path: &str,
    rev: &CommitId,
    blame: bool,
) -> PopupMenu {
    let item = |label: String, tab: FileTab| {
        let (repo, path, rev) = (repo.clone(), path.to_owned(), rev.clone());
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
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
    let menu = menu.item(item(fl!("file-menu-history"), FileTab::History));
    if blame {
        menu.item(item(fl!("file-menu-blame"), FileTab::Blame))
    } else {
        menu
    }
}

fn centered_text(text: String, theme: &gpui_kit::component::Theme) -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .p_4()
        .text_sm()
        .text_color(theme.muted_foreground)
        .child(text)
        .into_any_element()
}

/// A byte count for messages.
fn bytes(size: u64) -> usize {
    usize::try_from(size).unwrap_or(usize::MAX)
}

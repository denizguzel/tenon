//! The details pane below the commit list: Commit, Changes and File Tree tabs.

use std::collections::{HashMap, HashSet};

use crate::ui::icons::Ph;
use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    diff::DiffFile,
    h_flex,
    menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
    resizable::{h_resizable, resizable_panel},
    text::TextView,
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{
    AnyElement, ClickEvent, ClipboardItem, Context, ElementId, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, Role, StatefulInteractiveElement as _, Styled as _, Window,
    div, prelude::FluentBuilder as _, rems, uniform_list,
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
use crate::ui::{avatars, diff_settings, diff_view};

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
            (None, _) => crate::ui::style::centered_text(fl!("history-select-commit"), &theme),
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
                Loadable::Failed(error) => {
                    crate::ui::style::centered_text(text::error(error), &theme)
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

    /// A commit on one panel: on the left what it is (author, message, refs, SHA,
    /// parents) above its files, changed or all of them; on the right the selected file's
    /// diff, or its content at the commit.
    fn render_commit(
        &self,
        data: &CommitDetails,
        details: &Details,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let header = self.render_commit_header(data, cx);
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
        let mode = |id: &'static str, label: String, tab: DetailTab| {
            let selected = self.tab == tab;
            div()
                .id(id)
                .px_2()
                .py_0p5()
                .rounded(theme.radius)
                .cursor_pointer()
                .when(selected, |this| {
                    this.bg(theme.background)
                        .shadow_xs()
                        .text_color(theme.foreground)
                })
                .when(!selected, |this| {
                    this.hover(|this| this.text_color(theme.foreground))
                })
                .child(label)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_tab(tab, cx)))
        };
        let files_bar = h_flex()
            .flex_none()
            .h_8()
            .px_2()
            .gap_1()
            .border_b_1()
            .border_color(theme.border)
            .text_xs()
            .font_medium()
            .text_color(theme.muted_foreground)
            .child(
                h_flex()
                    .p_0p5()
                    .gap_0p5()
                    .rounded(theme.radius)
                    .bg(theme.muted)
                    .child(mode(
                        "history-files-changed",
                        fl!("commit-detail-files", count = data.files.len()),
                        DetailTab::Changes,
                    ))
                    .child(mode(
                        "history-files-all",
                        fl!("history-files-all"),
                        DetailTab::Tree,
                    )),
            )
            .child(div().flex_1())
            .when(self.tab == DetailTab::Changes, |this| {
                this.child(diff_settings::tree_toggle("history-files-tree", cx))
            });
        // The message fits its text (up to 60%) until the divider under it is dragged.
        let left = crate::ui::split::vertical(
            crate::ui::split::Vertical {
                id: "history-commit-split",
                fraction: self.header_split,
                min_rems: 4.,
                snap_middle: false,
            },
            div()
                .id("history-commit-header")
                .max_h_full()
                .overflow_y_scroll()
                .p_3()
                .child(header),
            v_flex()
                .size_full()
                .border_t_1()
                .border_color(theme.border)
                .child(files_bar)
                .child(div().flex_1().min_h_0().child(list)),
            |this: &mut Self, split| this.header_split = Some(split),
            cx,
        )
        .into_any_element();
        h_resizable("history-detail-columns")
            .with_state(&self.detail_columns)
            .on_resize(crate::ui::pane_sizes::remember(
                crate::ui::pane_sizes::Pane::HistoryCommit,
            ))
            .child(
                resizable_panel()
                    .size(crate::ui::pane_sizes::size(
                        crate::ui::pane_sizes::Pane::HistoryCommit,
                        440.,
                        cx,
                    ))
                    .size_range(
                        crate::ui::theme::zoomed(240., cx)..crate::ui::theme::zoomed(900., cx),
                    )
                    .child(left),
            )
            // The handle reaches 4px into the diff, whose text selection would take its drag.
            .child(
                resizable_panel()
                    .child(div().size_full().min_w_0().pl(gpui_kit::px(5.)).child(body)),
            )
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
            rems(2.25).to_pixels(gpui_kit::px(16.)) * (cx.theme().font_size / gpui_kit::px(16.)),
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
                    .test_support()
                    .role(Role::Button)
                    .aria_label(fl!("avatar-shuffle-tooltip"))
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

    /// What the commit is: the author with a large avatar, the message, refs, SHA and
    /// parents.
    fn render_commit_header(&self, data: &CommitDetails, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let colors = TenonColors::get(cx);
        let (subject, body) = match data.message.split_once('\n') {
            Some((subject, body)) => (subject.to_owned(), body.trim_matches('\n').to_owned()),
            None => (data.message.clone(), String::new()),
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

        // The SHA and the parents on one line, under the message.
        let copy_id = data.id.0.clone();
        let label = |text: String| div().text_color(theme.muted_foreground).child(text);
        let sha = h_flex()
            .flex_none()
            .gap_1()
            .items_center()
            .child(label(fl!("commit-detail-sha")))
            .child(
                div()
                    .font_family(theme.mono_font_family.clone())
                    .child(data.id.short(12).to_owned()),
            )
            .child(
                Button::new("history-copy-sha")
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(Ph::Copy))
                    .accessibility_label(fl!("commit-detail-copy-sha"))
                    .tooltip(fl!("commit-detail-copy-sha"))
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy_id.clone()));
                    }),
            );
        let single_parent = data.parents.len() == 1;
        let parent_count = data.parents.len() as i64;
        let parents = if data.parents.is_empty() {
            label(fl!("commit-detail-root")).into_any_element()
        } else {
            h_flex()
                .min_w_0()
                .gap_1p5()
                .child(label(fl!(
                    "commit-detail-parent-label",
                    count = parent_count
                )))
                .children(data.parents.iter().enumerate().map(|(ix, parent)| {
                    let target = parent.clone();
                    div()
                        .id(ElementId::from(("history-parent", ix)))
                        .flex_none()
                        .font_family(theme.mono_font_family.clone())
                        .text_color(theme.link)
                        .cursor_pointer()
                        .child(parent.short(7).to_owned())
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.reveal(target.clone(), cx);
                        }))
                }))
                // One parent also shows its subject, as far as it fits.
                .when(single_parent, |this| {
                    let title = data
                        .parents
                        .first()
                        .and_then(|parent| self.rows.position(parent))
                        .and_then(|row| self.rows.get(row))
                        .map(|row| row.summary().to_owned())
                        .unwrap_or_default();
                    this.child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(theme.muted_foreground)
                            .child(title),
                    )
                })
                .into_any_element()
        };

        let checkout = self.checkout_ref(cx);
        let labels = self
            .labels
            .get(&data.id)
            .map(Vec::as_slice)
            .unwrap_or_default();
        v_flex()
            .gap_3()
            .child(person)
            .child(
                v_flex()
                    .gap_1p5()
                    // Selectable, to copy a part of the message.
                    .child(div().text_base().font_semibold().child(TextView::markdown(
                        ElementId::Name(format!("details-subject-{}", data.id.0).into()),
                        commits::literal_markdown(&subject),
                    )))
                    .when(!labels.is_empty(), |this| {
                        this.child(h_flex().flex_wrap().gap_1().children(ref_badges(
                            labels,
                            colors,
                            &theme,
                            usize::MAX,
                            &format!("details-{}", data.id.0),
                            Some(&checkout),
                        )))
                    })
                    .when(!body.is_empty(), |this| {
                        this.child(div().text_sm().child(TextView::markdown(
                            ElementId::Name(format!("details-body-{}", data.id.0).into()),
                            commits::literal_markdown(&body),
                        )))
                    }),
            )
            .child(h_flex().h_5().gap_3().text_xs().child(sha).child(parents))
            .into_any_element()
    }

    /// The commit's changed files, as a list or a folder tree.
    fn render_changes_list(
        &self,
        data: &CommitDetails,
        details: &Details,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        if data.files.is_empty() {
            return crate::ui::style::centered_text(fl!("commit-detail-no-files"), &theme);
        }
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
    }

    /// The selected changed file's diff.
    fn render_changes_body(
        &self,
        details: &Details,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let body = match &details.diff {
            DiffShown::Idle => {
                crate::ui::style::centered_text(fl!("commit-detail-select-file"), &theme)
            }
            DiffShown::Loading => div().into_any_element(),
            DiffShown::Text(image) => {
                let diff = diff_view::diff(&self.diff, cx);
                let diff = diff_view::keyboard(diff, &self.diff_keys, &self.diff, window, cx);
                crate::ui::preview::with_diff(image.as_ref(), diff, cx)
            }
            DiffShown::Binary => {
                crate::ui::style::centered_text(fl!("commit-detail-binary"), &theme)
            }
            DiffShown::Preview(view) => crate::ui::preview::alone(view, cx),
            DiffShown::TooLarge(size) => crate::ui::style::centered_text(
                fl!("commit-detail-too-large", size = bytes(*size)),
                &theme,
            ),
            DiffShown::Unchanged => {
                crate::ui::style::centered_text(fl!("commit-detail-unchanged"), &theme)
            }
            DiffShown::Failed(error) => crate::ui::style::centered_text(text::error(error), &theme),
        };
        let title = div()
            .min_w_0()
            .truncate()
            .text_sm()
            .children(details.file.clone());
        v_flex()
            .size_full()
            .child(diff_view::header(title, None, &self.diff, cx))
            .child(div().flex_1().min_h_0().child(body))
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
                    FileLine::Folder { name, path, depth } => {
                        // The whole row opens and closes the folder, behind a caret like
                        // the folders in Local Changes.
                        let collapsed = details.collapsed.contains(path);
                        let folder = path.clone();
                        return Some(
                            h_flex()
                                .id(ElementId::Name(format!("history-dir:{path}").into()))
                                .h_6()
                                .pl_2()
                                .pr_3p5()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .cursor_pointer()
                                .hover(|this| this.bg(theme.list_hover))
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    if let Some(details) = this.details.as_mut() {
                                        details.toggle_folder(&folder);
                                        cx.notify();
                                    }
                                }))
                                .child(crate::ui::local_changes::indent_guides(
                                    *depth,
                                    theme.border,
                                ))
                                .child(
                                    div().flex_none().w_4().flex().justify_center().child(
                                        Icon::new(if collapsed {
                                            Ph::CaretRight
                                        } else {
                                            Ph::CaretDown
                                        })
                                        .size_3(),
                                    ),
                                )
                                .child(icon_slot(if collapsed {
                                    Ph::Folder
                                } else {
                                    Ph::FolderOpen
                                }))
                                .child(div().w_1p5())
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
                                .pl_2()
                                // Room for the scrollbar, which is drawn over the list.
                                .pr_3p5()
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
                                .child(crate::ui::local_changes::indent_guides(depth, theme.border))
                                // The caret's place stays empty so names line up with
                                // folders'.
                                .when(details.lines_tree, |this| {
                                    this.child(div().flex_none().w_4())
                                })
                                .child(icon_slot(Ph::File))
                                .child(div().w_1p5())
                                // The name takes what it needs; the folder after it gets
                                // what is left (`flex_1` grows from nothing), so the name is
                                // cut only when the row itself is too narrow.
                                .child(
                                    div()
                                        .min_w_0()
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
                                        .ml_1p5()
                                        .truncate()
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child(dir),
                                )
                                .child(crate::ui::style::status_badge(color, 0.16).child(letter)),
                        )
                        .into_any_element(),
                )
            })
            .collect()
    }

    /// Every file of the commit's tree, folders opening on a click.
    fn render_tree_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let rows = self
            .details
            .as_ref()
            .map_or(0, |details| details.tree.rows.len());
        crate::ui::scroll::with_scrollbar(
            uniform_list(
                "history-tree",
                rows,
                cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                    this.render_tree_rows(range, cx)
                }),
            )
            .track_scroll(&self.tree_scroll)
            .size_full(),
            &self.tree_scroll,
        )
    }

    /// The selected file's content at the commit.
    fn render_tree_body(
        &self,
        details: &Details,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        match &details.tree.content {
            FileShown::Idle => {
                crate::ui::style::centered_text(fl!("commit-detail-select-tree-file"), &theme)
            }
            FileShown::Loading => div().into_any_element(),
            FileShown::Binary => {
                crate::ui::style::centered_text(fl!("commit-detail-binary"), &theme)
            }
            FileShown::TooLarge(size) => crate::ui::style::centered_text(
                fl!("commit-detail-too-large", size = bytes(*size)),
                &theme,
            ),
            FileShown::Failed(error) => crate::ui::style::centered_text(text::error(error), &theme),
            FileShown::Text(text) => {
                CodeView::new("history-file-content", text, &self.content_scroll).render(window, cx)
            }
        }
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

/// A tree icon in a column as wide as one level of indentation, so the guide of the level
/// below runs under its middle.
fn icon_slot(icon: Ph) -> impl IntoElement {
    div()
        .flex_none()
        .w_4()
        .flex()
        .justify_center()
        .child(Icon::new(icon).size_3p5())
}

/// A byte count for messages.
fn bytes(size: u64) -> usize {
    usize::try_from(size).unwrap_or(usize::MAX)
}

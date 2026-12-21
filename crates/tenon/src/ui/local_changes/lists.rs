//! The left column: the Unstaged and Staged lists, as flat rows or as a folder tree, drawn
//! with the kit's pane bar, tree rows and virtual list. The rows bind no keys; the list's
//! own key handler (`key_down`) stages, moves and selects, and Delete (`DiscardFiles`)
//! discards.

use crate::ui::icons::Ph;
use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::{
    AnyElement, ClickEvent, Context, ElementId, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseDownEvent, ParentElement as _, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, prelude::FluentBuilder as _,
};
use tenon_kit::controls::{ActionButton, IconButton};
use tenon_kit::feedback::EmptyState;
use tenon_kit::foundations::{CountKind, CountPill, FileStatus, StatusLetter};
use tenon_kit::layout::{Split, SplitSize};
use tenon_kit::list::PaneBar;
use tenon_kit::menu::ContextMenuExt as _;
use tenon_kit::table::VirtualList;
use tenon_kit::tree::TreeRow;

use super::menus::{MenuRow, change_menu, folder_menu};
use super::{DiscardFiles, LocalChangesView, UNSTAGED_KEY_CONTEXT};
use crate::changes::Section;
use crate::changes::TreeLine as Line;
use crate::i18n::fl;
use crate::ui::diff_settings;
use crate::ui::theme::TenonColors;

/// The prefix of a section's row ids: `u:<path>`, `s-dir:<folder>`.
fn id_prefix(section: Section) -> &'static str {
    match section {
        Section::Unstaged => "u",
        Section::Staged => "s",
    }
}

/// The row button's icon and its tooltip (also its accessible name).
fn stage_button(section: Section) -> (Ph, String) {
    match section {
        Section::Unstaged => (Ph::Plus, fl!("changes-stage-tooltip")),
        Section::Staged => (Ph::Minus, fl!("changes-unstage-tooltip")),
    }
}

impl LocalChangesView {
    pub(super) fn render_pane_header(
        &self,
        section: Section,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let count = self.list(section).rows.len();
        // "All" is always there as an icon; the selection gets a button of its own.
        let selected = self.list(section).selected.len() as i64;
        let conflicts = match section {
            Section::Unstaged => self.conflicted_paths().count(),
            Section::Staged => 0,
        };
        let (title, all_label, selected_label) = match section {
            Section::Unstaged => (
                fl!("changes-unstaged"),
                fl!("changes-stage-all"),
                fl!("changes-stage-selected", count = selected),
            ),
            Section::Staged => (
                fl!("changes-staged"),
                fl!("changes-unstage-all"),
                fl!("changes-unstage-selected", count = selected),
            ),
        };
        PaneBar::new()
            .title(title)
            .child(CountPill::new(count).kind(CountKind::Tab))
            .when(section == Section::Unstaged, |this| {
                this.child(diff_settings::tree_toggle("changes-tree", cx))
            })
            .when(conflicts > 0, |this| {
                this.child(
                    ActionButton::ghost("stage-resolved", fl!("conflict-stage-resolved"))
                        .xsmall()
                        .icon(Ph::CheckCircle)
                        .loading(self.staging_resolved)
                        .tooltip(fl!("conflict-stage-resolved-tooltip"))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.stage_resolved(window, cx)
                        })),
                )
            })
            .when(selected > 0, |this| {
                this.child(
                    ActionButton::outline(("stage-selected", section as usize), selected_label)
                        .xsmall()
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.stage_from_header(section, false, window, cx)
                        })),
                )
            })
            // Not while files conflict: it would stage them unresolved, and "Stage resolved"
            // stands in its place.
            .when(count > 0 && conflicts == 0, |this| {
                this.child(
                    ActionButton::ghost(("stage-all", section as usize), all_label)
                        .xsmall()
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.stage_from_header(section, true, window, cx)
                        })),
                )
            })
    }

    pub(super) fn render_list(&mut self, section: Section, cx: &mut Context<Self>) -> AnyElement {
        let list = self.list(section);
        let scroll = list.scroll.clone();
        let focus = list.focus.clone();
        let (id, body_id, empty_id) = match section {
            Section::Unstaged => ("unstaged-list", "unstaged-body", "unstaged-empty"),
            Section::Staged => ("staged-list", "staged-body", "staged-empty"),
        };
        // An empty pane says so, quietly, instead of showing a blank area.
        let content = if list.lines.is_empty() {
            EmptyState::line(
                empty_id,
                match section {
                    Section::Unstaged => fl!("changes-unstaged-empty"),
                    Section::Staged => fl!("changes-staged-empty"),
                },
            )
            .into_any_element()
        } else {
            let view = cx.entity();
            VirtualList::new(id, list.lines.len(), move |range, window, cx| {
                view.update(cx, |this, cx| {
                    range
                        .map(|line| this.render_line(section, line, window, cx))
                        .collect()
                })
            })
            .scroll(&scroll)
            .into_any_element()
        };
        v_flex()
            .size_full()
            .min_h_0()
            .child(self.render_pane_header(section, cx))
            .child(
                div()
                    .id(body_id)
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .bg(cx.theme().background)
                    .track_focus(&focus)
                    .when(section == Section::Unstaged, |this| {
                        this.key_context(UNSTAGED_KEY_CONTEXT)
                            .on_action(cx.listener(|this, _: &DiscardFiles, window, cx| {
                                this.discard_selected(window, cx)
                            }))
                    })
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        this.key_down(section, event, window, cx);
                    }))
                    .child(content),
            )
            .into_any_element()
    }

    pub(super) fn render_line(
        &self,
        section: Section,
        line: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match self.list(section).lines.get(line) {
            Some(Line::File { ix, depth }) => {
                let (ix, depth) = (*ix, *depth);
                self.render_row(section, ix, depth, window, cx)
            }
            Some(Line::Folder { name, path, depth }) => {
                self.render_folder(section, name, path, *depth, window, cx)
            }
            None => div().into_any_element(),
        }
    }

    /// A folder of the tree view: selects, stages and offers a menu for the files inside.
    /// The caret opens and closes it.
    pub(super) fn render_folder(
        &self,
        section: Section,
        name: &str,
        folder: &str,
        depth: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let list = self.list(section);
        let files = list.folder_files(folder);
        let selected = list.folders.contains(folder)
            && !files.is_empty()
            && files.iter().all(|path| list.selected.contains(path));
        let focused = list.focus.contains_focused(window, cx);
        let collapsed = list.collapsed.contains(folder);
        let prefix = id_prefix(section);
        let (button_icon, tooltip) = stage_button(section);
        let view = cx.entity();
        let (click, right, button, toggle, menu_folder) = (
            folder.to_owned(),
            folder.to_owned(),
            folder.to_owned(),
            folder.to_owned(),
            folder.to_owned(),
        );
        let toggle_view = view.clone();
        let row = TreeRow::new(format!("{prefix}-dir:{folder}"), name.to_owned())
            .folder(!collapsed)
            .chevron(true)
            .muted(true)
            .level(depth)
            // How many changed files are inside, in the status letters' column.
            .count(files.len())
            .selected(selected)
            .focused(focused)
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.folder_clicked(section, &click, event, window, cx);
            }))
            .on_toggle(move |_, _, cx| {
                toggle_view.update(cx, |this, cx| {
                    this.list_mut(section).toggle_folder(&toggle);
                    cx.notify();
                });
            })
            .on_right_mouse_down(cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                this.folder_right_clicked(section, &right, window, cx);
            }))
            .hover_action(
                IconButton::new(format!("{prefix}-dir-btn:{folder}"), button_icon, tooltip)
                    .stop_propagation()
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        let paths = this.list(section).folder_files(&button);
                        this.toggle_stage(section, paths, window, cx);
                    })),
            );
        div()
            .size_full()
            .child(row)
            .context_menu(move |menu, window, cx| {
                folder_menu(&view, section, &menu_folder).build(menu, window, cx)
            })
            .into_any_element()
    }

    pub(super) fn render_row(
        &self,
        section: Section,
        ix: usize,
        depth: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let list = self.list(section);
        let Some(row) = list.rows.get(ix) else {
            return div().into_any_element();
        };
        let colors = TenonColors::get(cx);
        let selected = list.selected.contains(&row.path);
        let focused = list.focus.contains_focused(window, cx);
        let path = row.path.clone();
        let prefix = id_prefix(section);
        let deleted = row.code == "D";
        let conflicted = row.code == "U";
        let untracked = row.code == "?";
        let status = FileStatus::from_code(row.code).unwrap_or(FileStatus::Modified);
        let tree = diff_settings::get(cx).changes_tree;
        let (button_icon, tooltip) = stage_button(section);
        let view = cx.entity();
        let click_path = path.clone();
        let right_path = path.clone();
        let button_path = path.clone();
        let menu_path = path.clone();
        let label_path = path.clone();
        // The status explains itself on hover ("Renamed (was old.rs)").
        let status_label: SharedString = row.label.clone().into();
        let letter = div().flex_none().ml_1().child(
            StatusLetter::new(status)
                .id(ElementId::Name(format!("{prefix}-code:{path}").into()))
                .tooltip(status_label),
        );

        let row_id = ElementId::Name(format!("{prefix}:{path}").into());
        let item = TreeRow::new(row_id, row.file_name.clone())
            .icon(Ph::File)
            .selected(selected)
            .focused(focused)
            .strikethrough(deleted)
            .when(conflicted, |this| this.label_color(colors.conflict))
            // In the tree, the caret's place stays empty so names line up with folders'.
            .when(tree, |this| this.level(depth).chevron_gap(true))
            .when(!tree && !row.directory.is_empty(), |this| {
                this.suffix(row.directory.clone())
            })
            .trailing(letter)
            .hover_action(
                IconButton::new(
                    ElementId::Name(format!("{prefix}-btn:{path}").into()),
                    button_icon,
                    tooltip,
                )
                .stop_propagation()
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    let paths = this.targets(section, &button_path);
                    this.toggle_stage(section, paths, window, cx);
                })),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.row_clicked(section, &click_path, event, window, cx);
            }))
            .on_right_mouse_down(cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                this.row_right_clicked(section, &right_path, window, cx);
            }))
            // The driver and assistive technology know a file by its path, and the flat
            // view is a list rather than a tree.
            .decorate(move |element| {
                element
                    .role(if tree { Role::TreeItem } else { Role::ListItem })
                    .aria_label(label_path)
            });
        div()
            .size_full()
            .child(item)
            .context_menu(move |menu, window, cx| {
                let row = MenuRow {
                    section,
                    path: &menu_path,
                    conflicted,
                    untracked,
                };
                change_menu(&view, row).build(menu, window, cx)
            })
            .into_any_element()
    }

    pub(super) fn render_file_column(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let unstaged = self.render_list(Section::Unstaged, cx);
        // Nothing staged: the Staged pane folds to its header instead of taking half
        // the column with an empty area.
        if self.staged.rows.is_empty() {
            return v_flex()
                .size_full()
                .child(div().flex_1().min_h_0().child(unstaged))
                .child(
                    div()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .child(self.render_pane_header(Section::Staged, cx)),
                )
                .into_any_element();
        }
        let staged = self.render_list(Section::Staged, cx);
        let view = cx.entity().downgrade();
        // The divider snaps to the middle while it is dragged.
        Split::vertical("local-changes-lists", unstaged, staged)
            .size(SplitSize::Fraction(self.lists_split))
            .min_first(4.)
            .min_second(4.)
            .snap_middle(true)
            .on_resize(move |size, _, cx| {
                if let SplitSize::Fraction(fraction) = size {
                    let _ = view.update(cx, |this, cx| {
                        this.lists_split = fraction;
                        cx.notify();
                    });
                }
            })
            .into_any_element()
    }
}

//! The left column: the Unstaged and Staged lists, as flat rows or as a folder tree.

use std::ops::Range;

use crate::ui::icons::Ph;
use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::ContextMenuExt as _,
    scroll::Scrollbar,
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{
    AnyElement, ClickEvent, Context, ElementId, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _,
    uniform_list,
};

use super::LocalChangesView;
use super::indent_guides;
use super::menus::{MenuRow, change_menu, folder_menu};
use crate::changes::Section;
use crate::changes::TreeLine as Line;
use crate::i18n::fl;
use crate::ui::diff_settings;
use crate::ui::theme::TenonColors;

impl LocalChangesView {
    pub(super) fn render_pane_header(
        &self,
        section: Section,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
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
        crate::ui::style::pane_bar(cx)
            .text_xs()
            .font_medium()
            .text_color(theme.muted_foreground)
            .child(div().child(title))
            .child(div().child(count.to_string()))
            .child(div().flex_1())
            .when(section == Section::Unstaged, |this| {
                this.child(diff_settings::tree_toggle("changes-tree", cx))
            })
            .when(conflicts > 0, |this| {
                this.child(
                    Button::new("stage-resolved")
                        .ghost()
                        .xsmall()
                        .icon(Ph::CheckCircle)
                        .label(fl!("conflict-stage-resolved"))
                        .loading(self.staging_resolved)
                        .tooltip(fl!("conflict-stage-resolved-tooltip"))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.stage_resolved(window, cx)
                        })),
                )
            })
            .when(selected > 0, |this| {
                this.child(
                    Button::new(("stage-selected", section as usize))
                        .outline()
                        .xsmall()
                        .label(selected_label)
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.stage_from_header(section, false, window, cx)
                        })),
                )
            })
            .when(count > 0, |this| {
                this.child(
                    Button::new(("stage-all", section as usize))
                        .ghost()
                        .xsmall()
                        .label(all_label)
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.stage_from_header(section, true, window, cx)
                        })),
                )
            })
    }

    pub(super) fn render_list(
        &mut self,
        section: Section,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let list = self.list(section);
        let scroll = list.scroll.clone();
        let focus = list.focus.clone();
        let theme = cx.theme().clone();
        let id = match section {
            Section::Unstaged => "unstaged-list",
            Section::Staged => "staged-list",
        };
        let _ = window;
        // An empty pane says so, quietly, instead of showing a blank area.
        let empty = list.lines.is_empty().then(|| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(match section {
                    Section::Unstaged => fl!("changes-unstaged-empty"),
                    Section::Staged => fl!("changes-staged-empty"),
                })
        });
        v_flex()
            .size_full()
            .min_h_0()
            .child(self.render_pane_header(section, cx))
            .child(
                div()
                    .id(match section {
                        Section::Unstaged => "unstaged-body",
                        Section::Staged => "staged-body",
                    })
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .bg(theme.background)
                    .track_focus(&focus)
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        this.key_down(section, event, window, cx);
                    }))
                    .child(
                        uniform_list(
                            id,
                            list.lines.len(),
                            cx.processor(
                                move |this, range: Range<usize>, window, cx| -> Vec<AnyElement> {
                                    range
                                        .map(|line| this.render_line(section, line, window, cx))
                                        .collect()
                                },
                            ),
                        )
                        .track_scroll(&scroll)
                        .size_full(),
                    )
                    .child(Scrollbar::vertical(&scroll))
                    .children(empty),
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
    pub(super) fn render_folder(
        &self,
        section: Section,
        name: &str,
        folder: &str,
        depth: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let list = self.list(section);
        let files = list.folder_files(folder);
        let selected = list.folders.contains(folder)
            && !files.is_empty()
            && files.iter().all(|path| list.selected.contains(path));
        let focused = list.focus.contains_focused(window, cx);
        let prefix = match section {
            Section::Unstaged => "u",
            Section::Staged => "s",
        };
        let (button_icon, tooltip) = match section {
            Section::Unstaged => (Ph::Plus, fl!("changes-stage-tooltip")),
            Section::Staged => (Ph::Minus, fl!("changes-unstage-tooltip")),
        };
        let group: SharedString = format!("folder-{prefix}-{folder}").into();
        let view = cx.entity();
        let (click, right, button, menu_folder) = (
            folder.to_owned(),
            folder.to_owned(),
            folder.to_owned(),
            folder.to_owned(),
        );
        let collapsed = list.collapsed.contains(folder);
        let toggle = folder.to_owned();
        let element = h_flex()
            .id(ElementId::Name(format!("{prefix}-dir:{folder}").into()))
            .test_support()
            .role(Role::TreeItem)
            .aria_label(name.to_owned())
            .aria_selected(selected)
            .aria_expanded(!collapsed)
            .group(group.clone())
            .map(|row| crate::ui::style::list_row(row, selected, focused, cx))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.folder_clicked(section, &click, event, window, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    this.folder_right_clicked(section, &right, cx);
                }),
            )
            .child(indent_guides(depth, theme.border))
            .child(
                div()
                    .id(ElementId::Name(
                        format!("{prefix}-dir-caret:{folder}").into(),
                    ))
                    .flex_none()
                    .w_4()
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .child(
                        Icon::new(if collapsed {
                            Ph::CaretRight
                        } else {
                            Ph::CaretDown
                        })
                        .size_3()
                        .text_color(theme.muted_foreground),
                    )
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        this.list_mut(section).toggle_folder(&toggle);
                        cx.notify();
                    })),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1p5()
                    .child(
                        Icon::new(if collapsed {
                            Ph::Folder
                        } else {
                            Ph::FolderOpen
                        })
                        .size_3p5()
                        .text_color(theme.muted_foreground),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(theme.muted_foreground)
                            .child(name.to_owned()),
                    ),
            )
            .child(
                crate::ui::style::hover_slot(&group, selected).child(
                    Button::new(ElementId::Name(format!("{prefix}-dir-btn:{folder}").into()))
                        .ghost()
                        .small()
                        .icon(button_icon)
                        .accessibility_label(tooltip.clone())
                        .tooltip(tooltip)
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            cx.stop_propagation();
                            let paths = this.list(section).folder_files(&button);
                            this.toggle_stage(section, paths, window, cx);
                        })),
                ),
            )
            // How many changed files are inside, in the status badges' column.
            .child(
                div()
                    .flex_none()
                    .min_w_5()
                    .ml_1()
                    .text_xs()
                    .text_center()
                    .text_color(theme.muted_foreground)
                    .child(files.len().to_string()),
            );
        div()
            .h_6()
            .w_full()
            .child(element)
            .context_menu(move |menu, _, cx| folder_menu(menu, &view, section, &menu_folder, cx))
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
        let theme = cx.theme().clone();
        let colors = TenonColors::get(cx);
        let selected = list.selected.contains(&row.path);
        let focused = list.focus.contains_focused(window, cx);
        let path = row.path.clone();
        let prefix = match section {
            Section::Unstaged => "u",
            Section::Staged => "s",
        };
        let letter_color = status_color(row.code, &colors);
        let deleted = row.code == "D";
        let conflicted = row.code == "U";
        let untracked = row.code == "?";
        let letter = if conflicted { "!" } else { row.code };
        let tree = diff_settings::get(cx).changes_tree;
        let (button_icon, tooltip) = match section {
            Section::Unstaged => (Ph::Plus, fl!("changes-stage-tooltip")),
            Section::Staged => (Ph::Minus, fl!("changes-unstage-tooltip")),
        };
        let row_id = ElementId::Name(format!("{prefix}:{path}").into());
        let group: SharedString = format!("row-{prefix}-{ix}").into();
        let view = cx.entity();
        let click_path = path.clone();
        let right_path = path.clone();
        let button_path = path.clone();
        let menu_path = path.clone();

        let element = h_flex()
            .id(row_id)
            .test_support()
            .role(if tree { Role::TreeItem } else { Role::ListItem })
            .aria_label(path.clone())
            .aria_selected(selected)
            .group(group.clone())
            .map(|row| crate::ui::style::list_row(row, selected, focused, cx))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.row_clicked(section, &click_path, event, window, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    this.row_right_clicked(section, &right_path, cx);
                }),
            )
            // In the tree, the caret's place stays empty so names line up with folders'.
            .when(tree, |this| {
                this.child(indent_guides(depth, theme.border))
                    .child(div().flex_none().w_4())
            })
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .gap_1p5()
                    .child(
                        Icon::new(Ph::File)
                            .size_3p5()
                            .text_color(theme.muted_foreground),
                    )
                    .child(
                        div()
                            .flex_none()
                            .whitespace_nowrap()
                            .when(deleted, |this| {
                                this.line_through().text_color(theme.muted_foreground)
                            })
                            .when(conflicted, |this| this.text_color(colors.conflict))
                            .child(row.file_name.clone()),
                    )
                    .when(!tree && !row.directory.is_empty(), |this| {
                        this.child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(row.directory.clone()),
                        )
                    }),
            )
            .child(
                crate::ui::style::hover_slot(&group, selected).child(
                    Button::new(ElementId::Name(format!("{prefix}-btn:{path}").into()))
                        .ghost()
                        .small()
                        .icon(button_icon)
                        .accessibility_label(tooltip.clone())
                        .tooltip(tooltip)
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            cx.stop_propagation();
                            let paths = this.targets(section, &button_path);
                            this.toggle_stage(section, paths, window, cx);
                        })),
                ),
            )
            .child(
                // The status explains itself on hover ("Renamed (was old.rs)").
                crate::ui::style::status_badge(letter_color, if untracked { 0.24 } else { 0.16 })
                    .id(ElementId::Name(format!("{prefix}-code:{path}").into()))
                    .tooltip({
                        let label: SharedString = row.label.clone().into();
                        move |window, cx| Tooltip::new(label.clone()).build(window, cx)
                    })
                    .child(letter),
            );
        div()
            .h_6()
            .w_full()
            .child(element)
            .context_menu(move |menu, window, cx| {
                let row = MenuRow {
                    section,
                    path: &menu_path,
                    conflicted,
                    untracked,
                };
                change_menu(menu, &view, row, window, cx)
            })
            .into_any_element()
    }

    pub(super) fn render_file_column(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let unstaged = self.render_list(Section::Unstaged, window, cx);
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
        let staged = self.render_list(Section::Staged, window, cx);
        // The divider snaps to the middle while it is dragged.
        crate::ui::split::vertical(
            crate::ui::split::Vertical {
                id: "local-changes-lists",
                fraction: Some(self.lists_split),
                min_rems: 4.,
                snap_middle: true,
            },
            unstaged,
            staged,
            |this: &mut Self, split| this.lists_split = split,
            cx,
        )
        .into_any_element()
    }

    pub(super) fn empty_state(
        &self,
        icon: Ph,
        title: String,
        description: Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_1()
            .bg(theme.background)
            .child(
                Icon::new(icon)
                    .size_8()
                    .text_color(theme.muted_foreground.opacity(0.6)),
            )
            .child(div().text_sm().child(title))
            .children(description.map(|text| {
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(text)
            }))
            .into_any_element()
    }
}

pub(super) fn status_color(code: &str, colors: &TenonColors) -> gpui_kit::Hsla {
    match code {
        "A" => colors.added,
        "D" => colors.deleted,
        "R" | "C" => colors.renamed,
        "U" => colors.conflict,
        "?" => colors.untracked,
        _ => colors.modified,
    }
}

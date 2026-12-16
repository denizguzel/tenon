//! Stories of `tenon_kit::tree`.

use std::collections::HashSet;

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, AnyView, App, AppContext as _, ClickEvent, Context, Entity, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Window, div, px,
};
use tenon_kit::controls::IconButton;
use tenon_kit::feedback::EmptyState;
use tenon_kit::foundations::{FileStatus, StatusLetter};
use tenon_kit::icons::Ph;
use tenon_kit::list::PaneBar;
use tenon_kit::theme::TenonColors;
use tenon_kit::tree::{
    DragGhost, DropStyleExt as _, Edge, Expansion, GhostShape, PathLine, ReorderRow, RowSelection,
    SidebarSection, TreeRow, path_tree, visible_lines,
};

use super::{Story, specimen, stateless, variants};

pub(crate) fn stories() -> Vec<Story> {
    vec![
        Story {
            id: "tree.row",
            section: "Trees",
            title: "Tree row",
            build: |window, cx| -> AnyView { cx.new(|cx| RowStates::new(window, cx)).into() },
        },
        Story {
            id: "tree.section",
            section: "Trees",
            title: "Sidebar section",
            build: |_, cx| -> AnyView { cx.new(|_| Sections::default()).into() },
        },
        Story {
            id: "tree.drag",
            section: "Trees",
            title: "Drag and drop looks",
            build: |_, cx| stateless(drag_looks, cx),
        },
        Story {
            id: "tree.rebase",
            section: "Trees",
            title: "Reorderable rows",
            build: |_, cx| -> AnyView { cx.new(|_| Rebase::new()).into() },
        },
        Story {
            id: "tree.sidebar",
            section: "Trees",
            title: "Repository sidebar",
            build: |_, cx| -> AnyView { cx.new(|_| Sidebar::new()).into() },
        },
        Story {
            id: "tree.changes",
            section: "Trees",
            title: "Local Changes tree",
            build: |_, cx| -> AnyView { cx.new(|_| Changes::new()).into() },
        },
    ]
}

fn frame(width: f32, content: impl IntoElement, cx: &App) -> impl IntoElement {
    div()
        .w(px(width))
        .border_1()
        .border_color(cx.theme().border)
        .rounded(cx.theme().radius)
        .overflow_hidden()
        .child(content)
}

// ---------------------------------------------------------------------------------------
// tree.row

struct RowStates {
    rename: Entity<InputState>,
    open: bool,
}

impl RowStates {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let rename = cx.new(|cx| InputState::new(window, cx).default_value("feature/login"));
        Self { rename, open: true }
    }
}

impl Render for RowStates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = TenonColors::get(cx);
        let view = cx.entity();
        let toggle = move |open: bool, _: &mut Window, cx: &mut App| {
            view.update(cx, |this, cx| {
                this.open = open;
                cx.notify();
            })
        };
        let states = variants()
            .columns(2)
            .variant(
                "Normal (hover to see it)",
                TreeRow::new("r-normal", "main").icon(Ph::GitBranch),
            )
            .variant(
                "Selected, list focused",
                TreeRow::new("r-selected", "main")
                    .icon(Ph::GitBranch)
                    .selected(true),
            )
            .variant(
                "Selected, list not focused",
                TreeRow::new("r-unfocused", "main")
                    .icon(Ph::GitBranch)
                    .selected(true)
                    .focused(false),
            )
            .variant(
                "Picked with others",
                TreeRow::new("r-picked", "release/1.x")
                    .icon(Ph::GitBranch)
                    .picked(true),
            )
            .variant(
                "Picked, the keyboard's cursor (ring)",
                TreeRow::new("r-cursor", "release/1.x")
                    .icon(Ph::GitBranch)
                    .picked(true)
                    .cursor(true)
                    .inset(true),
            )
            .variant(
                "Drop target",
                TreeRow::new("r-drop", "main")
                    .icon(Ph::GitBranch)
                    .drop_target(true),
            )
            .variant(
                "Insertion bar before",
                TreeRow::new("r-before", "main")
                    .icon(Ph::GitBranch)
                    .drop_edge(Edge::Before),
            )
            .variant(
                "Insertion bar after",
                TreeRow::new("r-after", "main")
                    .icon(Ph::GitBranch)
                    .drop_edge(Edge::After),
            )
            .variant(
                "Emphasized (checked out), count and sync",
                TreeRow::new("r-head", "main")
                    .icon(Ph::Check)
                    .emphasized(true)
                    .trailing(IconButton::new("r-head-more", Ph::DotsThree, "More")),
            )
            .variant(
                "Faded: no remote has it",
                TreeRow::new("r-faded", "wip/spike")
                    .icon(Ph::GitBranch)
                    .faded(true)
                    .child(
                        gpui_kit::component::Icon::new(Ph::CloudSlash)
                            .size(tenon_kit::foundations::tokens::icon::BADGE)
                            .text_color(cx.theme().muted_foreground),
                    ),
            )
            .variant(
                "Suffix (worktree's branch)",
                TreeRow::new("r-suffix", "../tenon-feature")
                    .icon(Ph::TreeStructure)
                    .suffix("feature/login"),
            )
            .variant(
                "Folder with count, no chevron (sidebar)",
                TreeRow::new("r-folder", "feature")
                    .folder(true)
                    .count(3)
                    .inset(true),
            )
            .variant(
                "Folder with chevron, open",
                TreeRow::new("r-chev-open", "crates/tenon")
                    .folder(self.open)
                    .chevron(true)
                    .muted(true)
                    .count(4)
                    .on_toggle(toggle.clone())
                    .on_click({
                        let toggle = toggle.clone();
                        let open = self.open;
                        move |_, window, cx| toggle(!open, window, cx)
                    }),
            )
            .variant(
                "Folder with chevron, closed",
                TreeRow::new("r-chev-closed", "docs")
                    .folder(false)
                    .chevron(true)
                    .muted(true)
                    .count(12),
            )
            .variant(
                "Nested: level 2 with guides, chevron gap on a file",
                v_flex()
                    .child(
                        TreeRow::new("r-n0", "crates")
                            .folder(true)
                            .chevron(true)
                            .muted(true),
                    )
                    .child(
                        TreeRow::new("r-n1", "tenon")
                            .level(1)
                            .folder(true)
                            .chevron(true)
                            .muted(true),
                    )
                    .child(
                        TreeRow::new("r-n2", "lib.rs")
                            .level(2)
                            .icon(Ph::File)
                            .chevron_gap(true)
                            .trailing(StatusLetter::new(FileStatus::Modified)),
                    ),
            )
            .variant(
                "Without guides",
                TreeRow::new("r-noguides", "lib.rs")
                    .level(2)
                    .guides(false)
                    .icon(Ph::File)
                    .chevron_gap(true),
            )
            .variant(
                "Deleted file",
                TreeRow::new("r-deleted", "old.rs")
                    .icon(Ph::File)
                    .strikethrough(true)
                    .chevron_gap(true)
                    .trailing(StatusLetter::new(FileStatus::Deleted)),
            )
            .variant(
                "Conflicted file",
                TreeRow::new("r-conflict", "merge.rs")
                    .icon(Ph::File)
                    .label_color(colors.conflict)
                    .chevron_gap(true)
                    .trailing(StatusLetter::new(FileStatus::Conflicted)),
            )
            .variant(
                "Hover action",
                TreeRow::new("r-action", "src/lib.rs")
                    .icon(Ph::File)
                    .hover_action(IconButton::new("r-stage", Ph::Plus, "Stage")),
            )
            .variant(
                "Renaming in place",
                TreeRow::new("r-rename", "feature/login")
                    .icon(Ph::GitBranch)
                    .rename(Input::new(&self.rename)),
            )
            .variant(
                "Long label with a tooltip",
                frame(
                    240.,
                    TreeRow::new(
                        "r-long",
                        "feature/an-extremely-long-branch-name-that-is-cut",
                    )
                    .icon(Ph::GitBranch)
                    .tooltip("feature/an-extremely-long-branch-name-that-is-cut")
                    .count(2),
                    cx,
                ),
            );
        v_flex()
            .w_full()
            .child(specimen(
                "Tree row",
                "A ListRow with guides, chevron or folder icon, rename slot, count, picked and drop states. It binds no keys.",
                states,
            ))
            .into_any_element()
    }
}

// ---------------------------------------------------------------------------------------
// tree.section

#[derive(Default)]
struct Sections {
    collapsed: HashSet<&'static str>,
}

impl Render for Sections {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let section = |id: &'static str, title: &'static str, rows: &[&'static str]| {
            let view = view.clone();
            let mut section = SidebarSection::new(id, title)
                .count(rows.len())
                .collapsed(self.collapsed.contains(id))
                .on_toggle(move |collapsed, _, cx| {
                    view.update(cx, |this, cx| {
                        if collapsed {
                            this.collapsed.insert(id);
                        } else {
                            this.collapsed.remove(id);
                        }
                        cx.notify();
                    })
                });
            for row in rows {
                section = section.child(
                    TreeRow::new(format!("{id}-{row}"), *row)
                        .icon(Ph::Tag)
                        .inset(true),
                );
            }
            section
        };
        let sidebar = |content: AnyElement| frame(260., content, cx);
        let open = v_flex().child(section("s-open", "Tags", &["v1.0.0", "v1.1.0"]));
        let empty = v_flex().child(
            SidebarSection::new("s-empty", "Stashes")
                .empty_hint("No stashes. Stash saves changes aside."),
        );
        let bare_empty = v_flex().child(SidebarSection::new("s-bare", "Submodules"));
        let action = v_flex().child(
            SidebarSection::new("s-action", "Remotes")
                .count(1)
                .show_count(true)
                .action(IconButton::new("s-add", Ph::Plus, "Add remote"))
                .child(
                    TreeRow::new("s-origin", "origin")
                        .icon(Ph::Cloud)
                        .inset(true),
                ),
        );
        let collapsed_one = v_flex().child(
            SidebarSection::new("s-collapsed", "Branches")
                .count(42)
                .collapsed(true),
        );
        let cursor_handle = cx.focus_handle();
        let on_cursor = v_flex().child(
            SidebarSection::new("s-cursor", "Worktrees")
                .count(2)
                .show_count(true)
                .cursor(cursor_handle),
        );
        v_flex()
            .w_full()
            .child(specimen(
                "States",
                "Click the open one's header to collapse it.",
                variants()
                    .columns(2)
                    .variant(
                        "Open (a collapsed one shows its count)",
                        sidebar(open.into_any_element()),
                    )
                    .variant("Collapsed", sidebar(collapsed_one.into_any_element()))
                    .variant("Empty with a hint", sidebar(empty.into_any_element()))
                    .variant(
                        "Empty without a hint",
                        sidebar(bare_empty.into_any_element()),
                    )
                    .variant(
                        "Count shown, header action on hover",
                        sidebar(action.into_any_element()),
                    )
                    .variant(
                        "Keyboard cursor on the header",
                        sidebar(on_cursor.into_any_element()),
                    ),
            ))
            .into_any_element()
    }
}

// ---------------------------------------------------------------------------------------
// tree.drag

fn drag_looks(_: &mut Window, cx: &mut App) -> AnyElement {
    let pill = cx.new(|_| DragGhost::new("tenon"));
    let row = cx.new(|_| {
        DragGhost::new("feature/login")
            .icon(Ph::GitBranch)
            .shape(GhostShape::Row)
            .width(px(220.))
    });
    let raised = cx.new(|_| DragGhost::new("tenon").shape(GhostShape::Raised));
    let bar = |id: &'static str, edge: Edge| {
        div().w(px(200.)).child(
            TreeRow::new(id, "A row or a tab")
                .icon(Ph::GitBranch)
                .drop_edge(edge),
        )
    };
    v_flex()
        .w_full()
        .child(specimen(
            "Ghosts",
            "What follows the pointer. The payload type is the app's own; the ghost only needs a label.",
            variants()
                .variant("Pill (a repository)", pill)
                .variant("Row (a branch), 220 px wide", row)
                .variant("Raised (a tab)", raised),
        ))
        .child(specimen(
            "Insertion bar",
            "Where a dragged item lands. On a live element it comes from DropStyleExt::insertion_edge while a payload is dragged over it.",
            variants()
                .variant("Before", bar("d-before", Edge::Before))
                .variant("After", bar("d-after", Edge::After)),
        ))
        .into_any_element()
}

// ---------------------------------------------------------------------------------------
// tree.rebase

struct Rebase {
    commits: Vec<(&'static str, &'static str)>,
}

impl Rebase {
    fn new() -> Self {
        Self {
            commits: vec![
                ("a1b2c3d", "Add the login form"),
                ("e4f5a6b", "Fix the focus ring"),
                (
                    "c7d8e9f",
                    "Rename the session module to a name that is much too long for the row",
                ),
                ("0a1b2c3", "Update the changelog"),
            ],
        }
    }
}

impl Render for Rebase {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let count = self.commits.len();
        let rows = self.commits.iter().enumerate().map(|(ix, (id, summary))| {
            let view = view.clone();
            ReorderRow::new(("rebase-row", ix), ix, count)
                .group("story-rebase")
                .labels("Move up", "Move down", "Drag to reorder")
                .ghost_label(*summary)
                .button_ids(("up", ix), ("down", ix))
                .on_move(move |from, to, _, cx| {
                    view.update(cx, |this, cx| {
                        if from < this.commits.len() && to < this.commits.len() {
                            let item = this.commits.remove(from);
                            this.commits.insert(to, item);
                        }
                        cx.notify();
                    })
                })
                .child(
                    tenon_kit::foundations::text::mono(*id, cx)
                        .w(px(64.))
                        .flex_none()
                        .text_color(cx.theme().muted_foreground),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_sm()
                        .child(*summary),
                )
        });
        v_flex()
            .w_full()
            .child(specimen(
                "Interactive rebase list",
                "Drag the handle, or use the buttons. The first row cannot move up, the last cannot move down.",
                frame(520., v_flex().children(rows), cx),
            ))
            .into_any_element()
    }
}

// ---------------------------------------------------------------------------------------
// tree.sidebar

#[derive(Clone)]
struct DraggedBranch(String);

struct Sidebar {
    branches: Vec<&'static str>,
    remotes: Vec<&'static str>,
    open: Expansion,
    collapsed: HashSet<&'static str>,
    picked: RowSelection<String>,
    cursor: Option<String>,
    dropped: Option<String>,
}

const SECTIONS: [&str; 6] = [
    "Branches",
    "Remotes",
    "Tags",
    "Stashes",
    "Submodules",
    "Worktrees",
];

impl Sidebar {
    fn new() -> Self {
        let mut open = Expansion::default();
        open.set("b:feature", true);
        Self {
            branches: vec![
                "main",
                "feature/login",
                "feature/signup/form",
                "feature/signup/api",
                "fix/typo",
                "release/1.x",
                "wip",
            ],
            remotes: vec!["origin/main", "origin/feature/login", "upstream/main"],
            open,
            collapsed: HashSet::new(),
            picked: RowSelection::default(),
            cursor: None,
            dropped: None,
        }
    }

    fn click(&mut self, id: &str, order: &[String], event: &ClickEvent) {
        let modifiers = event.modifiers();
        if modifiers.shift {
            self.picked.extend(order, id.to_owned());
        } else if modifiers.control || modifiers.platform {
            self.picked.toggle(id.to_owned());
        } else {
            self.picked.click(id.to_owned());
        }
        self.cursor = Some(id.to_owned());
    }
}

impl Render for Sidebar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let theme = cx.theme().clone();
        let multiple = self.picked.is_multiple();

        // Visible rows of the two trees, in order, for Shift ranges.
        let tree_rows = |names: &[&'static str], prefix: &str, open: &Expansion| {
            let lines = path_tree(names.iter().copied(), false);
            let shown = visible_lines(&lines, |path| !open.is_open(&format!("{prefix}:{path}")));
            (lines, shown)
        };
        let (branch_lines, branch_shown) = tree_rows(&self.branches, "b", &self.open);
        let (remote_lines, remote_shown) = tree_rows(&self.remotes, "r", &self.open);
        let mut order: Vec<String> = Vec::new();
        for (lines, shown, names, prefix) in [
            (&branch_lines, &branch_shown, &self.branches, "branch"),
            (&remote_lines, &remote_shown, &self.remotes, "remote"),
        ] {
            for &ix in shown {
                if let PathLine::Leaf { index, .. } = &lines[ix] {
                    order.push(format!("{prefix}:{}", names[*index]));
                }
            }
        }

        let ref_rows = |lines: &[PathLine],
                        shown: &[usize],
                        names: &[&'static str],
                        prefix: &'static str,
                        key: &'static str,
                        head: Option<&str>,
                        cx: &mut Context<Self>| {
            let mut out: Vec<AnyElement> = Vec::new();
            for &ix in shown {
                match &lines[ix] {
                    PathLine::Folder {
                        name,
                        path,
                        depth,
                        leaves,
                    } => {
                        let folder_key = format!("{key}:{path}");
                        let open = self.open.is_open(&folder_key);
                        out.push(
                            TreeRow::new(format!("{prefix}-folder:{path}"), name.clone())
                                .folder(open)
                                .level(*depth)
                                .count(*leaves)
                                .inset(true)
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.open.toggle(&folder_key);
                                    cx.notify();
                                }))
                                .into_any_element(),
                        );
                    }
                    PathLine::Leaf { index, name, depth } => {
                        let full = names[*index];
                        let id = format!("{prefix}:{full}");
                        let is_head = head == Some(full);
                        let picked = self.picked.contains(&id);
                        let cursor = self.cursor.as_deref() == Some(id.as_str());
                        let click_id = id.clone();
                        let click_order = order.clone();
                        let drop_target = full.to_owned();
                        let mut row = TreeRow::new(id.clone(), name.clone())
                            .level(*depth)
                            .icon(if is_head { Ph::Check } else { Ph::GitBranch })
                            .emphasized(is_head)
                            .faded(full == "wip")
                            .picked(picked)
                            .cursor(cursor && multiple)
                            .inset(true)
                            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                                this.click(&click_id, &click_order, event);
                                cx.notify();
                            }));
                        if prefix == "branch" {
                            let ghost_name = full.to_owned();
                            row = row
                                .drag_source(DraggedBranch(full.to_owned()), move |_, _, cx| {
                                    cx.new(|_| {
                                        DragGhost::new(ghost_name.clone())
                                            .icon(Ph::GitBranch)
                                            .shape(GhostShape::Row)
                                            .width(px(220.))
                                    })
                                })
                                .drop_target_for::<DraggedBranch>({
                                    let view = cx.entity();
                                    move |dragged, _, cx| {
                                        let text = format!("{} onto {drop_target}", dragged.0);
                                        view.update(cx, |this, cx| {
                                            this.dropped = Some(text);
                                            cx.notify();
                                        })
                                    }
                                });
                        }
                        if full == "main" {
                            row = row.trailing(
                                h_flex()
                                    .gap_0p5()
                                    .text_xs()
                                    .text_color(theme.success)
                                    .child("↑1"),
                            );
                        }
                        out.push(row.into_any_element());
                    }
                }
            }
            out
        };

        let section = |id: &'static str,
                       title: &'static str,
                       count: usize,
                       rows: Vec<AnyElement>,
                       hint: Option<&'static str>| {
            let view = view.clone();
            let mut section = SidebarSection::new(id, title)
                .count(count)
                .collapsed(self.collapsed.contains(id))
                .on_toggle(move |collapsed, _, cx| {
                    view.update(cx, |this, cx| {
                        if collapsed {
                            this.collapsed.insert(id);
                        } else {
                            this.collapsed.remove(id);
                        }
                        cx.notify();
                    })
                });
            if let Some(hint) = hint {
                section = section.empty_hint(hint);
            }
            for row in rows {
                section = section.child(row);
            }
            section
        };

        let flat =
            |prefix: &'static str, icon: Ph, items: &[(&'static str, Option<&'static str>)]| {
                items
                    .iter()
                    .map(|(name, suffix)| {
                        let mut row = TreeRow::new(format!("{prefix}:{name}"), *name)
                            .icon(icon)
                            .level(1)
                            .inset(true);
                        if let Some(suffix) = suffix {
                            row = row.suffix(*suffix);
                        }
                        row.into_any_element()
                    })
                    .collect::<Vec<_>>()
            };
        let tags = flat(
            "tag",
            Ph::Tag,
            &[("v1.0.0", None), ("v1.1.0", None), ("v2.0.0-rc1", None)],
        );
        let stashes = flat(
            "stash",
            Ph::Archive,
            &[("WIP on main", Some("2 files")), ("Spike", None)],
        );
        let submodules = flat(
            "sub",
            Ph::Package,
            &[
                ("vendor/lib", Some("modified")),
                ("vendor/other", Some("not initialized")),
            ],
        );
        let worktrees = flat(
            "wt",
            Ph::TreeStructure,
            &[("../tenon-feature", Some("feature/login"))],
        );
        let branch_count = self.branches.len();
        let remote_count = self.remotes.len();
        let branch_rows = ref_rows(
            &branch_lines,
            &branch_shown,
            &self.branches,
            "branch",
            "b",
            Some("main"),
            cx,
        );
        let remote_rows = ref_rows(
            &remote_lines,
            &remote_shown,
            &self.remotes,
            "remote",
            "r",
            None,
            cx,
        );
        let status = if multiple {
            format!("{} refs picked", self.picked.len())
        } else {
            self.dropped
                .clone()
                .map(|d| format!("Dropped {d}"))
                .unwrap_or_else(|| {
                    "Ctrl or Shift click picks several; drag a branch onto another".into()
                })
        };
        debug_assert_eq!(SECTIONS.len(), 6);
        v_flex()
            .w_full()
            .gap_2()
            .child(specimen(
                "Repository sidebar",
                "Branches with folders, Remotes, Tags, Stashes, Submodules and Worktrees, as the repository view lays them out.",
                div().child(frame(
                    280.,
                    v_flex()
                        .pb_2()
                        .child(section("sb-branches", "Branches", branch_count, branch_rows, None))
                        .child(section("sb-remotes", "Remotes", remote_count, remote_rows, None))
                        .child(section("sb-tags", "Tags", 3, tags, None))
                        .child(section("sb-stashes", "Stashes", 2, stashes, None))
                        .child(section("sb-submodules", "Submodules", 2, submodules, None))
                        .child(section("sb-worktrees", "Worktrees", 1, worktrees, None))
                        .child(section("sb-empty", "Bisect", 0, Vec::new(), Some("Not bisecting"))),
                    cx,
                )),
            ))
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(SharedString::from(status)),
            )
    }
}

// ---------------------------------------------------------------------------------------
// tree.changes

struct Changes {
    unstaged: Vec<(&'static str, FileStatus)>,
    staged: Vec<(&'static str, FileStatus)>,
    collapsed: [HashSet<String>; 2],
    selected: RowSelection<String>,
}

impl Changes {
    fn new() -> Self {
        Self {
            unstaged: vec![
                ("crates/tenon-kit/src/tree/mod.rs", FileStatus::Added),
                ("crates/tenon-kit/src/tree/row.rs", FileStatus::Added),
                ("crates/tenon-kit/src/lib.rs", FileStatus::Modified),
                ("crates/tenon/src/ui/repo_view.rs", FileStatus::Modified),
                ("crates/tenon/src/ui/old.rs", FileStatus::Deleted),
                ("crates/tenon/src/ui/merge.rs", FileStatus::Conflicted),
                ("README.md", FileStatus::Modified),
                ("notes.txt", FileStatus::Untracked),
            ],
            staged: vec![("docs/DESIGN.md", FileStatus::Modified)],
            collapsed: [HashSet::new(), HashSet::new()],
            selected: RowSelection::default(),
        }
    }

    fn move_files(&mut self, from_unstaged: bool, only: impl Fn(&str) -> bool) {
        let (source, target) = if from_unstaged {
            (&mut self.unstaged, &mut self.staged)
        } else {
            (&mut self.staged, &mut self.unstaged)
        };
        let (moved, kept): (Vec<_>, Vec<_>) = source.drain(..).partition(|(path, _)| only(path));
        *source = kept;
        target.extend(moved);
        target.sort_by_key(|(path, _)| *path);
        self.selected.clear();
    }
}

impl Render for Changes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = TenonColors::get(cx);
        let view = cx.entity();
        let selected_all: Vec<String> = self.selected.picked().to_vec();
        let mut panes = Vec::new();
        for (side, (title, files)) in [("Unstaged", &self.unstaged), ("Staged", &self.staged)]
            .into_iter()
            .enumerate()
        {
            let unstaged = side == 0;
            let lines = path_tree(files.iter().map(|(path, _)| *path), true);
            let shown = visible_lines(&lines, |path| self.collapsed[side].contains(path));
            let (glyph, tooltip) = if unstaged {
                (Ph::Plus, "Stage")
            } else {
                (Ph::Minus, "Unstage")
            };
            let mut body = v_flex();
            if files.is_empty() {
                body = body.child(
                    div()
                        .h(px(64.))
                        .child(EmptyState::line(format!("{side}-empty"), "Nothing here")),
                );
            }
            for ix in shown {
                match &lines[ix] {
                    PathLine::Folder {
                        name,
                        path,
                        depth,
                        leaves,
                    } => {
                        let open = !self.collapsed[side].contains(path);
                        let prefix = format!("{path}/");
                        let toggle = {
                            let view = view.clone();
                            let path = path.clone();
                            move |open: bool, _: &mut Window, cx: &mut App| {
                                view.update(cx, |this, cx| {
                                    if open {
                                        this.collapsed[side].remove(&path);
                                    } else {
                                        this.collapsed[side].insert(path.clone());
                                    }
                                    cx.notify();
                                })
                            }
                        };
                        let stage = {
                            let view = view.clone();
                            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                                let prefix = prefix.clone();
                                view.update(cx, |this, cx| {
                                    this.move_files(unstaged, |p| p.starts_with(&prefix));
                                    cx.notify();
                                })
                            }
                        };
                        body = body.child(
                            TreeRow::new(format!("{side}-dir:{path}"), name.clone())
                                .folder(open)
                                .chevron(true)
                                .muted(true)
                                .level(*depth)
                                .count(*leaves)
                                .on_toggle(toggle.clone())
                                .on_click({
                                    let toggle = toggle.clone();
                                    move |_, window, cx| toggle(!open, window, cx)
                                })
                                .hover_action(
                                    IconButton::new(
                                        format!("{side}-dir-btn:{path}"),
                                        glyph,
                                        tooltip,
                                    )
                                    .on_click(stage),
                                ),
                        );
                    }
                    PathLine::Leaf { index, name, depth } => {
                        let (path, status) = files[*index];
                        let id = format!("{side}:{path}");
                        let picked = selected_all.contains(&id);
                        let stage = {
                            let view = view.clone();
                            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                                view.update(cx, |this, cx| {
                                    this.move_files(unstaged, |p| p == path);
                                    cx.notify();
                                })
                            }
                        };
                        let click_id = id.clone();
                        let view_click = view.clone();
                        body = body.child(
                            TreeRow::new(id, name.clone())
                                .level(*depth)
                                .icon(Ph::File)
                                .chevron_gap(true)
                                .selected(picked)
                                .strikethrough(status == FileStatus::Deleted)
                                .when_conflict(status == FileStatus::Conflicted, colors.conflict)
                                .trailing(StatusLetter::new(status))
                                .hover_action(
                                    IconButton::new(format!("{side}-btn:{path}"), glyph, tooltip)
                                        .on_click(stage),
                                )
                                .on_click(move |event, _, cx| {
                                    let id = click_id.clone();
                                    let multi =
                                        event.modifiers().control || event.modifiers().platform;
                                    view_click.update(cx, |this, cx| {
                                        if multi {
                                            this.selected.toggle(id);
                                        } else {
                                            this.selected.click(id);
                                        }
                                        cx.notify();
                                    })
                                }),
                        );
                    }
                }
            }
            panes.push(
                v_flex()
                    .child(PaneBar::new().title(format!("{title} ({})", files.len())))
                    .child(body),
            );
        }
        let mut column = v_flex().w_full();
        for pane in panes {
            column = column.child(pane);
        }
        v_flex().w_full().child(specimen(
            "Local Changes as a folder tree",
            "Compacted folders with chevrons and counts; stage with the hover button; Ctrl click picks several.",
            frame(380., column, cx),
        ))
    }
}

trait WhenConflict: Sized {
    fn when_conflict(self, conflict: bool, color: gpui_kit::Hsla) -> Self;
}

impl WhenConflict for TreeRow {
    fn when_conflict(self, conflict: bool, color: gpui_kit::Hsla) -> Self {
        if conflict {
            self.label_color(color)
        } else {
            self
        }
    }
}

// Keeps `DropStyleExt` in the story's imports meaningful: a plain element showing the helper.
#[allow(dead_code)]
fn tinted(el: gpui_kit::Stateful<gpui_kit::Div>) -> gpui_kit::Stateful<gpui_kit::Div> {
    el.drop_tint::<DraggedBranch>()
}

//! Stories of `tenon_kit::menu`.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::{
    Anchor, AnyView, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, px, rems,
};
use tenon_kit::controls::{ActionButton, ButtonKind, IconButton};
use tenon_kit::foundations::tokens::width;
use tenon_kit::git::SyncChip;
use tenon_kit::icons::Ph;
use tenon_kit::menu::ContextMenuExt as _;
use tenon_kit::menu::{
    DropdownButton, Menu, MenuItem, PaletteFrame, PaletteRow, PaletteSection, PopoverCard, Tip,
    popover, subsequence_ranges,
};
use tenon_kit::theme::zoomed;

use super::{Story, specimen, variants};

pub(crate) fn stories() -> Vec<Story> {
    vec![
        Story {
            id: "menu.items",
            section: "Menus",
            title: "Menu items",
            build: |window, cx| -> AnyView { cx.new(|cx| Panels::new(window, cx)).into() },
        },
        Story {
            id: "menu.dropdown",
            section: "Menus",
            title: "Dropdown button and context menu",
            build: |_, cx| -> AnyView { cx.new(|_| DropdownDemo).into() },
        },
        Story {
            id: "menu.edges",
            section: "Menus",
            title: "Menus near the window's edges",
            build: |_, cx| -> AnyView { cx.new(|_| EdgesDemo).into() },
        },
        Story {
            id: "menu.tooltip",
            section: "Menus",
            title: "Shortcut tooltip",
            build: |_, cx| -> AnyView { cx.new(|_| TooltipDemo).into() },
        },
        Story {
            id: "menu.popover",
            section: "Menus",
            title: "Popover card",
            build: |_, cx| -> AnyView { cx.new(|_| PopoverDemo).into() },
        },
        Story {
            id: "menu.palette",
            section: "Menus",
            title: "Command palette",
            build: |window, cx| -> AnyView { cx.new(|cx| PaletteDemo::new(window, cx)).into() },
        },
    ]
}

/// A menu rendered inline as a static panel.
fn panel(menu: Menu, window: &mut Window, cx: &mut App) -> Entity<PopupMenu> {
    PopupMenu::build(window, cx, move |popup, window, cx| {
        menu.build(popup, window, cx)
    })
}

fn noop() -> impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) {
    |_, _, _| {}
}

fn branch_menu() -> Menu {
    Menu::new()
        .item(
            MenuItem::new("Checkout")
                .icon(Ph::GitBranch)
                .on_click(noop()),
        )
        .item(
            MenuItem::new("Merge into current…")
                .icon(Ph::GitMerge)
                .shortcut("Ctrl+M"),
        )
        .item(
            MenuItem::new("Fast-forward")
                .icon(Ph::ArrowDown)
                .disabled_because("Not behind"),
        )
        .item(MenuItem::new("Copy name").icon(Ph::Copy))
        .submenu_with_icon(
            Ph::Cloud,
            "Set upstream",
            Menu::new()
                .item(MenuItem::new("origin/main").checked(true))
                .item(MenuItem::new("origin/develop"))
                .item(MenuItem::new("upstream/main")),
        )
        .separator()
        .item(MenuItem::danger("Delete…").icon(Ph::Trash))
}

/// A branch picker's menu: many items scroll inside the maximum height, and a nested menu
/// (itself a kit `Menu`) opens from the last entry.
fn long_menu() -> Menu {
    Menu::new()
        .min_width(width::MENU)
        .max_height(rems(10.))
        .scrollable(true)
        .section("Switch branch")
        .items((1..=24).map(|n| MenuItem::new(format!("feature/topic-{n}")).checked(n == 3)))
        .separator()
        .submenu_with_icon(
            Ph::GitMerge,
            "Git Flow",
            Menu::new()
                .item(MenuItem::new("Start feature…"))
                .item(MenuItem::new("Start release…"))
                .submenu("More", Menu::new().item(MenuItem::new("Settings…"))),
        )
}

struct Panels {
    all: Entity<PopupMenu>,
    plain: Entity<PopupMenu>,
    checks: Entity<PopupMenu>,
    sections: Entity<PopupMenu>,
    disabled: Entity<PopupMenu>,
    scrolling: Entity<PopupMenu>,
}

impl Panels {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            all: panel(branch_menu(), window, cx),
            plain: panel(
                Menu::new()
                    .item(MenuItem::new("Open in File Explorer"))
                    .item(MenuItem::new("Open in terminal"))
                    .separator()
                    .item(MenuItem::new("Repository settings…")),
                window,
                cx,
            ),
            checks: panel(
                Menu::new()
                    .radio_group(["Name", "Last opened", "Path"], 1, |_, _, _| {})
                    .separator()
                    .item(MenuItem::new("Show hidden").checked(true))
                    .item(MenuItem::new("Group by folder")),
                window,
                cx,
            ),
            sections: panel(
                Menu::new()
                    .section("Pull options")
                    .item(MenuItem::new("Fast-forward only").checked(true))
                    .item(MenuItem::new("Rebase"))
                    .section("Stash")
                    .item(MenuItem::new("Stash changes").icon_less_shortcut()),
                window,
                cx,
            ),
            scrolling: panel(long_menu(), window, cx),
            disabled: panel(
                Menu::new()
                    .item(MenuItem::new("Push").icon(Ph::ArrowUp).disabled(true))
                    .item(
                        MenuItem::new("Pull")
                            .icon(Ph::ArrowDown)
                            .disabled_because("No upstream"),
                    )
                    .item(
                        MenuItem::danger("Reset hard…")
                            .icon(Ph::Trash)
                            .disabled_because("Detached HEAD"),
                    )
                    .item(MenuItem::danger("Discard all").icon(Ph::Trash)),
                window,
                cx,
            ),
        }
    }
}

trait ShortcutOnly {
    fn icon_less_shortcut(self) -> Self;
}

impl ShortcutOnly for MenuItem {
    fn icon_less_shortcut(self) -> Self {
        self.shortcut("Ctrl+Shift+S")
    }
}

impl Render for Panels {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cell = |panel: &Entity<PopupMenu>| div().w(zoomed(280., cx)).child(panel.clone());
        specimen(
            "Menu items",
            "Menu builds a PopupMenu: icons, shortcut hints, checks, submenus, sections, danger and disabled items. A menu gives every item an icon or none.",
            variants()
                .columns(2)
                .variant("Icons, shortcut, reason, submenu, danger", cell(&self.all))
                .variant("No icons", cell(&self.plain))
                .variant("Radio group and toggles", cell(&self.checks))
                .variant("Sections and shortcuts", cell(&self.sections))
                .variant("Disabled and danger", cell(&self.disabled))
                .variant(
                    "Scrollable with a maximum height and a nested menu",
                    cell(&self.scrolling),
                ),
        )
    }
}

/// Dropdowns and a popover in the four corners of the story: each opens next to its trigger,
/// below it when there is room and above it when not, never over it.
struct EdgesDemo;

impl Render for EdgesDemo {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let options = || {
            Menu::new()
                .item(MenuItem::new("Three options"))
                .item(MenuItem::new("Rephrase mine"))
                .item(MenuItem::new("What was sent"))
                .item(MenuItem::new("AI settings...").icon(Ph::Gear))
        };
        let corner = |id: &'static str| DropdownButton::new(id, options()).label("Write");
        // The story sits in a scrolled page, where `size_full` has no height: reach down to
        // the window's bottom edge so the lower buttons are where a menu has no room below.
        div()
            .relative()
            .w_full()
            .h(window.viewport_size().height - px(150.))
            .child(div().absolute().top_0().left_0().child(corner("edge-tl")))
            .child(
                div().absolute().top_0().right_0().child(
                    DropdownButton::new("edge-tr", options())
                        .icon(Ph::DotsThree)
                        .tooltip("More")
                        .caret(false)
                        .anchor(Anchor::TopRight)
                        .kind(ButtonKind::Ghost)
                        .small(),
                ),
            )
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .child(corner("edge-bl")),
            )
            .child(
                div().absolute().bottom_0().right_0().child(
                    DropdownButton::new("edge-br", options())
                        .icon(Ph::CaretDown)
                        .tooltip("Write options")
                        .caret(false)
                        .kind(ButtonKind::Outline)
                        .small(),
                ),
            )
    }
}

struct DropdownDemo;

impl Render for DropdownDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (border, radius) = (theme.border, theme.radius);
        let options = || {
            Menu::new()
                .section("Pull options")
                .radio_group(["Merge", "Rebase", "Fast-forward only"], 0, |_, _, _| {})
                .separator()
                .item(MenuItem::new("Stash changes").icon(Ph::Tag))
        };
        specimen(
            "Dropdown button",
            "A button with a caret that opens a Menu; right-click the area at the bottom for a context menu.",
            v_flex()
                .gap_4()
                .child(
                    variants()
                        .variant(
                            "Outline, label",
                            DropdownButton::new("dd-outline", options()).label("Pull"),
                        )
                        .variant(
                            "Ghost, small, icon and label",
                            DropdownButton::new("dd-ghost", options())
                                .label("Sync")
                                .icon(Ph::ArrowsClockwise)
                                .kind(ButtonKind::Ghost)
                                .small(),
                        )
                        .variant(
                            "Icon only, extra small, no caret",
                            DropdownButton::new("dd-icon", options())
                                .icon(Ph::ClockCounterClockwise)
                                .tooltip("Recent messages")
                                .kind(ButtonKind::Ghost)
                                .xsmall(),
                        )
                        .variant(
                            "No caret, right anchored",
                            DropdownButton::new("dd-more", options())
                                .icon(Ph::DotsThree)
                                .tooltip("More")
                                .caret(false)
                                .anchor(Anchor::TopRight)
                                .kind(ButtonKind::Ghost)
                                .small(),
                        )
                        .variant(
                            "Primary",
                            DropdownButton::new("dd-primary", options())
                                .label("Commit")
                                .kind(ButtonKind::Primary),
                        )
                        .variant(
                            "Disabled",
                            DropdownButton::new("dd-disabled", options())
                                .label("Pull")
                                .disabled(true),
                        )
                        .variant(
                            "Full width (a select)",
                            div().w(zoomed(240., cx)).child(
                                DropdownButton::new(
                                    "dd-full",
                                    Menu::new().radio_group(
                                        ["origin/main", "origin/develop"],
                                        0,
                                        |_, _, _| {},
                                    ),
                                )
                                .label("origin/main")
                                .full_width(),
                            ),
                        ),
                )
                .child(
                    div()
                        .id("context-area")
                        .h(zoomed(96., cx))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(radius)
                        .border_1()
                        .border_dashed()
                        .border_color(border)
                        .child("Right-click here")
                        .context_menu(|popup, window, cx| branch_menu().build(popup, window, cx)),
                ),
        )
    }
}

struct TooltipDemo;

impl Render for TooltipDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hover = |id: &'static str, label: &'static str, tip: fn(&mut App) -> AnyView| {
            div()
                .id(id)
                .px_2()
                .py_1()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().border)
                .child(label)
                .tooltip(move |_, cx| tip(cx))
        };
        specimen(
            "Shortcut tooltip",
            "The kit's one tooltip: Tip::new(label).kbd(shortcut), or .action(&Action, context) to show the binding the app has. Buttons keep .tooltip(text); IconButton already sets it.",
            v_flex()
                .gap_4()
                .child(
                    variants()
                        .variant("Label only", Tip::new("Fetch all remotes"))
                        .variant("With shortcut", Tip::new("Toggle sidebar").kbd("Ctrl+B"))
                        .variant(
                            "Several keys",
                            Tip::new("Generate message").kbd("Ctrl+Shift+M"),
                        )
                        .variant(
                            "Long label",
                            Tip::new(
                                "Open the selected repository in a new tab next to the current one",
                            )
                            .kbd("Ctrl+Enter"),
                        ),
                )
                .child(
                    h_flex()
                        .gap_3()
                        .child(hover("tip-a", "Hover: label", |cx| {
                            Tip::new("Fetch all remotes").view(cx)
                        }))
                        .child(hover("tip-b", "Hover: shortcut", |cx| {
                            Tip::new("Command palette").kbd("Ctrl+K").view(cx)
                        }))
                        .child(IconButton::new(
                            "tip-icon",
                            Ph::SidebarSimple,
                            "Toggle sidebar",
                        )),
                ),
        )
    }
}

struct PopoverDemo;

impl Render for PopoverDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (border, popover_bg, radius) = (theme.border, theme.popover, theme.radius_lg);
        let frame = move |card: PopoverCard| {
            div()
                .rounded(radius)
                .border_1()
                .border_color(border)
                .bg(popover_bg)
                .shadow_md()
                .child(card)
        };
        let confirm = || {
            PopoverCard::new("Discard changes?")
                .description("3 files will go back to their last commit.")
                .action(ActionButton::outline("pc-cancel", "Cancel").small())
                .action(ActionButton::danger("pc-discard", "Discard").small())
        };
        let commit = || {
            PopoverCard::commit(
                "Keep the size of History's and Local Changes' splits",
                "Ada Lovelace",
                "Dec 11, 14:25",
                "2503839a1f0c",
            )
        };
        specimen(
            "Popover card",
            "Title, optional description, body and actions; popover() hangs it from a trigger. commit() is the hover card of a commit.",
            v_flex()
                .gap_4()
                .child(
                    variants()
                        .variant(
                            "Title and body",
                            frame(PopoverCard::new("Fetch automatically").child(
                                "Tenon fetches every few minutes while a repository is open.",
                            )),
                        )
                        .variant("With actions", frame(confirm()))
                        .variant("Commit hover card", frame(commit())),
                )
                .child(
                    h_flex()
                        .gap_3()
                        .child(popover(
                            "pc-open",
                            Button::new("pc-trigger")
                                .outline()
                                .small()
                                .label("Open card"),
                            Anchor::TopLeft,
                            move |_, _| confirm(),
                        ))
                        .child(popover(
                            "pc-commit-open",
                            Button::new("pc-commit-trigger")
                                .ghost()
                                .small()
                                .label("Commit card"),
                            Anchor::TopLeft,
                            move |_, _| commit(),
                        )),
                ),
        )
    }
}

struct Item {
    icon: Ph,
    logo: bool,
    title: &'static str,
    detail: Option<&'static str>,
    shortcut: Option<&'static str>,
    long: bool,
}

const fn item(icon: Ph, title: &'static str) -> Item {
    Item {
        icon,
        logo: false,
        title,
        detail: None,
        shortcut: None,
        long: false,
    }
}

const ACTIONS: &[Item] = &[
    Item {
        shortcut: Some("Ctrl+Shift+F"),
        ..item(Ph::ArrowLineDown, "Fetch")
    },
    Item {
        shortcut: Some("Ctrl+Shift+L"),
        ..item(Ph::ArrowDown, "Pull")
    },
    Item {
        shortcut: Some("Ctrl+Shift+P"),
        ..item(Ph::ArrowUp, "Push")
    },
    Item {
        shortcut: Some("Ctrl+,"),
        ..item(Ph::Gear, "Preferences")
    },
    item(Ph::Plus, "Clone repository…"),
];

const GO_TO: &[Item] = &[
    Item {
        logo: true,
        detail: Some("/home/dev/src"),
        ..item(Ph::FaLinux, "tenon")
    },
    Item {
        logo: true,
        detail: Some("C:\\Users\\dev\\src"),
        ..item(Ph::WindowsLogo, "ripgrep")
    },
    Item {
        detail: Some("origin"),
        ..item(Ph::GitBranch, "feature/palette")
    },
    Item {
        long: true,
        detail: Some("2503839"),
        ..item(
            Ph::GitCommit,
            "Keep the size of History's and Local Changes' splits when the window is resized",
        )
    },
];

struct PaletteDemo {
    input: Entity<InputState>,
    selected: usize,
    _subscription: Subscription,
}

impl PaletteDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Type a command or a repository"));
        let _subscription = cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.selected = 0;
                cx.notify();
            }
        });
        Self {
            input,
            selected: 0,
            _subscription,
        }
    }
}

impl Render for PaletteDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.input.read(cx).value().to_string();
        let entity = cx.entity();
        let mut index = 0;
        let mut section = |label: &'static str, items: &[Item], prefix: &str| {
            let mut section = PaletteSection::new(label);
            for it in items {
                let ranges = subsequence_ranges(it.title, &query);
                if !query.trim().is_empty() && ranges.is_empty() {
                    continue;
                }
                let mut row =
                    PaletteRow::new(SharedString::from(format!("{prefix}-{index}")), it.title)
                        .highlights(ranges)
                        .long_title(it.long)
                        .selected(index == self.selected);
                row = if it.logo {
                    row.logo(it.icon)
                } else {
                    row.icon(it.icon)
                };
                if let Some(detail) = it.detail {
                    row = row.detail(detail);
                }
                if let Some(shortcut) = it.shortcut {
                    row = row.shortcut(shortcut);
                }
                let (entity, at) = (entity.clone(), index);
                row = row.on_click(move |_, _, cx| {
                    entity.update(cx, |this, cx| {
                        this.selected = at;
                        cx.notify();
                    })
                });
                section = section.row(row);
                index += 1;
            }
            section
        };
        let actions = section("Actions", ACTIONS, "a");
        let go_to = section("Go to", GO_TO, "g");
        let at_rest = query.trim().is_empty();
        let mut frame =
            PaletteFrame::new(Input::new(&self.input).appearance(false).cleanable(false))
                .section(actions)
                .section(go_to)
                .empty("No matches");
        if at_rest {
            frame =
                frame.hint_line("Prefixes: > commands, b: branches, # commits, @ authors, / files");
        }
        let frame = frame
            .hint("Up and Down to move")
            .hint("Enter to run")
            .hint("Esc to close");
        specimen(
            "Command palette",
            "PaletteFrame with sections of PaletteRow: commands with shortcuts, repositories with the environment's logo and parent folder, a branch, a long commit subject; below, the branch picker's narrow frame with marks at the end of its rows and a footer row that stays in place. Type to filter (matched letters are marked); click a row to select it.",
            v_flex().gap_6().child(frame).child(
                v_flex()
                    .gap_2()
                    .child(
                        PaletteFrame::new(div().text_sm().child("zzz"))
                            .width(rems(24.))
                            .empty("No matches")
                            .hint("Esc to close"),
                    )
                    .child(
                        PaletteFrame::new(div().text_sm().child("Find or create a branch"))
                            .width(rems(24.))
                            .section(
                                PaletteSection::new("Recent")
                                    .row(
                                        PaletteRow::new("pb-main", "main")
                                            .icon(Ph::Check)
                                            .trailing(SyncChip::ahead(1))
                                            .selected(true),
                                    )
                                    .row(
                                        PaletteRow::new("pb-login", "feature/login")
                                            .icon(Ph::GitBranch)
                                            .trailing(SyncChip::ahead(2))
                                            .trailing(SyncChip::behind(3)),
                                    ),
                            )
                            .footer(
                                PaletteRow::new("pb-new", "New branch…")
                                    .icon(Ph::Plus)
                                    .shortcut("Ctrl+Shift+B"),
                            ),
                    ),
            ),
        )
    }
}

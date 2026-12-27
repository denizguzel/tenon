//! Stories of the `chrome` area.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, AnyView, App, AppContext as _, Context, ElementId, IntoElement, ParentElement as _,
    Render, ScrollHandle, SharedString, Styled as _, Window, div, prelude::FluentBuilder as _,
    rems,
};
use tenon_kit::chrome::{
    DevBadge, DevStripe, DropOverlay, DropdownTrigger, IconRail, MenuBar, RailItem, RailLayout,
    SplitButton, StatusBar, StatusItem, Tab, TabGroupChip, TabMarker, TabStatus, TabStrip,
    TaskList, TaskPill, TaskRow, TitleBar, Toolbar, ToolbarButton, ToolbarGroup, ToolbarSeparator,
    UpdateBadge, UpdateStage, ZoomIndicator,
};
use tenon_kit::controls::IconButton;
use tenon_kit::feedback::EmptyState;
use tenon_kit::foundations::Tone;
use tenon_kit::foundations::tokens::{height, width};
use tenon_kit::icons::{LOCAL_LOGO, Ph};
use tenon_kit::menu::{Menu, MenuItem};

use super::{Story, specimen, stateless, variants};

pub(crate) fn stories() -> Vec<Story> {
    vec![
        Story {
            id: "chrome.title-bar",
            section: "Chrome",
            title: "Title bar and menu bar",
            build: |_, cx| stateless(title_bar, cx),
        },
        Story {
            id: "chrome.toolbar",
            section: "Chrome",
            title: "Toolbar",
            build: |_, cx| stateless(toolbar, cx),
        },
        Story {
            id: "chrome.tabs",
            section: "Chrome",
            title: "Tab strip",
            build: |_, cx| stateless(tabs, cx),
        },
        Story {
            id: "chrome.status-bar",
            section: "Chrome",
            title: "Status bar",
            build: |_, cx| -> AnyView { cx.new(|_| StatusDemo { pulse: 1 }).into() },
        },
        Story {
            id: "chrome.task-pill",
            section: "Chrome",
            title: "Task pill",
            build: |_, cx| -> AnyView { cx.new(|_| TaskDemo { open: true }).into() },
        },
        Story {
            id: "chrome.icon-rail",
            section: "Chrome",
            title: "Icon rail",
            build: |_, cx| stateless(icon_rail, cx),
        },
        Story {
            id: "chrome.shell",
            section: "Chrome",
            title: "Update, dev and drop pieces",
            build: |_, cx| stateless(shell, cx),
        },
        Story {
            id: "chrome.window",
            section: "Chrome",
            title: "Window frame",
            build: |_, cx| -> AnyView { cx.new(|_| WindowDemo { tab: 1, view: 0 }).into() },
        },
    ]
}

fn menu_bar(open: Option<usize>) -> MenuBar {
    ["File", "View", "Repository", "Window", "Help"]
        .into_iter()
        .fold(MenuBar::new("menus"), |bar, name| bar.menu(name))
        .open(open)
}

fn framed(content: impl gpui_kit::IntoElement) -> impl gpui_kit::IntoElement {
    v_flex().w_full().child(content)
}

fn title_bar(_: &mut Window, _: &mut App) -> AnyElement {
    v_flex()
        .w_full()
        .child(specimen(
            "Title bar",
            "Menu bar at the start, the name centered, badges and buttons at the end. Shown in \
             preview mode: plain content with caption glyphs; the app's bar is gpui-kit's, with \
             the system window buttons and the drag area.",
            framed(
                TitleBar::new("tb-1")
                    .preview(true)
                    .title("Tenon")
                    .leading(menu_bar(None))
                    .trailing(UpdateBadge::new("tb-update", "Update").tooltip("Version 1.2 is out"))
                    .trailing(IconButton::new("tb-theme", Ph::Moon, "Theme").small())
                    .trailing(IconButton::new("tb-prefs", Ph::Gear, "Preferences").small()),
            ),
        ))
        .child(specimen(
            "Menu bar states",
            "The open menu is drawn pressed; hovering another button moves the open menu to it.",
            variants()
                .variant(
                    "Closed",
                    h_flex().h(rems(2.25)).child(
                        MenuBar::new("mb-closed")
                            .menu("File")
                            .menu("View")
                            .menu("Help"),
                    ),
                )
                .variant(
                    "View open",
                    h_flex().h(rems(2.25)).child(
                        MenuBar::new("mb-open")
                            .menu("File")
                            .menu("View")
                            .menu("Help")
                            .open(1),
                    ),
                ),
        ))
        .child(specimen(
            "Without window buttons, with a long title",
            "",
            framed(
                TitleBar::new("tb-2")
                    .preview(true)
                    .window_controls(false)
                    .title("Tenon dev · feature/a-very-long-branch-name")
                    .leading(menu_bar(Some(0))),
            ),
        ))
        .into_any_element()
}

fn sample_menu() -> Menu {
    Menu::new()
        .item(MenuItem::new("Fetch"))
        .item(MenuItem::new("Pull"))
        .item(MenuItem::new("Push"))
}

/// The branch picker's menu: a scrollable list under a maximum height, with a nested menu.
fn branch_picker_menu() -> Menu {
    Menu::new()
        .min_width(width::MENU)
        .max_width(width::POPOVER_WIDE)
        .max_height(height::MENU_MAX)
        .scrollable(true)
        .section("Switch")
        .items((1..=30).map(|n| MenuItem::new(format!("feature/topic-{n}")).checked(n == 1)))
        .separator()
        .item(MenuItem::new("New branch…"))
        .submenu(
            "Git Flow",
            Menu::new()
                .item(MenuItem::new("Start feature…"))
                .item(MenuItem::new("Start release…")),
        )
}

fn toolbar(_: &mut Window, _: &mut App) -> AnyElement {
    v_flex()
        .w_full()
        .child(specimen(
            "Header toolbar",
            "Branch picker at the start; a split Sync button, a checkpoint button and a framed \
             Open in group at the end.",
            framed(
                Toolbar::new("tool-1")
                    .start(
                        IconButton::new("t-sidebar", Ph::SidebarSimple, "Hide sidebar")
                            .small()
                            .selected(true),
                    )
                    .start(
                        DropdownTrigger::new("t-branch", "feature/a-long-branch-name-that-is-cut")
                            .icon(Ph::GitBranch)
                            .emphasized(true)
                            .menu(branch_picker_menu()),
                    )
                    .end(
                        SplitButton::new("t-sync", "Push", "Sync options")
                            .icon(Ph::ArrowLineUp)
                            .count(3)
                            .menu(sample_menu()),
                    )
                    .end(ToolbarSeparator)
                    .end(
                        DropdownTrigger::new("t-check", "Checkpoint")
                            .icon(Ph::Flag)
                            .icon_tone(Tone::Accent)
                            .count(4)
                            .menu(sample_menu()),
                    )
                    .end(
                        ToolbarGroup::new().framed(true).child(
                            DropdownTrigger::new("t-open", "Open in")
                                .icon(Ph::AppWindow)
                                .menu(sample_menu()),
                        ),
                    ),
            ),
        ))
        .child(specimen(
            "Toolbar buttons",
            "Labeled icon button: plain, with a count, selected, busy (a click can cancel) and \
             disabled.",
            variants()
                .variant(
                    "Plain",
                    ToolbarButton::new("b-fetch", "Fetch").icon(Ph::ArrowsClockwise),
                )
                .variant(
                    "Count",
                    ToolbarButton::new("b-pull", "Pull")
                        .icon(Ph::ArrowLineDown)
                        .count(2),
                )
                .variant(
                    "Big count",
                    ToolbarButton::new("b-big", "Push")
                        .icon(Ph::ArrowLineUp)
                        .count(1500),
                )
                .variant(
                    "Selected",
                    ToolbarButton::new("b-sel", "Details")
                        .icon(Ph::SidebarSimple)
                        .selected(true),
                )
                .variant(
                    "Busy",
                    ToolbarButton::new("b-busy", "Fetching")
                        .icon(Ph::ArrowsClockwise)
                        .busy(true),
                )
                .variant(
                    "Disabled",
                    ToolbarButton::new("b-dis", "Push")
                        .icon(Ph::ArrowLineUp)
                        .disabled(true),
                ),
        ))
        .child(specimen(
            "Split and dropdown buttons",
            "The split button's main part acts, its caret lists more. Dropdown triggers: label, \
             icon only, with a count, disabled.",
            variants()
                .variant(
                    "Split",
                    SplitButton::new("s-1", "Fetch", "Sync options")
                        .icon(Ph::ArrowsClockwise)
                        .menu(sample_menu()),
                )
                .variant(
                    "Split, busy",
                    SplitButton::new("s-2", "Pulling", "Sync options")
                        .icon(Ph::ArrowLineDown)
                        .busy(true)
                        .menu(sample_menu()),
                )
                .variant(
                    "Split, disabled",
                    SplitButton::new("s-3", "Push", "Sync options")
                        .icon(Ph::ArrowLineUp)
                        .disabled(true),
                )
                .variant(
                    "Dropdown",
                    DropdownTrigger::new("d-1", "Open in")
                        .icon(Ph::AppWindow)
                        .menu(sample_menu()),
                )
                .variant(
                    "Icon only",
                    DropdownTrigger::icon_only("d-2", Ph::DotsThree, "More").menu(sample_menu()),
                )
                .variant(
                    "Disabled",
                    DropdownTrigger::new("d-3", "Open in")
                        .icon(Ph::AppWindow)
                        .disabled(true),
                ),
        ))
        .into_any_element()
}

fn sample_tab(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Tab {
    Tab::new(id, title)
        .icon(LOCAL_LOGO)
        .tooltip("C:\\work\\project")
        .on_close("Close tab", |_, _, _| {})
        .on_click(|_, _, _| {})
}

fn tabs(_: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme();
    let (red, blue, green) = (theme.red, theme.blue, theme.green);
    v_flex()
        .w_full()
        .child(specimen(
            "Tab states",
            "Selected, hover shows the close button, changes dot, attention dot, loading, failed, \
             a suffix for same-titled tabs, a repository color, a pinned badge.",
            h_flex().w_full().child(
                TabStrip::new("ts-states")
                    .child(sample_tab("a", "tenon").selected(true))
                    .child(sample_tab("b", "tenon").suffix("work"))
                    .child(sample_tab("c", "changes").marker(TabMarker::Changes))
                    .child(
                        sample_tab("c2", "selected dirty")
                            .marker(TabMarker::Changes)
                            .selected(true),
                    )
                    .child(sample_tab("d", "attention").marker(TabMarker::Attention))
                    .child(sample_tab("e", "opening").status(TabStatus::Loading))
                    .child(sample_tab("f", "missing").status(TabStatus::Failed))
                    .child(sample_tab("g0", "main › feature").accessible_label("feature"))
                    .child(sample_tab("g", "red label").color(red))
                    .child(sample_tab("h", "blue selected").color(blue).selected(true))
                    .child(
                        Tab::new("p", "pinned")
                            .badge(
                                div()
                                    .size_5()
                                    .rounded_md()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(theme.muted)
                                    .text_xs()
                                    .child("PN"),
                            )
                            .marker(TabMarker::Changes),
                    )
                    .new_tab("New tab", |_, _, _| {}),
            ),
        ))
        .child(specimen(
            "Groups",
            "A chip in the group's color, its tabs underlined; collapsed it shows the count.",
            v_flex()
                .gap_3()
                .child(
                    TabStrip::new("ts-groups")
                        .child(
                            TabGroupChip::new("g1", "Work")
                                .color(green)
                                .tooltip("Collapse group"),
                        )
                        .child(sample_tab("g-a", "api").group(green).selected(true))
                        .child(sample_tab("g-b", "web").group(green))
                        .child(TabGroupChip::new("g2", "Home").tooltip("Collapse group"))
                        .child(sample_tab("g-c", "notes").group(None))
                        .child(sample_tab("g-d", "loose"))
                        .new_tab("New tab", |_, _, _| {}),
                )
                .child(
                    TabStrip::new("ts-edge")
                        .child(
                            TabGroupChip::new("g4", "Drop target")
                                .color(blue)
                                .tooltip("Collapse group")
                                // The strip in front of the chip is the app's drop target
                                // (drag_over, on_drop): the hook gets it to add them.
                                .edge(|spacer| spacer),
                        )
                        .child(sample_tab("g-f", "api").group(blue).selected(true))
                        .new_tab("New tab", |_, _, _| {}),
                )
                .child(
                    TabStrip::new("ts-collapsed")
                        .child(
                            TabGroupChip::new("g3", "Work")
                                .color(red)
                                .collapsed(true)
                                .count(3)
                                .tooltip("Expand group"),
                        )
                        .child(sample_tab("g-e", "loose").selected(true))
                        .new_tab("New tab", |_, _, _| {}),
                ),
        ))
        .child(specimen(
            "Overflow",
            "In a 28rem window the tabs scroll sideways and an All tabs menu appears.",
            v_flex().w(rems(28.)).child(
                (0..9).fold(
                    TabStrip::new("ts-overflow")
                        .scroll_handle(ScrollHandle::new())
                        .overflow_menu("All tabs", sample_menu())
                        .new_tab("New tab", |_, _, _| {}),
                    |strip, ix| {
                        strip.child(
                            sample_tab(format!("o-{ix}"), format!("repository {ix}"))
                                .selected(ix == 0),
                        )
                    },
                ),
            ),
        ))
        .into_any_element()
}

struct StatusDemo {
    pulse: u64,
}

impl Render for StatusDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let pulse = self.pulse;
        v_flex()
            .w_full()
            .child(specimen(
                "Healthy repository",
                "Place and location, the live dot (click Pulse for a change), branch, what waits \
                 to be pushed and pulled, a running operation, last fetch at the end.",
                v_flex().gap_3().child(
                    StatusBar::new("sb-1")
                        .start(StatusItem::new("sb-loc", "Ubuntu").icon(Ph::FaLinux))
                        .start(
                            StatusItem::live("sb-live", "Live", pulse)
                                .tooltip("Watching for changes"),
                        )
                        .start(
                            StatusItem::new("sb-branch", "master")
                                .icon(Ph::GitBranch)
                                .tone(Tone::Neutral),
                        )
                        .start(
                            StatusItem::new("sb-ahead", "3 to push")
                                .icon(Ph::ArrowUp)
                                .tone(Tone::Success)
                                .tooltip("Push")
                                .on_click(|_, _, _| {}),
                        )
                        .start(
                            StatusItem::new("sb-behind", "2 to pull")
                                .icon(Ph::ArrowDown)
                                .tone(Tone::Warning)
                                .tooltip("Pull")
                                .on_click(|_, _, _| {}),
                        )
                        .start(StatusItem::new("sb-changes", "5 changes"))
                        .end(StatusItem::new("sb-op", "Fetching origin").busy())
                        .end(StatusItem::new("sb-fetch", "Last fetch: 3 minutes ago")),
                ),
            ))
            .child(specimen(
                "Degraded",
                "A repository that cannot be watched says so in the bar, with Retry and details \
                 on click; an error in the danger tone.",
                v_flex()
                    .gap_3()
                    .child(
                        StatusBar::new("sb-2")
                            .start(StatusItem::new("sb2-loc", "C:\\work\\project").icon(LOCAL_LOGO))
                            .start(
                                StatusItem::new("sb2-warn", "Not watching: too many files")
                                    .icon(Ph::Warning)
                                    .tone(Tone::Warning)
                                    .tooltip("Show details")
                                    .on_click(|_, _, _| {})
                                    .retry("Try again", |_, _, _| {}),
                            )
                            .end(StatusItem::new("sb2-fetch", "Never fetched")),
                    )
                    .child(
                        StatusBar::new("sb-3").start(
                            StatusItem::new("sb3-err", "Could not read the repository")
                                .icon(Ph::Warning)
                                .tone(Tone::Danger)
                                .retry("Try again", |_, _, _| {}),
                        ),
                    ),
            ))
            .child(specimen(
                "Start page",
                "Without a repository the bar counts the ones it knows.",
                StatusBar::new("sb-4").start(StatusItem::new("sb4-count", "12 repositories")),
            ))
            .child(
                tenon_kit::controls::ActionButton::new("pulse", "Pulse the live dot").on_click(
                    move |_, _, cx| {
                        entity.update(cx, |this, cx| {
                            this.pulse += 1;
                            cx.notify();
                        })
                    },
                ),
            )
    }
}

fn sample_list() -> TaskList {
    TaskList::new("Running tasks", "Nothing is running")
        .row(
            TaskRow::new("task-1", "Cloning tenon")
                .icon(Ph::ArrowLineDown)
                .repo("tenon", Some(|_: &_, _: &mut Window, _: &mut App| {}))
                .detail("Receiving objects")
                .progress(34, "34%")
                .cancel("Cancel", |_, _, _| {}),
        )
        .row(
            TaskRow::new("task-2", "Fetching")
                .icon(Ph::ArrowsClockwise)
                .repo(
                    "a-repository-with-a-quite-long-name",
                    None::<fn(&_, &mut Window, &mut App)>,
                )
                .detail("Resolving deltas and a rather long line of git output")
                .cancel("Cancel", |_, _, _| {}),
        )
}

struct TaskDemo {
    open: bool,
}

impl Render for TaskDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        v_flex()
            .w_full()
            .child(specimen(
                "Pill",
                "A ring with the progress (spinning while unknown), the count and percent as the \
                 label; a check while the list is open and nothing runs.",
                variants()
                    .variant(
                        "Percent",
                        TaskPill::new("tp-1", "2 tasks · 34%").progress(34),
                    )
                    .variant("Unknown", TaskPill::new("tp-2", "Pushing"))
                    .variant("Idle", TaskPill::new("tp-3", "No tasks").idle(true)),
            ))
            .child(specimen(
                "Empty list",
                "",
                div()
                    .w(rems(24.))
                    .child(TaskList::new("Running tasks", "Nothing is running")),
            ))
            .child(specimen(
                "With its list",
                "Click the pill; each row has its repository (a link when it has a tab), a detail \
                 line, a progress bar and Cancel.",
                div().h(rems(15.)).flex().justify_end().child(
                    TaskPill::new("tp-open", "2 tasks · 34%")
                        .progress(34)
                        .tooltip("Running tasks")
                        .open(self.open)
                        .on_open_change(move |open, _, cx| {
                            entity.update(cx, |this, cx| {
                                this.open = open;
                                cx.notify();
                            })
                        })
                        .list(sample_list()),
                ),
            ))
    }
}

/// An element id made of a page-unique prefix and a name.
fn rid(id: &str, name: &str) -> gpui_kit::ElementId {
    gpui_kit::ElementId::Name(format!("{id}-{name}").into())
}

fn icon_rail(_: &mut Window, _: &mut App) -> AnyElement {
    let rail = |id: &'static str, selected: usize, count: usize, layout: RailLayout| {
        div()
            .h(rems(24.))
            .flex()
            .when(layout == RailLayout::List, |this| this.w(rems(14.)))
            .child(
                IconRail::new(id, "Views")
                    .layout(layout)
                    .view(
                        RailItem::new(rid(id, "changes"), Ph::GitDiff, "Changes")
                            .tooltip("Local changes (Ctrl+1)")
                            .count(count)
                            .selected(selected == 0),
                    )
                    .view(
                        RailItem::new(rid(id, "history"), Ph::ClockCounterClockwise, "History")
                            .selected(selected == 1),
                    )
                    .view(
                        RailItem::new(rid(id, "refs"), Ph::GitBranch, "References")
                            .selected(selected == 2),
                    )
                    .separator()
                    .action(RailItem::new(
                        rid(id, "worktrees"),
                        Ph::TreeStructure,
                        "Worktrees",
                    ))
                    .action(RailItem::new(
                        rid(id, "terminal"),
                        Ph::TerminalWindow,
                        "Terminal",
                    ))
                    .footer(
                        RailItem::new(rid(id, "prefs"), Ph::Gear, "Preferences")
                            .tooltip("Preferences")
                            .label_hidden(true),
                    ),
            )
    };
    specimen(
        "Rail",
        "Views are tabs, one selected; actions open something; the gear sits at the bottom with \
         its name in the tooltip. Counts cap at 999+ (the real one in a tooltip). Compact drops the labels (they are in \
         the tooltips) and marks the current view with an accent bar; List lays the same \
         entries out as rows for the top of a sidebar.",
        variants()
            .variant(
                "History, 12 changes",
                rail("r-1", 1, 12, RailLayout::Labeled),
            )
            .variant(
                "Changes selected, 1500 changes",
                rail("r-2", 0, 1500, RailLayout::Labeled),
            )
            .variant("No changes", rail("r-3", 2, 0, RailLayout::Labeled))
            .variant("Compact", rail("r-4", 1, 12, RailLayout::Compact))
            .variant(
                "Compact, changes selected",
                rail("r-5", 0, 412, RailLayout::Compact),
            )
            .variant(
                "Compact, 1500 changes (999+)",
                rail("r-7", 0, 1500, RailLayout::Compact),
            )
            .variant(
                "List (top of a sidebar)",
                rail("r-6", 1, 412, RailLayout::List),
            ),
    )
    .into_any_element()
}

fn shell(_: &mut Window, _: &mut App) -> AnyElement {
    v_flex()
        .w_full()
        .child(specimen(
            "Update badge",
            "A primary badge in the title bar: available, installing (spinner, no clicks) and \
             ready to restart.",
            variants()
                .variant(
                    "Available",
                    UpdateBadge::new("u-1", "Update").tooltip("Version 1.2 is available"),
                )
                .variant(
                    "Installing",
                    UpdateBadge::new("u-2", "Installing…").stage(UpdateStage::Installing),
                )
                .variant(
                    "Ready",
                    UpdateBadge::new("u-3", "Restart to update").stage(UpdateStage::Ready),
                ),
        ))
        .child(specimen(
            "Development build",
            "The outlined badge with the build's branch and commit, and the line along the \
             window's top edge (shown here inside a frame).",
            variants()
                .variant(
                    "Badge",
                    DevBadge::new("dev-1", "dev · master · 480193c*")
                        .tooltip("Built from master\nSettings: dev-config")
                        .menu(sample_menu()),
                )
                .variant(
                    "Stripe",
                    div().relative().w(rems(16.)).h(rems(3.)).child(DevStripe),
                ),
        ))
        .child(specimen(
            "Zoom indicator",
            "The zoom level; a click resets it.",
            variants()
                .variant("110%", ZoomIndicator::new("z-1", "110%", "Reset zoom"))
                .variant("67%", ZoomIndicator::new("z-2", "67%", "Reset zoom")),
        ))
        .child(specimen(
            "Drop overlay",
            "Over the window while a folder is dragged onto it.",
            div().relative().w_full().h(rems(18.)).child(
                DropOverlay::new("Drop a folder to open it")
                    .hint("Git repositories open in a new tab"),
            ),
        ))
        .into_any_element()
}

struct WindowDemo {
    tab: usize,
    view: usize,
}

const TABS: [(&str, &str, Option<&str>); 5] = [
    ("tenon", "Ubuntu", None),
    ("api", "Ubuntu", None),
    ("tenon", "C:", Some("work")),
    ("docs", "C:", None),
    ("scratch", "Ubuntu", None),
];

impl Render for WindowDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let (tab, view) = (self.tab, self.view);
        let strip = TABS.iter().enumerate().fold(
            TabStrip::new("w-tabs").new_tab("New tab", |_, _, _| {}),
            |strip, (ix, (title, place, suffix))| {
                let select = entity.clone();
                let mut item = Tab::new(format!("w-tab-{ix}"), *title)
                    .icon(if *place == "C:" {
                        LOCAL_LOGO
                    } else {
                        Ph::FaLinux
                    })
                    .tooltip(format!("{place}\\{title}"))
                    .selected(ix == tab)
                    .marker(if ix == 1 {
                        TabMarker::Changes
                    } else {
                        TabMarker::None
                    })
                    .on_close("Close tab", |_, _, _| {})
                    .on_click(move |_, _, cx| {
                        select.update(cx, |this, cx| {
                            this.tab = ix;
                            cx.notify();
                        })
                    });
                if let Some(suffix) = suffix {
                    item = item.suffix(*suffix);
                }
                strip.child(item)
            },
        );
        let views = [
            ("Changes", Ph::GitDiff),
            ("History", Ph::ClockCounterClockwise),
            ("References", Ph::GitBranch),
        ];
        let rail = views.iter().enumerate().fold(
            IconRail::new("w-rail", "Views"),
            |rail, (ix, (label, glyph))| {
                let select = entity.clone();
                rail.view(
                    RailItem::new(format!("w-rail-{ix}"), *glyph, *label)
                        .selected(ix == view)
                        .count(if ix == 0 { 7 } else { 0 })
                        .on_click(move |_, _, cx| {
                            select.update(cx, |this, cx| {
                                this.view = ix;
                                cx.notify();
                            })
                        }),
                )
            },
        );
        let rail = rail
            .separator()
            .action(RailItem::new("w-rail-wt", Ph::TreeStructure, "Worktrees"))
            .footer(RailItem::new("w-rail-prefs", Ph::Gear, "Preferences").label_hidden(true));
        let theme = cx.theme();
        v_flex()
            .relative()
            .w_full()
            .h(rems(36.))
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .overflow_hidden()
            .child(
                TitleBar::new("w-title")
                    .preview(true)
                    .title("Tenon")
                    .leading(menu_bar(None))
                    .trailing(TaskPill::new("w-tasks", "Pushing · 34%").progress(34))
                    .trailing(UpdateBadge::new("w-update", "Update"))
                    .trailing(IconButton::new("w-theme", Ph::Moon, "Theme").small())
                    .trailing(IconButton::new("w-prefs", Ph::Gear, "Preferences").small()),
            )
            .child(strip)
            .child(
                Toolbar::new("w-toolbar")
                    .start(
                        IconButton::new("w-sidebar", Ph::SidebarSimple, "Hide sidebar")
                            .small()
                            .selected(true),
                    )
                    .start(
                        DropdownTrigger::new("w-branch", "master")
                            .icon(Ph::GitBranch)
                            .emphasized(true)
                            .menu(sample_menu()),
                    )
                    .end(
                        SplitButton::new("w-sync", "Pull", "Sync options")
                            .icon(Ph::ArrowLineDown)
                            .count(2)
                            .menu(sample_menu()),
                    )
                    .end(ToolbarSeparator)
                    .end(
                        ToolbarGroup::new().framed(true).child(
                            DropdownTrigger::new("w-open", "Open in")
                                .icon(Ph::AppWindow)
                                .menu(sample_menu()),
                        ),
                    ),
            )
            .child(
                h_flex().flex_1().min_h_0().child(rail).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .child(EmptyState::new("w-empty", "Nothing to show").icon(Ph::GitDiff)),
                ),
            )
            .child(
                StatusBar::new("w-status")
                    .start(StatusItem::new("w-loc", "Ubuntu").icon(Ph::FaLinux))
                    .start(StatusItem::live("w-live", "Live", 1))
                    .start(
                        StatusItem::new("w-branch-s", "master")
                            .icon(Ph::GitBranch)
                            .tone(Tone::Neutral),
                    )
                    .end(StatusItem::new("w-fetch", "Last fetch: 3 minutes ago")),
            )
    }
}

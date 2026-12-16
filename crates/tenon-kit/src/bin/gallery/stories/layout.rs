//! Stories of `tenon_kit::layout`.

use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _,
    Render, Styled as _, Window, div, px, rems,
};
use tenon_kit::controls::{ActionButton, IconButton, Link};
use tenon_kit::foundations::focus_ring;
use tenon_kit::foundations::tokens::{Tint, height};
use tenon_kit::foundations::{Badge, CountKind, CountPill, Tone};
use tenon_kit::git::SyncChip;
use tenon_kit::icons::Ph;
use tenon_kit::layout::{
    ActionCard, ActionRow, Card, Hero, KeyValueGrid, Page, Pane, Section, SectionHeader, Split,
    SplitSize, StatTile, TileStrip, Welcome, WelcomeStep,
};
use tenon_kit::list::{ListRow, PaneBar};

use super::{Story, specimen, stateless, variants};

pub(crate) fn stories() -> Vec<Story> {
    vec![
        Story {
            id: "layout.split",
            section: "Layout",
            title: "Split",
            build: |_, cx| -> AnyView { cx.new(|_| Splits::default()).into() },
        },
        Story {
            id: "layout.pane",
            section: "Layout",
            title: "Pane and scroll area",
            build: |_, cx| stateless(panes_story, cx),
        },
        Story {
            id: "layout.page",
            section: "Layout",
            title: "Page, sections and cards",
            build: |_, cx| stateless(pages, cx),
        },
        Story {
            id: "layout.hero",
            section: "Layout",
            title: "Hero",
            build: |_, cx| stateless(heroes, cx),
        },
        Story {
            id: "layout.stats",
            section: "Layout",
            title: "Stat tiles and strip",
            build: |_, cx| stateless(stats, cx),
        },
        Story {
            id: "layout.welcome",
            section: "Layout",
            title: "Welcome",
            build: |_, cx| stateless(welcome, cx),
        },
        Story {
            id: "layout.start",
            section: "Layout",
            title: "Start page (composition)",
            build: |_, cx| stateless(start, cx),
        },
        Story {
            id: "layout.panes",
            section: "Layout",
            title: "Three panes (composition)",
            build: |_, cx| -> AnyView { cx.new(|_| ThreePanes::default()).into() },
        },
        Story {
            id: "layout.worktrees",
            section: "Layout",
            title: "Worktree cards (composition)",
            build: |_, cx| stateless(worktrees, cx),
        },
    ]
}

/// A bordered frame of a fixed height for splits and panes.
fn frame(height: f32, content: impl IntoElement, cx: &App) -> impl IntoElement {
    div()
        .w_full()
        .h(px(height))
        .overflow_hidden()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .child(content)
}

/// A plain pane filled with a label.
fn block(label: &'static str, cx: &App) -> impl IntoElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(label)
}

fn describe(size: SplitSize) -> String {
    match size {
        SplitSize::Fraction(f) => format!("{:.0}%", f * 100.),
        SplitSize::Rems(r) => format!("{r:.1} rem"),
        SplitSize::Pixels(p) => format!("{p:.0} px"),
        SplitSize::Content => "content".into(),
    }
}

struct Splits {
    horizontal: SplitSize,
    vertical: SplitSize,
    pixels: SplitSize,
    content: SplitSize,
}

impl Default for Splits {
    fn default() -> Self {
        Self {
            horizontal: SplitSize::Rems(14.),
            vertical: SplitSize::Fraction(0.4),
            pixels: SplitSize::Pixels(220.),
            content: SplitSize::Content,
        }
    }
}

fn set(
    view: &Entity<Splits>,
    write: fn(&mut Splits, SplitSize),
) -> impl Fn(SplitSize, &mut Window, &mut App) + 'static {
    let view = view.clone();
    move |size, _, cx| {
        view.update(cx, |this, cx| {
            write(this, size);
            cx.notify();
        });
    }
}

impl Render for Splits {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let horizontal =
            Split::horizontal("story-split-h", block("Sidebar", cx), block("Content", cx))
                .size(self.horizontal)
                .default_size(SplitSize::Rems(14.))
                .min_first(8.)
                .max_first(28.)
                .label("Resize sidebar")
                .on_resize(set(&view, |this, size| this.horizontal = size));
        let vertical = Split::vertical("story-split-v", block("List", cx), block("Details", cx))
            .size(self.vertical)
            .default_size(SplitSize::Fraction(0.4))
            .snap_middle(true)
            .label("Resize details")
            .on_resize(set(&view, |this, size| this.vertical = size));
        let pixels = Split::horizontal("story-split-px", block("Files", cx), block("Diff", cx))
            .size(self.pixels)
            .default_size(SplitSize::Pixels(220.))
            .min_first(10.)
            .min_second(12.)
            .label("Resize files")
            .on_resize(set(&view, |this, size| this.pixels = size));
        let content = Split::vertical(
            "story-split-content",
            div()
                .p_2()
                .text_sm()
                .child("Only as tall as this content needs, until the divider is dragged."),
            block("Rest", cx),
        )
        .size(self.content)
        .label("Resize unstaged")
        .on_resize(set(&view, |this, size| this.content = size));
        v_flex()
            .w_full()
            .child(specimen(
                "Horizontal, size in rems",
                format!(
                    "The repository sidebar: {} (10 to 28 rem). Double click the divider to reset; hover and drag show its states.",
                    describe(self.horizontal)
                ),
                frame(180., horizontal, cx),
            ))
            .child(specimen(
                "Vertical, fraction",
                format!(
                    "History's list over its details: {}; snaps to the middle.",
                    describe(self.vertical)
                ),
                frame(220., vertical, cx),
            ))
            .child(specimen(
                "Horizontal, size in pixels",
                format!(
                    "Reported in pixels for the app to divide by the zoom: {}.",
                    describe(self.pixels)
                ),
                frame(160., pixels, cx),
            ))
            .child(specimen(
                "Vertical, content first",
                format!("Unstaged over Staged: {}.", describe(self.content)),
                frame(200., content, cx),
            ))
            .into_any_element()
    }
}

fn rows(count: usize, prefix: &'static str) -> Vec<AnyElement> {
    (0..count)
        .map(|ix| {
            ListRow::new((prefix, ix))
                .label(format!("Item {}", ix + 1))
                .icon(Ph::GitBranch)
                .into_any_element()
        })
        .collect()
}

fn panes_story(_: &mut Window, cx: &mut App) -> AnyElement {
    let with_all = Pane::new()
        .header(
            PaneBar::new()
                .title("Unstaged")
                .child(CountPill::new(3).kind(CountKind::Tab)),
        )
        .scrollable("story-pane-scroll")
        .children(rows(14, "pane-a"))
        .footer(div().p_2().text_xs().child("Footer: a status line"));
    let bare = Pane::new().child(block("Body only", cx));
    let header = Pane::new()
        .header(PaneBar::new().title("Staged"))
        .child(block("Empty", cx));
    specimen(
        "Pane",
        "Header, body and footer; the body scrolls with the scrollbar when asked.",
        variants()
            .columns(3)
            .variant("Header, scrolling body, footer", frame(240., with_all, cx))
            .variant("Body only", frame(240., bare, cx))
            .variant("Header and empty body", frame(240., header, cx)),
    )
    .into_any_element()
}

fn remotes_grid(cx: &App) -> impl IntoElement {
    KeyValueGrid::new().aligned().row(
        "Remotes",
        v_flex()
            .child(
                h_flex()
                    .gap_2()
                    .min_h(height::ROW)
                    .items_center()
                    .child(div().font_medium().child("origin"))
                    .child(
                        div()
                            .text_color(cx.theme().muted_foreground)
                            .child("git@example.com:team/app.git"),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .min_h(height::ROW)
                    .items_center()
                    .child(div().font_medium().child("backup"))
                    .child(
                        div()
                            .text_color(cx.theme().muted_foreground)
                            .child("git@mirror.example.com:team/app.git"),
                    ),
            ),
    )
}

fn pages(_: &mut Window, cx: &mut App) -> AnyElement {
    let sections = v_flex()
        .w_full()
        .gap_6()
        .child(
            SectionHeader::new("Branches")
                .icon(Ph::GitBranch)
                .count(12)
                .description("Local branches, newest first")
                .child(Link::new("story-hdr-all", "Show all").chevron()),
        )
        .child(
            Card::new()
                .title("Latest commits")
                .icon(Ph::GitCommit)
                .count(5)
                .child(div().p_3().text_sm().child("Card body: any rows.")),
        )
        .child(Card::new().child(div().p_3().text_sm().child("A card without a header.")))
        .child(
            Section::new()
                .header(SectionHeader::new("Section"))
                .child(div().text_sm().child("A section is a header over content.")),
        );
    let page = Page::new("story-page")
        .scroll(false)
        .child(SectionHeader::new("A page").description("Centered, at most 1100px wide"))
        .child(sections);
    let actions = v_flex()
        .w_full()
        .gap_3()
        .child(
            ActionRow::new()
                .child(ActionButton::ghost("story-act-back", "Back"))
                .child(ActionButton::primary("story-act-go", "Continue")),
        )
        .child(
            ActionRow::new()
                .leading(div().text_sm().child("2 files selected"))
                .child(ActionButton::outline("story-act-cancel", "Cancel"))
                .child(ActionButton::primary("story-act-ok", "Stage")),
        );
    let ring = |focused: bool| {
        focus_ring(
            div()
                .w(rems(10.))
                .h(rems(2.))
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().border),
            focused,
            cx,
        )
    };
    v_flex()
        .w_full()
        .child(specimen(
            "Page, SectionHeader, Section, Card",
            "A page centers its sections; the hero and strips of the Start page are children too.",
            frame(480., page, cx),
        ))
        .child(specimen(
            "ActionRow",
            "Buttons aligned right; with a leading element it sits at the start.",
            actions,
        ))
        .child(specimen(
            "KeyValueGrid",
            "A key column and values of any shape.",
            remotes_grid(cx),
        ))
        .child(specimen(
            "focus_ring",
            "A border in the theme's ring color for keyboard focus.",
            variants()
                .variant("Not focused", ring(false))
                .variant("Focused", ring(true)),
        ))
        .into_any_element()
}

fn heroes(_: &mut Window, _: &mut App) -> AnyElement {
    let actions = |prefix: &'static str| {
        (
            IconButton::new((prefix, 0usize), Ph::FolderOpen, "Show in file manager"),
            IconButton::new((prefix, 1usize), Ph::TerminalWindow, "Open terminal"),
        )
    };
    let (a, b) = actions("hero-a");
    let (c, d) = actions("hero-b");
    let narrow = Hero::new(
        Ph::BookBookmark,
        "a-repository-with-a-very-long-name-that-cuts-off",
    )
    .place(
        Ph::FaLinux,
        "/home/someone/projects/a-repository-with-a-very-long-name-that-cuts-off",
    )
    .child(c)
    .child(d);
    specimen(
        "Hero",
        "Tile, name with actions, and the path with the logo of where it lives.",
        variants()
            .columns(1)
            .variant(
                "Windows path",
                Hero::new(Ph::BookBookmark, "tenon")
                    .place(Ph::WindowsLogo, "C:\\Users\\someone\\projects\\tenon")
                    .child(a)
                    .child(b),
            )
            .variant("Without a path", Hero::new(Ph::BookBookmark, "scratch"))
            .variant("Long name, narrow", div().w(px(340.)).child(narrow)),
    )
    .into_any_element()
}

fn strip(cx: &App) -> TileStrip {
    let _ = cx;
    TileStrip::new()
        .tile(
            StatTile::new("tile-branch", "Branch", "feature/split")
                .chip(SyncChip::ahead(3))
                .chip(SyncChip::behind(12)),
        )
        .tile(StatTile::new("tile-uncommitted", "Uncommitted", "7"))
        .tile(StatTile::new("tile-commits", "Commits", "2,401"))
        .tile(
            StatTile::new("tile-first", "First commit", "3 years ago")
                .tooltip("12 Mar 2023, 09:14"),
        )
        .tile(StatTile::new("tile-last", "Last commit", "None").muted(true))
}

fn stats(_: &mut Window, cx: &mut App) -> AnyElement {
    v_flex()
        .w_full()
        .child(specimen(
            "TileStrip",
            "One bordered box, a hairline between tiles; chips, tooltip and muted values.",
            strip(cx),
        ))
        .child(specimen(
            "Clickable tiles",
            "A tile with a click gets a hover fill and the button role.",
            TileStrip::new()
                .tile(StatTile::new("tile-click-a", "Branches", "12").on_click(|_, _, _| {}))
                .tile(StatTile::new("tile-click-b", "Tags", "4").on_click(|_, _, _| {}))
                .tile(StatTile::new("tile-click-c", "Stashes", "0")),
        ))
        .child(specimen(
            "Compact strip",
            "TileStrip::compact, the strip at a status card's foot: no frame, smaller values, a status dot or a note, a chevron on tiles that open something.",
            div().w_full().border_1().border_color(cx.theme().border).child(
                TileStrip::new()
                    .compact(true)
                    .tile(StatTile::new("tile-c-state", "In tenon", "On").dot(Tone::Success))
                    .tile(StatTile::new("tile-c-model", "Model", "Sonnet"))
                    .tile(
                        StatTile::new("tile-c-usage", "This month", "$1.24")
                            .note("estimate")
                            .on_click(|_, _, _| {}),
                    ),
            ),
        ))
        .child(specimen(
            "Ahead and behind",
            "git::SyncChip after a value; 0 draws nothing.",
            variants()
                .variant("Ahead", SyncChip::ahead(3))
                .variant("Behind", SyncChip::behind(12))
                .variant("Zero (nothing)", SyncChip::ahead(0)),
        ))
        .into_any_element()
}

fn welcome_step(cx: &App) -> impl IntoElement {
    let _ = cx;
    WelcomeStep::new("Welcome to Tenon")
        .mark(div().size_12().rounded(px(10.)).bg(cx.theme().primary))
        .lead("Git for repositories on Windows and in WSL, without pressing F5.")
        .child(
            ActionCard::new("wel-open", Ph::FolderOpen, "Open a repository")
                .hint("A folder on this computer")
                .on_click(|_, _, _| {}),
        )
        .child(
            ActionCard::new("wel-clone", Ph::DownloadSimple, "Clone a repository")
                .hint("From a URL")
                .on_click(|_, _, _| {}),
        )
        .child(
            ActionCard::new("wel-wsl", Ph::TerminalWindow, "Open from WSL")
                .hint("Unavailable here")
                .disabled(true),
        )
        .footer(h_flex().child(ActionButton::ghost("wel-skip", "Skip for now").small()))
}

fn welcome(_: &mut Window, cx: &mut App) -> AnyElement {
    let art = v_flex().gap_2().children((0..5).map(|ix| {
        div()
            .h(px(28.))
            .w(px(180. + (ix % 3) as f32 * 40.))
            .rounded(cx.theme().radius)
            .bg(Tint::Selected.of(cx.theme().primary))
    }));
    specimen(
        "Welcome and WelcomeStep",
        "Two halves: the step centered on the left, an illustration on the sidebar color.",
        frame(560., Welcome::new(welcome_step(cx), art), cx),
    )
    .into_any_element()
}

fn start(_: &mut Window, cx: &mut App) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    let commit = |title: &'static str, subtitle: &'static str| {
        v_flex()
            .p_3()
            .gap_0p5()
            .child(div().text_sm().font_medium().child(title))
            .child(div().text_xs().text_color(muted).child(subtitle))
    };
    let page = Page::new("story-start")
        .scroll(false)
        .child(
            Hero::new(Ph::BookBookmark, "tenon")
                .place(Ph::FaLinux, "/home/someone/projects/tenon")
                .child(IconButton::new(
                    "start-explorer",
                    Ph::FolderOpen,
                    "Show in file manager",
                ))
                .child(IconButton::new(
                    "start-terminal",
                    Ph::TerminalWindow,
                    "Open terminal",
                )),
        )
        .child(strip(cx))
        .child(remotes_grid(cx))
        .child(
            h_flex()
                .w_full()
                .gap_3()
                .items_start()
                .child(
                    Card::new()
                        .title("Branches")
                        .icon(Ph::GitBranch)
                        .count(3)
                        .grow()
                        .child(commit("master", "Fix the splitter | A. Dev, 2 days ago"))
                        .child(commit("feature/split", "Add Split | B. Dev, 5 days ago")),
                )
                .child(
                    Card::new()
                        .title("Tags")
                        .icon(Ph::Tag)
                        .count(1)
                        .grow()
                        .child(commit("v0.14.2", "Release v0.14.2 | A. Dev, 1 day ago")),
                )
                .child(
                    Card::new()
                        .title("Latest commits")
                        .icon(Ph::GitCommit)
                        .count(2)
                        .grow()
                        .child(commit("Keep the size of the splits", "A. Dev, 1 day ago"))
                        .child(commit("Clear a passing problem", "B. Dev, 3 days ago")),
                ),
        );
    specimen(
        "Start page",
        "Page, Hero, TileStrip, KeyValueGrid and Cards composed as the repository's Start page.",
        frame(520., page, cx),
    )
    .into_any_element()
}

struct ThreePanes {
    sidebar: SplitSize,
    list: SplitSize,
    selected: usize,
}

impl Default for ThreePanes {
    fn default() -> Self {
        Self {
            sidebar: SplitSize::Rems(12.),
            list: SplitSize::Fraction(0.45),
            selected: 1,
        }
    }
}

impl Render for ThreePanes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let sidebar = Pane::new()
            .header(PaneBar::new().title("Branches"))
            .scrollable("panes-sidebar-scroll")
            .children(rows(10, "side"));
        let list = {
            let view = view.clone();
            Pane::new()
                .header(
                    PaneBar::new()
                        .title("Commits")
                        .child(CountPill::new(30).kind(CountKind::Tab)),
                )
                .scrollable("panes-list-scroll")
                .children((0..30).map(|ix| {
                    let view = view.clone();
                    ListRow::new(("commit", ix))
                        .label(format!("Commit message number {}", ix + 1))
                        .icon(Ph::GitCommit)
                        .selected(self.selected == ix)
                        .on_click(move |_, _, cx| {
                            view.update(cx, |this, cx| {
                                this.selected = ix;
                                cx.notify();
                            });
                        })
                        .into_any_element()
                }))
        };
        let detail = Pane::new()
            .header(PaneBar::new().title("Details"))
            .child(
                div()
                    .p_3()
                    .text_sm()
                    .child(format!("Commit number {} selected.", self.selected + 1)),
            )
            .footer(div().p_2().text_xs().child("Footer"));
        let inner = {
            let view = view.clone();
            Split::horizontal("panes-list-detail", list, detail)
                .size(self.list)
                .default_size(SplitSize::Fraction(0.45))
                .min_first(12.)
                .min_second(12.)
                .label("Resize details")
                .on_resize(move |size, _, cx| {
                    view.update(cx, |this, cx| {
                        this.list = size;
                        cx.notify();
                    });
                })
        };
        let outer = Split::horizontal("panes-sidebar", sidebar, inner)
            .size(self.sidebar)
            .default_size(SplitSize::Rems(12.))
            .min_first(8.)
            .max_first(24.)
            .min_second(24.)
            .label("Resize sidebar")
            .on_resize(move |size, _, cx| {
                view.update(cx, |this, cx| {
                    this.sidebar = size;
                    cx.notify();
                });
            });
        specimen(
            "Three panes",
            "Sidebar, list and detail with working splits; double click a divider to reset it.",
            frame(460., outer, cx),
        )
        .into_any_element()
    }
}

fn worktree_card(
    id: &'static str,
    branch: &'static str,
    path: &'static str,
    note: Option<(&'static str, Tone)>,
    main: bool,
    cx: &App,
) -> impl IntoElement {
    let muted = cx.theme().muted_foreground;
    Card::new()
        .title(branch)
        .icon(Ph::TreeStructure)
        .trailing(
            h_flex()
                .gap_1p5()
                .when_some(main.then_some("Main"), |this, text| {
                    this.child(Badge::new(text).small())
                })
                .when_some(note, |this, (text, tone)| {
                    this.child(Badge::new(text).tone(tone).small())
                }),
        )
        .child(
            v_flex()
                .p_3()
                .gap_2()
                .child(
                    div()
                        .truncate()
                        .text_xs()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_color(muted)
                        .child(path),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(Badge::new(branch).icon(Ph::GitBranch).tone(Tone::Accent))
                        .child(ActionButton::outline((id, 1usize), "Open").small())
                        .child(
                            IconButton::new((id, 2usize), Ph::FolderOpen, "Show in file manager")
                                .small(),
                        ),
                ),
        )
}

fn worktrees(_: &mut Window, cx: &mut App) -> AnyElement {
    specimen(
        "Worktree cards",
        "The Worktrees overview: a card per worktree with its branch, path and actions; a Badge marks the main one and states such as locked or missing.",
        v_flex()
            .w_full()
            .gap_3()
            .child(worktree_card("wt-main", "master", "/home/someone/projects/tenon", None, true, cx))
            .child(worktree_card(
                "wt-feature",
                "feature/split",
                "/home/someone/projects/tenon-split",
                Some(("2 uncommitted", Tone::Warning)),
                false,
                cx,
            ))
            .child(worktree_card(
                "wt-locked",
                "release/0.15",
                "/mnt/builds/tenon-release-with-a-very-long-folder-name/and/more/folders/below/it",
                Some(("Locked", Tone::Muted)),
                false,
                cx,
            ))
            .child(worktree_card(
                "wt-missing",
                "old/experiment",
                "/home/someone/gone/tenon-old",
                Some(("Missing", Tone::Danger)),
                false,
                cx,
            )),
    )
    .into_any_element()
}

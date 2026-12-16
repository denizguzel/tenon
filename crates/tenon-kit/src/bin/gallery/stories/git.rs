//! Stories of `tenon_kit::git`.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, AnyView, App, AppContext as _, ClickEvent, Context, ElementId, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Window, div, px,
};
use tenon_kit::controls::ActionButton;
use tenon_kit::foundations::{Badge, Tone};
use tenon_kit::git::{
    AheadBehind, AuthorChip, AuthorLine, AuthorSize, AuthorStrip, Avatar, AvatarSize, BranchPill,
    ClockStyle, CommitCard, CommitLine, CommitRow, CommitRowSkeleton, DateFormatter, DateMode,
    DateStyle, DateText, DiffStat, FilterBar, FilterChip, GraphAnchor, GraphCell, GraphLanes,
    GraphNode, GraphSegment, Moment, MoreRefs, RefBadge, RefBadges, RefKind, RefLabel, RowAuthor,
    RowMatches, ShortSha, StripAuthor, SyncChip, UncommittedRow, english_formatter,
};

use super::{Story, specimen, stateless, variants};

pub(crate) fn stories() -> Vec<Story> {
    vec![
        Story {
            id: "git.ref-badge",
            section: "Git",
            title: "Ref badges and branch pills",
            build: |_, cx| stateless(ref_badges, cx),
        },
        Story {
            id: "git.avatar",
            section: "Git",
            title: "Avatar",
            build: |_, cx| stateless(avatars, cx),
        },
        Story {
            id: "git.graph",
            section: "Git",
            title: "Graph cell",
            build: |_, cx| stateless(graph_cells, cx),
        },
        Story {
            id: "git.commit-row",
            section: "Git",
            title: "Commit row",
            build: |_, cx| stateless(commit_rows, cx),
        },
        Story {
            id: "git.counts",
            section: "Git",
            title: "Ahead/behind and diff stats",
            build: |_, cx| stateless(counts, cx),
        },
        Story {
            id: "git.sha",
            section: "Git",
            title: "Short SHA",
            build: |_, cx| stateless(shas, cx),
        },
        Story {
            id: "git.author",
            section: "Git",
            title: "Authors",
            build: |_, cx| -> AnyView { cx.new(|_| AuthorsDemo::default()).into() },
        },
        Story {
            id: "git.date",
            section: "Git",
            title: "Dates",
            build: |_, cx| stateless(dates, cx),
        },
        Story {
            id: "git.card",
            section: "Git",
            title: "Commit card",
            build: |_, cx| stateless(cards, cx),
        },
        Story {
            id: "git.filter-bar",
            section: "Git",
            title: "Filter bar",
            build: |_, cx| -> AnyView { cx.new(|_| FiltersDemo::default()).into() },
        },
        Story {
            id: "git.history",
            section: "Git",
            title: "History",
            build: |_, cx| -> AnyView { cx.new(|_| HistoryDemo::new()).into() },
        },
    ]
}

/// The time every story's dates are seen from: 2026-12-15 16:40 UTC.
const NOW: i64 = 1_797_352_800;
const HOUR: i64 = 3600;
const SHA: &str = "4f2a9c1e7b3d5a8f0c6e2b9d1a7f3c5e8b0d4a6c";

/// A fixed-width frame on the content background, so truncation shows.
fn framed(width: f32, content: impl IntoElement, cx: &App) -> gpui_kit::Div {
    let theme = cx.theme();
    div()
        .w(px(width))
        .border_1()
        .border_color(theme.border)
        .rounded(theme.radius)
        .overflow_hidden()
        .bg(theme.background)
        .child(content)
}

fn formatter() -> DateFormatter {
    english_formatter(DateStyle::Iso, ClockStyle::TwentyFourHour)
}

/// A click handler that only logs.
fn log(what: &'static str) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_: &ClickEvent, _: &mut Window, _: &mut App| tracing::info!("{what}")
}

// Ref badges

fn sample_refs() -> Vec<RefLabel> {
    vec![
        RefLabel::new(RefKind::Head, "main").in_sync_remote("origin/main"),
        RefLabel::new(RefKind::Remote, "upstream/main"),
        RefLabel::new(RefKind::Tag, "v0.14.0"),
        RefLabel::new(RefKind::Tag, "latest").local_only(true),
        RefLabel::new(RefKind::Branch, "release/0.14"),
        RefLabel::new(RefKind::Stash, "stash@{1}"),
    ]
}

fn ref_badges(_: &mut Window, _: &mut App) -> AnyElement {
    let kinds = variants()
        .variant(
            "HEAD (current branch)",
            RefBadge::new("rb-head", RefLabel::new(RefKind::Head, "main")),
        )
        .variant(
            "Detached HEAD",
            RefBadge::new("rb-detached", RefLabel::new(RefKind::Head, "HEAD")),
        )
        .variant(
            "Local branch",
            RefBadge::new("rb-branch", RefLabel::new(RefKind::Branch, "feature/graph")),
        )
        .variant(
            "Remote branch",
            RefBadge::new(
                "rb-remote",
                RefLabel::new(RefKind::Remote, "origin/release"),
            ),
        )
        .variant(
            "Tag",
            RefBadge::new("rb-tag", RefLabel::new(RefKind::Tag, "v0.14.2")),
        )
        .variant(
            "Stash",
            RefBadge::new("rb-stash", RefLabel::new(RefKind::Stash, "stash@{0}")),
        )
        .variant(
            "Commit (forms)",
            RefBadge::new("rb-commit", RefLabel::new(RefKind::Commit, "4f2a9c1")),
        );
    let marks = variants()
        .variant(
            "HEAD with its in-sync remote",
            RefBadge::new(
                "rb-head-sync",
                RefLabel::new(RefKind::Head, "main").in_sync_remote("origin/main"),
            ),
        )
        .variant(
            "Branch with its in-sync remote",
            RefBadge::new(
                "rb-branch-sync",
                RefLabel::new(RefKind::Branch, "develop").in_sync_remote("origin/develop"),
            ),
        )
        .variant(
            "Local-only branch",
            RefBadge::new(
                "rb-local",
                RefLabel::new(RefKind::Branch, "experiment/colors").local_only(true),
            ),
        )
        .variant(
            "Local-only tag",
            RefBadge::new(
                "rb-local-tag",
                RefLabel::new(RefKind::Tag, "v0.15.0-rc1").local_only(true),
            ),
        )
        .variant(
            "Local-only current branch",
            RefBadge::new(
                "rb-local-head",
                RefLabel::new(RefKind::Head, "spike").local_only(true),
            ),
        )
        .variant(
            "Double click checks out",
            RefBadge::new("rb-double", RefLabel::new(RefKind::Branch, "hotfix/watch"))
                .tooltip("Double-click to check out")
                .on_double_click(|label, _, _| tracing::info!("check out {}", label.name)),
        );
    let long = "feature/a-very-long-branch-name-that-does-not-fit-in-a-badge";
    let truncation = variants()
        .columns(1)
        .variant(
            "Cut past 14rem",
            RefBadge::new("rb-long", RefLabel::new(RefKind::Branch, long)),
        )
        .variant(
            "Cut past 6rem",
            RefBadge::new("rb-long-6", RefLabel::new(RefKind::Remote, long))
                .max_width(gpui_kit::rems(6.)),
        )
        .variant(
            "At most three, then +N (rows)",
            RefBadges::new("rb-row", sample_refs()).max(3),
        )
        .variant(
            "All, wrapped (details)",
            div()
                .w(px(360.))
                .child(RefBadges::new("rb-wrap", sample_refs()).wrap(true)),
        )
        .variant("The +N pill alone", MoreRefs::new("+4"));
    let pills = variants()
        .variant("Branch in a form", BranchPill::new("main"))
        .variant(
            "Remote in a form",
            BranchPill::new("origin/main").kind(RefKind::Remote),
        )
        .variant(
            "Tag in a form",
            BranchPill::new("v0.14.2").kind(RefKind::Tag),
        )
        .variant(
            "Commit in a form",
            BranchPill::new("4f2a9c1").kind(RefKind::Commit),
        )
        .variant(
            "Current branch in a form",
            BranchPill::of(RefLabel::new(RefKind::Head, "main")),
        )
        .variant(
            "Small, in a sentence",
            h_flex()
                .gap_1()
                .items_center()
                .text_sm()
                .child("Merge")
                .child(BranchPill::new("feature/graph").small())
                .child("into")
                .child(BranchPill::of(RefLabel::new(RefKind::Head, "main")).small()),
        );
    v_flex()
        .child(specimen(
            "Kinds",
            "HEAD is the one filled badge; the others are their kind's color on a tint of it.",
            kinds,
        ))
        .child(specimen(
            "Marks",
            "A branch and its in-sync remote share a badge (second cloud); refs no remote has \
             are faded with a crossed-out cloud.",
            marks,
        ))
        .child(specimen(
            "Truncation and overflow",
            "Names are cut with an ellipsis; rows show at most three badges, then +N.",
            truncation,
        ))
        .child(specimen(
            "Branch pills",
            "A ref named in a form: a badge of the form's size, not interactive.",
            pills,
        ))
        .into_any_element()
}

// Avatars

fn avatars(_: &mut Window, _: &mut App) -> AnyElement {
    let sizes = AvatarSize::ALL.into_iter().fold(variants(), |grid, size| {
        let name = match size {
            AvatarSize::XSmall => "XSmall 14 (author strip)",
            AvatarSize::Small => "Small 18 (commit rows)",
            AvatarSize::Medium => "Medium 22 (forms)",
            AvatarSize::Large => "Large 32 (hover card)",
            AvatarSize::XLarge => "XLarge 36 (details)",
        };
        grid.variant(
            name,
            Avatar::new("Alex Rivera")
                .email("alex@example.com")
                .size(size),
        )
    });
    let people = [
        ("Alex Rivera", "alex@example.com"),
        ("Sam Chen", "sam@example.com"),
        ("Jordan Park", "jordan@example.org"),
        ("robin", "robin@example.net"),
        ("", "build-bot@example.com"),
        ("Çağla Öztürk", "cagla@example.com"),
        ("", ""),
    ];
    let colors = people.into_iter().fold(variants(), |grid, (name, email)| {
        let label: SharedString = if name.is_empty() && email.is_empty() {
            "Nothing known".into()
        } else if name.is_empty() {
            format!("No name, {email}").into()
        } else {
            name.into()
        };
        grid.variant(
            label,
            Avatar::new(name).email(email).size(AvatarSize::Large),
        )
    });
    let states = variants()
        .variant(
            "Picture",
            Avatar::new("Sam Chen")
                .email("sam@example.com")
                .image(sample_picture())
                .size(AvatarSize::Large),
        )
        .variant(
            "Picture fails: initials",
            Avatar::new("Sam Chen")
                .email("sam@example.com")
                .image("icons/missing-picture.png")
                .size(AvatarSize::Large),
        )
        .variant(
            "Own initials",
            Avatar::new("The Release Team")
                .initials("RT")
                .size(AvatarSize::Large),
        )
        .variant(
            "Quiet (lists)",
            Avatar::new("Jordan Park")
                .email("jordan@example.org")
                .quiet(true)
                .size(AvatarSize::Large),
        )
        .variant(
            "Shuffle on click, reset in its menu",
            Avatar::new("Robin Okafor")
                .email("robin@example.net")
                .size(AvatarSize::XLarge)
                .on_shuffle("avatar-shuffle", "Click for another picture", |_, _| {
                    tracing::info!("shuffle")
                })
                .on_reset("Another picture", "Back to the first", true, |_, _| {
                    tracing::info!("reset")
                }),
        );
    v_flex()
        .child(specimen(
            "Sizes",
            "Rounded squares (30% corners) from 14 to 36px, zoomed with the window; the \
             smallest shows one letter.",
            sizes,
        ))
        .child(specimen(
            "Initials and colors",
            "Up to two letters from the name (else the email), white on a color picked from \
             the email among the lane colors (toned down in dark mode).",
            colors,
        ))
        .child(specimen(
            "States",
            "A picture the app resolved; the initials when it fails; toned down in lists; a \
             generated picture can be shuffled.",
            states,
        ))
        .into_any_element()
}

/// A generated-looking picture for the "Picture" state: an SVG drawn in memory, so the
/// gallery needs no image file. Its colors are the picture's content, not the UI's.
fn sample_picture() -> gpui_kit::ImageSource {
    const SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' width='64' height='64' viewBox='0 0 8 8' \
        shape-rendering='crispEdges'><rect width='8' height='8' fill='#2f6bde'/>\
        <path fill='#f2c14e' d='M2 1h4v1H2zM1 2h2v2H1zM5 2h2v2H5zM3 4h2v1H3zM1 5h6v2H1z'/>\
        </svg>";
    std::sync::Arc::new(gpui_kit::Image::from_bytes(
        gpui_kit::ImageFormat::Svg,
        SVG.as_bytes().to_vec(),
    ))
    .into()
}

// Graph cells

fn seg(from: (usize, GraphAnchor), to: (usize, GraphAnchor), color: usize) -> GraphSegment {
    GraphSegment::new(from, to, color)
}

/// A lane running through a node.
fn through(column: usize, color: usize) -> GraphLanes {
    use GraphAnchor::{Bottom, Center, Top};
    GraphLanes {
        column,
        color,
        segments: vec![
            seg((column, Top), (column, Center), color),
            seg((column, Center), (column, Bottom), color),
        ],
        is_merge: false,
    }
}

fn graph_cells(_: &mut Window, cx: &mut App) -> AnyElement {
    use GraphAnchor::{Bottom, Center, Top};
    let background = cx.theme().background;
    let merge = GraphLanes {
        column: 0,
        color: 0,
        segments: vec![
            seg((0, Top), (0, Center), 0),
            seg((0, Center), (0, Bottom), 0),
            seg((0, Center), (1, Bottom), 1),
        ],
        is_merge: true,
    };
    let fork_in = GraphLanes {
        column: 0,
        color: 0,
        segments: vec![
            seg((0, Top), (0, Center), 0),
            seg((1, Top), (0, Center), 1),
            seg((2, Top), (2, Bottom), 2),
        ],
        is_merge: false,
    };
    let tip = GraphLanes {
        column: 2,
        color: 3,
        segments: vec![
            seg((0, Top), (0, Bottom), 0),
            seg((2, Center), (2, Bottom), 3),
        ],
        is_merge: false,
    };
    let crowded = GraphLanes {
        column: 20,
        color: 4,
        segments: (0..24)
            .map(|lane| seg((lane, Top), (lane, Bottom), lane))
            .collect(),
        is_merge: false,
    };
    let cell = move |lanes: GraphLanes, node: GraphNode, columns: usize| {
        div()
            .bg(background)
            .child(GraphCell::new(lanes).node(node).columns(columns))
    };
    let nodes = variants()
        .variant("Commit", cell(through(0, 0), GraphNode::Commit, 1))
        .variant("Merge", cell(merge.clone(), GraphNode::Merge, 2))
        .variant("HEAD", cell(through(0, 0), GraphNode::Head, 1))
        .variant("HEAD, a merge", cell(merge.clone(), GraphNode::Head, 2))
        .variant(
            "Uncommitted",
            cell(GraphLanes::uncommitted(0, 0), GraphNode::Uncommitted, 1),
        );
    let lines = variants()
        .variant("Lanes join the node", cell(fork_in, GraphNode::Commit, 3))
        .variant("A branch tip", cell(tip, GraphNode::Commit, 3))
        .variant(
            "Lane colors 0 to 7",
            h_flex().children((0..8).map(|lane| cell(through(0, lane), GraphNode::Commit, 1))),
        )
        .variant(
            "24 lanes, capped at 12rem",
            cell(crowded, GraphNode::Commit, 24),
        )
        .variant(
            "Compact row (h_6)",
            div().bg(background).child(
                GraphCell::new(merge)
                    .node(GraphNode::Merge)
                    .columns(2)
                    .row_height(tenon_kit::foundations::tokens::height::ROW),
            ),
        );
    v_flex()
        .child(specimen(
            "Nodes",
            "Small squares: filled for a commit, a frame for a merge, a larger frame around \
             HEAD, hollow and muted for the uncommitted changes.",
            nodes,
        ))
        .child(specimen(
            "Lines",
            "Straight in a lane, quarter arcs between lanes; colors by lane index mod 8.",
            lines,
        ))
        .into_any_element()
}

// Commit rows

fn author(name: &str, email: &str) -> RowAuthor {
    RowAuthor::new(name.to_owned(), email.to_owned())
}

fn sample_row(id: &'static str) -> CommitRow {
    use GraphAnchor::{Bottom, Center, Top};
    CommitRow::new(
        id,
        GraphLanes {
            column: 0,
            color: 0,
            segments: vec![
                seg((0, Top), (0, Center), 0),
                seg((0, Center), (0, Bottom), 0),
                seg((1, Top), (1, Bottom), 1),
            ],
            is_merge: false,
        },
    )
    .graph_columns(2)
    .subject("Keep the size of History's and Local Changes' splits")
    .author(author("Alex Rivera", "alex@example.com"))
    .sha(SHA)
    .date(DateText::with_formatter(
        SharedString::from(format!("{id}-date")),
        Moment::new(NOW - 2 * HOUR, 3600),
        NOW,
        formatter(),
    ))
}

fn commit_rows(_: &mut Window, cx: &mut App) -> AnyElement {
    let width = 820.;
    let states = variants()
        .columns(1)
        .variant(
            "Default (hover to see it)",
            framed(width, sample_row("cr-default"), cx),
        )
        .variant(
            "Selected, list focused",
            framed(width, sample_row("cr-focused").selected(true), cx),
        )
        .variant(
            "Selected, list not focused",
            framed(
                width,
                sample_row("cr-unfocused").selected(true).focused(false),
                cx,
            ),
        )
        .variant(
            "HEAD with its branch",
            framed(
                width,
                sample_row("cr-head")
                    .head(true)
                    .refs([RefLabel::new(RefKind::Head, "main").in_sync_remote("origin/main")]),
                cx,
            ),
        )
        .variant(
            "Many refs: three, then +N",
            framed(width, sample_row("cr-refs").refs(sample_refs()), cx),
        )
        .variant(
            "Outside the branch filter (dimmed)",
            framed(width, sample_row("cr-dimmed").dimmed(true), cx),
        )
        .variant(
            "Search matches",
            framed(
                width,
                sample_row("cr-search").matches(RowMatches {
                    subject: std::iter::once(12..16).collect(),
                    author: std::iter::once(0..4).collect(),
                    sha: 4,
                }),
                cx,
            ),
        )
        .variant(
            "Compact (h_6)",
            framed(width, sample_row("cr-compact").compact(), cx),
        )
        .variant(
            "Narrow: refs and subject are cut",
            framed(
                520.,
                sample_row("cr-narrow")
                    .refs(sample_refs())
                    .subject("A long subject that cannot fit next to the badges and the columns"),
                cx,
            ),
        )
        .variant(
            "Without author, SHA and date",
            framed(
                width,
                CommitRow::new("cr-bare", GraphLanes::default()).subject("Only the subject"),
                cx,
            ),
        );
    let lines = variants()
        .columns(1)
        .variant(
            "Two lines (file history)",
            framed(
                420.,
                v_flex()
                    .child(
                        CommitLine::new("cl-two", "Keep the size of History's splits")
                            .two_lines(true)
                            .author("Alex Rivera")
                            .date("2026-12-14 09:41")
                            .sha(SHA),
                    )
                    .child(
                        CommitLine::new("cl-two-selected", "Fix the diff header")
                            .two_lines(true)
                            .selected(true)
                            .author("Sam Chen")
                            .date("2026-12-13 17:02")
                            .sha(SHA),
                    )
                    .child(
                        CommitLine::new(
                            "cl-two-long",
                            "A long subject that is cut where the row ends instead of wrapping",
                        )
                        .two_lines(true)
                        .selected(true)
                        .focused(false)
                        .author("Çağla Öztürk")
                        .date("2026-12-12 08:15")
                        .sha(SHA),
                    ),
                cx,
            ),
        )
        .variant(
            "One line with a leading badge (a submodule's commits)",
            framed(
                width,
                v_flex()
                    .child(
                        CommitLine::new("cl-one-added", "Bump the parser")
                            .leading(Badge::new("+").tone(Tone::Success).small())
                            .sha(SHA)
                            .sha_length(10)
                            .author("Alex Rivera"),
                    )
                    .child(
                        CommitLine::new("cl-one-removed", "Revert the lexer rewrite")
                            .leading(Badge::new("−").tone(Tone::Danger).small())
                            .sha(SHA)
                            .sha_length(10)
                            .author("Sam Chen"),
                    ),
                cx,
            ),
        );
    let others = variants()
        .columns(1)
        .variant(
            "Uncommitted changes (hover for the action)",
            framed(
                width,
                UncommittedRow::new("ur-default", "Uncommitted changes (3 files)", 0, 0)
                    .graph_columns(2)
                    .action(
                        ActionButton::ghost("ur-show", "Show Local Changes")
                            .xsmall()
                            .on_click(log("show local changes")),
                    ),
                cx,
            ),
        )
        .variant(
            "Uncommitted changes, selected",
            framed(
                width,
                UncommittedRow::new("ur-selected", "Uncommitted changes (3 files)", 0, 0)
                    .graph_columns(2)
                    .selected(true)
                    .action(ActionButton::ghost("ur-show-2", "Show Local Changes").xsmall()),
                cx,
            ),
        )
        .variant(
            "Loading",
            framed(
                width,
                v_flex().children((0..3).map(CommitRowSkeleton::new)),
                cx,
            ),
        );
    v_flex()
        .child(specimen(
            "States",
            "Graph, refs, subject, author with avatar, short SHA, date; h_7, full bleed.",
            states,
        ))
        .child(specimen(
            "Without a graph",
            "CommitLine: file history in two lines (subject over author, date, id) and a submodule's commits in one.",
            lines,
        ))
        .child(specimen(
            "Other rows",
            "The uncommitted changes on top, and placeholders while rows load.",
            others,
        ))
        .into_any_element()
}

// Counts

fn counts(_: &mut Window, _: &mut App) -> AnyElement {
    let sync = variants()
        .variant("Ahead", AheadBehind::new(3, 0))
        .variant("Behind", AheadBehind::new(0, 12))
        .variant("Both", AheadBehind::new(2, 5))
        .variant("Level (nothing)", AheadBehind::new(0, 0))
        .variant(
            "Level, with a label",
            AheadBehind::new(0, 0).in_sync("In sync"),
        )
        .variant(
            "Upstream gone",
            AheadBehind::new(0, 0).gone("Upstream gone"),
        )
        .variant("Tinted (Start page)", AheadBehind::new(2, 5).tinted())
        .variant(
            "Tinted, level",
            AheadBehind::new(0, 0).tinted().in_sync("In sync"),
        )
        .variant("One chip, large count", SyncChip::ahead(1_204));
    let stats = variants()
        .variant("Plain", DiffStat::new(42, 7))
        .variant("Muted (diff header)", DiffStat::new(42, 7).muted(true))
        .variant("With a bar", DiffStat::new(42, 7).bar(true))
        .variant("Only added", DiffStat::new(120, 0).bar(true))
        .variant("Only deleted", DiffStat::new(0, 18).bar(true))
        .variant("Lopsided", DiffStat::new(1_000, 1).bar(true))
        .variant("Nothing", DiffStat::new(0, 0).bar(true));
    v_flex()
        .child(specimen(
            "Ahead and behind",
            "Commits to push in success, to pull in warning; zero counts draw nothing.",
            sync,
        ))
        .child(specimen(
            "Diff stats",
            "+n −m in the status colors, optionally with five blocks showing the share.",
            stats,
        ))
        .into_any_element()
}

// SHAs

fn shas(_: &mut Window, _: &mut App) -> AnyElement {
    variants()
        .variant("Short (lists)", ShortSha::new("sha-short", SHA))
        .variant(
            "Long, copyable (details)",
            ShortSha::new("sha-copy", SHA)
                .length(12)
                .foreground(true)
                .copyable("Copy SHA"),
        )
        .variant(
            "Link (a parent)",
            ShortSha::new("sha-link", SHA).on_click(log("reveal parent")),
        )
        .variant(
            "Search matched its start",
            ShortSha::new("sha-match", SHA).matched(4),
        )
        .variant("Shorter than asked", ShortSha::new("sha-tiny", "4f2a"))
        .into_any_element()
}

// Authors

#[derive(Default)]
struct AuthorsDemo {
    picked: Vec<usize>,
}

fn strip_authors(picked: &[usize]) -> Vec<StripAuthor> {
    [
        ("Alex Rivera", "alex@example.com", "1,204"),
        ("Sam Chen", "sam@example.com", "877"),
        ("Jordan Park", "jordan@example.org", "512"),
        ("Robin Okafor", "robin@example.net", "301"),
        ("build-bot", "build-bot@example.com", "190"),
        ("Çağla Öztürk", "cagla@example.com", "84"),
        ("Taylor Brooks", "taylor@example.com", "12"),
        ("Morgan Lee", "morgan@example.com", "3"),
    ]
    .into_iter()
    .enumerate()
    .map(|(ix, (name, email, count))| StripAuthor {
        name: name.into(),
        email: email.into(),
        image: None,
        count: count.into(),
        label: None,
        tooltip: format!("{name} <{email}>").into(),
        selected: picked.contains(&ix),
    })
    .collect()
}

impl AuthorsDemo {
    fn strip(&self, id: &'static str, width: f32, cx: &mut Context<Self>) -> gpui_kit::Div {
        let toggle = cx.listener(|this, ix: &usize, _, cx| {
            if let Some(at) = this.picked.iter().position(|picked| picked == ix) {
                this.picked.remove(at);
            } else {
                this.picked.push(*ix);
            }
            cx.notify();
        });
        framed(
            width,
            div().h_7().px_2().flex().items_center().child(
                AuthorStrip::new(id, strip_authors(&self.picked))
                    .total(23)
                    .more_label(|n| format!("+{n} more…").into())
                    .more_tooltip("All authors")
                    .on_toggle(move |ix, window, cx| toggle(&ix, window, cx))
                    .on_more(log("open the author panel")),
            ),
            cx,
        )
    }
}

impl Render for AuthorsDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lines = variants()
            .columns(1)
            .variant(
                "Small (commit rows)",
                framed(
                    200.,
                    div()
                        .p_1()
                        .child(AuthorLine::new("Alex Rivera").email("alex@example.com")),
                    cx,
                ),
            )
            .variant(
                "Small, search matched",
                framed(
                    200.,
                    div().p_1().child(
                        AuthorLine::new("Alex Rivera")
                            .email("alex@example.com")
                            .matches(std::iter::once(5..9).collect::<Vec<_>>()),
                    ),
                    cx,
                ),
            )
            .variant(
                "Medium (hover card)",
                AuthorLine::new("Sam Chen")
                    .email("sam@example.com")
                    .size(AuthorSize::Medium),
            )
            .variant(
                "Large (details), committed by someone else",
                AuthorLine::new("Jordan Park")
                    .email("jordan@example.org")
                    .size(AuthorSize::Large)
                    .line("2026-12-14 09:10 +0100")
                    .line("Committed by build-bot, 2026-12-14 09:12 +0000"),
            )
            .variant(
                "Large, with a shuffle avatar",
                AuthorLine::new("Robin Okafor")
                    .email("robin@example.net")
                    .size(AuthorSize::Large)
                    .line("2026-12-15 11:02 +0300")
                    .avatar(
                        Avatar::new("Robin Okafor")
                            .email("robin@example.net")
                            .size(AvatarSize::XLarge)
                            .on_shuffle("author-shuffle", "Click for another picture", |_, _| {
                                tracing::info!("shuffle")
                            }),
                    ),
            );
        let chips = variants()
            .variant(
                "Chip",
                AuthorChip::new("chip-plain", "Alex Rivera", "1,204")
                    .email("alex@example.com")
                    .tooltip("Alex Rivera <alex@example.com>")
                    .on_click(log("toggle")),
            )
            .variant(
                "Picked",
                AuthorChip::new("chip-picked", "Sam Chen", "877")
                    .email("sam@example.com")
                    .selected(true),
            )
            .variant(
                "Long name",
                AuthorChip::new(
                    "chip-long",
                    "Maximilian Alexander Featherstonehaugh-Worthington",
                    "2",
                ),
            );
        let strips = variants()
            .columns(1)
            .variant("Wide", self.strip("strip-wide", 900., cx))
            .variant("Narrow", self.strip("strip-narrow", 420., cx));
        v_flex()
            .child(specimen(
                "Author lines",
                "Avatar and name in a row; the larger sizes add the email and lines under it.",
                lines,
            ))
            .child(specimen(
                "Author chips",
                "A tiny avatar, the name and the commit count; picked on the accent.",
                chips,
            ))
            .child(specimen(
                "Author strip",
                "As many chips as fit, then +N more; click a chip to pick or drop it.",
                strips,
            ))
    }
}

// Dates

fn date(id: &'static str, hours: i64, mode: DateMode, format: &DateFormatter) -> DateText {
    DateText::with_formatter(
        id,
        Moment::new(NOW - hours * HOUR, 3600),
        NOW,
        format.clone(),
    )
    .mode(mode)
}

fn dates(_: &mut Window, _: &mut App) -> AnyElement {
    let format = formatter();
    let short = variants()
        .variant("Today", date("d-today", 2, DateMode::Short, &format))
        .variant(
            "Yesterday",
            date("d-yesterday", 26, DateMode::Short, &format),
        )
        .variant(
            "This year",
            date("d-year", 24 * 40, DateMode::Short, &format),
        )
        .variant(
            "Before this year",
            date("d-older", 24 * 400, DateMode::Short, &format),
        );
    let other = variants()
        .variant(
            "Relative",
            date("d-rel", 24 * 3, DateMode::Relative, &format),
        )
        .variant("Full", date("d-full", 5, DateMode::Full, &format))
        .variant(
            "Day first, 12-hour clock",
            DateText::with_formatter(
                "d-dmy",
                Moment::new(NOW - 24 * 400 * HOUR, -18_000),
                NOW,
                english_formatter(DateStyle::DayMonthYear, ClockStyle::TwelveHour),
            )
            .mode(DateMode::Full),
        )
        .variant(
            "Month first",
            DateText::with_formatter(
                "d-mdy",
                Moment::new(NOW - 24 * 400 * HOUR, 0),
                NOW,
                english_formatter(DateStyle::MonthDayYear, ClockStyle::TwentyFourHour),
            ),
        );
    v_flex()
        .child(specimen(
            "Short dates",
            "The list's dates, counted in the signer's time zone; hover for the full date. \
             The app words them; the gallery uses an English formatter.",
            short,
        ))
        .child(specimen(
            "Other forms",
            "The age, the full date, other styles.",
            other,
        ))
        .into_any_element()
}

// Cards

fn cards(_: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme();
    let (radius, border, popover) = (theme.radius_lg, theme.border, theme.popover);
    let card = move |content: CommitCard| {
        div()
            .w(px(400.))
            .p_3()
            .rounded(radius)
            .border_1()
            .border_color(border)
            .bg(popover)
            .child(content)
    };
    variants()
        .variant(
            "Full",
            card(
                CommitCard::new("card-full", SHA, "Keep the size of History's splits")
                    .author("Alex Rivera", "alex@example.com", None::<SharedString>)
                    .when("2026-12-15 14:40 +0100, 2 hours ago")
                    .refs(sample_refs())
                    .body(
                        "The splits were reset whenever the window was resized. They are \
                         saved per window now and restored on start.",
                    ),
            ),
        )
        .variant(
            "No refs, no body",
            card(
                CommitCard::new("card-plain", SHA, "Fix a typo")
                    .author("Sam Chen", "sam@example.com", None::<SharedString>)
                    .when("2026-12-14 09:10 +0000, yesterday"),
            ),
        )
        .into_any_element()
}

// Filters

#[derive(Default)]
struct FiltersDemo {
    open: Option<usize>,
    active: [bool; 4],
}

impl Render for FiltersDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let names = ["Branch", "Author", "Path", "Date"];
        let values = [
            "Branch: main",
            "Author: 2 people",
            "Path: src/",
            "Date: last week",
        ];
        let mut chips = Vec::with_capacity(names.len());
        for ix in 0..names.len() {
            let label = if self.active[ix] {
                values[ix]
            } else {
                names[ix]
            };
            chips.push(
                FilterChip::new(ElementId::named_usize("filter", ix), label)
                    .active(self.active[ix])
                    .selected(self.open == Some(ix))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        // The panel belongs to the app; here a click turns the filter on.
                        this.open = if this.open == Some(ix) {
                            None
                        } else {
                            Some(ix)
                        };
                        this.active[ix] = true;
                        cx.notify();
                    }))
                    .on_clear(
                        "Clear filter",
                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.active[ix] = false;
                            this.open = None;
                            cx.notify();
                        }),
                    ),
            );
        }
        let states = variants()
            .variant("Off", FilterChip::new("filter-off", "Author"))
            .variant(
                "Panel open",
                FilterChip::new("filter-open", "Author").selected(true),
            )
            .variant(
                "Narrowing the log",
                FilterChip::new("filter-on", "Author: 2 people")
                    .active(true)
                    .on_clear("Clear filter", log("clear filter")),
            )
            .variant(
                "Narrowing, panel open",
                FilterChip::new("filter-on-open", "Path: src/")
                    .active(true)
                    .selected(true)
                    .on_clear("Clear filter", log("clear filter")),
            );
        v_flex()
            .child(specimen(
                "Chip states",
                "Ghost chips with a caret; outlined with a clear button while they narrow the \
                 log, pressed while their panel is open.",
                states,
            ))
            .child(specimen(
                "Filter bar",
                "The chips in their strip, with a hairline below. Click one to turn it on.",
                framed(720., FilterBar::new().children(chips), cx),
            ))
    }
}

// History

/// One sample commit: id, parents, subject, author, refs, hours ago.
struct Sample {
    id: &'static str,
    parents: &'static [&'static str],
    subject: &'static str,
    author: usize,
    refs: Vec<RefLabel>,
    hours: i64,
}

const PEOPLE: [(&str, &str); 5] = [
    ("Alex Rivera", "alex@example.com"),
    ("Sam Chen", "sam@example.com"),
    ("Jordan Park", "jordan@example.org"),
    ("Robin Okafor", "robin@example.net"),
    ("build-bot", "build-bot@example.com"),
];

fn sample(
    id: &'static str,
    parents: &'static [&'static str],
    subject: &'static str,
    author: usize,
    hours: i64,
) -> Sample {
    Sample {
        id,
        parents,
        subject,
        author,
        refs: Vec::new(),
        hours,
    }
}

fn with(mut sample: Sample, refs: Vec<RefLabel>) -> Sample {
    sample.refs = refs;
    sample
}

fn samples() -> Vec<Sample> {
    use RefKind::{Branch, Head, Remote, Stash, Tag};
    vec![
        with(
            sample(
                "m1",
                &["a1", "f3"],
                "Merge branch 'feature/graph-cache'",
                0,
                1,
            ),
            vec![RefLabel::new(Head, "main").in_sync_remote("origin/main")],
        ),
        with(
            sample("f3", &["f2"], "Prune the graph cache past a gigabyte", 1, 3),
            vec![RefLabel::new(Remote, "origin/feature/graph-cache")],
        ),
        sample("a1", &["a2"], "Keep the size of History's split", 0, 4),
        with(
            sample("s1", &["a2"], "WIP on main: try a faster lane walk", 0, 5),
            vec![RefLabel::new(Stash, "stash@{0}")],
        ),
        sample(
            "f2",
            &["f1"],
            "Save the graph next to the commit-graph",
            1,
            20,
        ),
        with(
            sample("a2", &["a3"], "Release v0.14.2", 4, 26),
            vec![RefLabel::new(Tag, "v0.14.2")],
        ),
        with(
            sample("t1", &["a3"], "Experiment: lane colors by author", 2, 30),
            vec![RefLabel::new(Branch, "experiment/colors").local_only(true)],
        ),
        sample("f1", &["a3"], "Read the graph cache", 1, 40),
        sample("a3", &["a4", "h2"], "Merge branch 'hotfix/watch'", 3, 50),
        with(
            sample(
                "h2",
                &["h1"],
                "Retry the watcher after an agent restart",
                3,
                52,
            ),
            vec![RefLabel::new(Remote, "origin/hotfix/watch")],
        ),
        sample(
            "a4",
            &["a5"],
            "Show a refresh's problem in the status bar",
            0,
            60,
        ),
        sample("h1", &["a5"], "Log the watcher's error once", 3, 70),
        with(
            sample("a5", &["a6"], "Release v0.14.1", 4, 80),
            vec![RefLabel::new(Tag, "v0.14.1")],
        ),
        sample("a6", &["a7"], "Group digits in commit counts", 2, 120),
        sample("a7", &["a8"], "Translate the References view", 2, 150),
        sample(
            "a8",
            &["a9", "d2"],
            "Merge pull request #212 from feature/dates",
            0,
            200,
        ),
        sample("d2", &["d1"], "Words for today and yesterday", 1, 210),
        sample("a9", &["a10"], "Update the third-party licenses", 4, 230),
        sample(
            "d1",
            &["a10"],
            "Count days in the signer's time zone",
            1,
            260,
        ),
        with(
            sample("a10", &["a11"], "Release v0.14.0", 4, 400),
            vec![
                RefLabel::new(Branch, "release/0.14").in_sync_remote("origin/release/0.14"),
                RefLabel::new(Remote, "upstream/main"),
                RefLabel::new(Tag, "v0.14.0"),
                RefLabel::new(Tag, "latest").local_only(true),
            ],
        ),
        sample("a11", &["a12"], "Faster status on large worktrees", 0, 500),
        sample(
            "a12",
            &["a13"],
            "Show ahead and behind in the sidebar",
            2,
            700,
        ),
        sample("a13", &["a14"], "Move the icons into the kit", 0, 900),
        sample(
            "a14",
            &["a15"],
            "Fix a crash when a tag points at a tree",
            3,
            1_300,
        ),
        sample(
            "a15",
            &["a16"],
            "A very long subject line that goes on and on to show how the row cuts it with an \
             ellipsis at its end",
            1,
            2_000,
        ),
        sample("a16", &["a17"], "Bisect: read why a run stopped", 2, 3_000),
        sample("a17", &["a18"], "Add the Worktrees overview", 0, 5_000),
        sample("a18", &["a19"], "Avatars from Gravatar", 1, 7_000),
        sample(
            "a19",
            &["a20"],
            "Commit graph lanes in eight colors",
            0,
            9_000,
        ),
        with(
            sample("a20", &[], "Initial commit", 0, 9_500),
            vec![RefLabel::new(Tag, "v0.1.0")],
        ),
    ]
}

/// A lane waiting for a commit further down.
struct Lane {
    expects: &'static str,
    color: usize,
}

fn free_slot(lanes: &mut Vec<Option<Lane>>) -> usize {
    match lanes.iter().position(Option::is_none) {
        Some(slot) => slot,
        None => {
            lanes.push(None);
            lanes.len() - 1
        }
    }
}

/// The app's lane layout (`crates/tenon/src/graph.rs`), cut down for sample data: commits
/// in order, children before parents.
fn layout(samples: &[Sample]) -> Vec<GraphLanes> {
    use GraphAnchor::{Bottom, Center, Top};
    let mut lanes: Vec<Option<Lane>> = Vec::new();
    let mut next_color = 0;
    let mut take_color = move || {
        let color = next_color;
        next_color = (next_color + 1) % 8;
        color
    };
    let mut rows = Vec::with_capacity(samples.len());
    for commit in samples {
        let mut segments = Vec::new();
        let first = lanes
            .iter()
            .position(|lane| lane.as_ref().is_some_and(|lane| lane.expects == commit.id));
        let (column, color) = match first {
            Some(column) => (column, lanes[column].as_ref().map_or(0, |lane| lane.color)),
            None => (free_slot(&mut lanes), take_color()),
        };
        for (lane_column, slot) in lanes.iter_mut().enumerate() {
            let Some(lane) = slot else { continue };
            let into_node = lane.expects == commit.id;
            let to = if into_node {
                (column, Center)
            } else {
                (lane_column, Bottom)
            };
            segments.push(seg((lane_column, Top), to, lane.color));
            if into_node {
                *slot = None;
            }
        }
        for (index, parent) in commit.parents.iter().copied().enumerate() {
            let existing = lanes
                .iter()
                .position(|lane| lane.as_ref().is_some_and(|lane| lane.expects == parent));
            let (target, lane_color) = match (index, existing) {
                (0, _) => {
                    if column >= lanes.len() {
                        lanes.resize_with(column + 1, || None);
                    }
                    lanes[column] = Some(Lane {
                        expects: parent,
                        color,
                    });
                    (column, color)
                }
                (_, Some(target)) => (
                    target,
                    lanes[target].as_ref().map_or(color, |lane| lane.color),
                ),
                (_, None) => {
                    let target = free_slot(&mut lanes);
                    let lane_color = take_color();
                    lanes[target] = Some(Lane {
                        expects: parent,
                        color: lane_color,
                    });
                    (target, lane_color)
                }
            };
            segments.push(seg(
                (column, Center),
                (target, Bottom),
                if index == 0 { color } else { lane_color },
            ));
        }
        while lanes.last().is_some_and(Option::is_none) {
            lanes.pop();
        }
        rows.push(GraphLanes {
            column,
            color,
            segments,
            is_merge: commit.parents.len() > 1,
        });
    }
    rows
}

/// A made-up full id for a sample commit: 40 hex digits from its short name (FNV-1a).
fn sample_sha(id: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in id.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    let second = hash.rotate_left(29).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    format!("{hash:016x}{second:016x}{:08x}", (hash ^ second) >> 32)
}

struct HistoryDemo {
    samples: Vec<Sample>,
    lanes: Vec<GraphLanes>,
    /// 0 is the uncommitted changes, then the commits.
    selected: Option<usize>,
    focused: bool,
    filtered: bool,
    format: DateFormatter,
}

impl HistoryDemo {
    fn new() -> Self {
        let samples = samples();
        let lanes = layout(&samples);
        Self {
            samples,
            lanes,
            selected: Some(1),
            focused: true,
            filtered: false,
            format: formatter(),
        }
    }
}

/// Selects row `ix` on a click.
fn select(
    ix: usize,
    cx: &Context<HistoryDemo>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<> {
    let demo = cx.entity().downgrade();
    move |event: &ClickEvent, _: &mut Window, cx: &mut App| {
        let double = event.click_count() == 2;
        demo.update(cx, |this, cx| {
            this.selected = Some(ix);
            if double {
                tracing::info!("check out row {ix}");
            }
            cx.notify();
        })
        .ok();
    }
}

impl Render for HistoryDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let columns = self.lanes.iter().map(GraphLanes::width).max().unwrap_or(1);
        let (head_column, head_color) = self
            .lanes
            .first()
            .map_or((0, 0), |head| (head.column, head.color));
        let mut rows: Vec<AnyElement> = Vec::with_capacity(self.samples.len() + 1);
        rows.push(
            UncommittedRow::new(
                "history-uncommitted",
                "Uncommitted changes (3 files)",
                head_column,
                head_color,
            )
            .graph_columns(columns)
            .selected(self.selected == Some(0))
            .focused(self.focused)
            .action(
                ActionButton::ghost("history-show-local", "Show Local Changes")
                    .xsmall()
                    .on_click(log("show local changes")),
            )
            .on_click(select(0, cx))
            .into_any_element(),
        );
        // With the filter on, only main's own line stays bright.
        let on_main = |id: &str| id == "m1" || id.starts_with('a');
        for (ix, (commit, lanes)) in self.samples.iter().zip(&self.lanes).enumerate() {
            let (name, email) = PEOPLE[commit.author % PEOPLE.len()];
            let sha = sample_sha(commit.id);
            rows.push(
                CommitRow::new(ElementId::named_usize("history-row", ix), lanes.clone())
                    .graph_columns(columns)
                    .head(ix == 0)
                    .subject(commit.subject)
                    .refs(commit.refs.clone())
                    .on_ref_double_click(|label, _, _| tracing::info!("check out {}", label.name))
                    .author(author(name, email))
                    .sha(sha)
                    .date(DateText::with_formatter(
                        ElementId::named_usize("history-date", ix),
                        Moment::new(NOW - commit.hours * HOUR, 3600),
                        NOW,
                        self.format.clone(),
                    ))
                    .selected(self.selected == Some(ix + 1))
                    .focused(self.focused)
                    .dimmed(self.filtered && !on_main(commit.id))
                    .on_click(select(ix + 1, cx))
                    .into_any_element(),
            );
        }
        let controls = h_flex()
            .gap_2()
            .child(
                ActionButton::new(
                    "history-focus",
                    if self.focused {
                        "List focused"
                    } else {
                        "List not focused"
                    },
                )
                .small()
                .selected(self.focused)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.focused = !this.focused;
                    cx.notify();
                })),
            )
            .child(
                ActionButton::new("history-filter", "Branch filter: main")
                    .small()
                    .selected(self.filtered)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.filtered = !this.filtered;
                        cx.notify();
                    })),
            );
        let theme = cx.theme();
        let list = div()
            .w_full()
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .child(v_flex().w_full().children(rows));
        specimen(
            "History",
            "Thirty commits with branches, merges, a stash, tags and remotes, laid out by the \
             app's lane algorithm. Click to select; double click a badge to check it out.",
            v_flex().w_full().gap_2().child(controls).child(list),
        )
    }
}

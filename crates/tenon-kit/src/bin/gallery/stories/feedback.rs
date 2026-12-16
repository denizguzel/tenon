//! Stories of `tenon_kit::feedback`.

use gpui_kit::component::{h_flex, switch::Switch, v_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, IntoElement, ParentElement as _, Styled as _, Window, div, rems,
};
use tenon_kit::controls::{ActionButton, Link};
use tenon_kit::feedback::{
    Banner, BannerPlacement, Callout, Dimmed, EmptyState, FailureView, InlineLoading, Kind,
    LoadingSize, Notice, ProgressBar, ProgressRing, SkeletonRows, Spinner, StatusCard,
    StatusSentence, Step, StepList, StepState, TaskProgress, Toast, ToastBody, ToastStack,
};
use tenon_kit::foundations::Tone;
use tenon_kit::icons::Ph;
use tenon_kit::layout::StatTile;

use super::{Story, specimen, stateless, variants};

pub(crate) fn stories() -> Vec<Story> {
    vec![
        Story {
            id: "feedback.banner",
            section: "Feedback",
            title: "Banner",
            build: |_, cx| stateless(banners, cx),
        },
        Story {
            id: "feedback.callout",
            section: "Feedback",
            title: "Callout",
            build: |_, cx| stateless(callouts, cx),
        },
        Story {
            id: "feedback.status-card",
            section: "Feedback",
            title: "Status card",
            build: |_, cx| stateless(status_cards, cx),
        },
        Story {
            id: "feedback.sentence",
            section: "Feedback",
            title: "Status sentences",
            build: |_, cx| stateless(sentences, cx),
        },
        Story {
            id: "feedback.empty-state",
            section: "Feedback",
            title: "Empty state",
            build: |_, cx| stateless(empty_states, cx),
        },
        Story {
            id: "feedback.dimmed",
            section: "Feedback",
            title: "Dimmed",
            build: |_, cx| stateless(dimmed, cx),
        },
        Story {
            id: "feedback.bisect",
            section: "Feedback",
            title: "Bisect band",
            build: |_, cx| stateless(bisect, cx),
        },
        Story {
            id: "feedback.notice",
            section: "Feedback",
            title: "Notice",
            build: |_, cx| stateless(notices, cx),
        },
        Story {
            id: "feedback.toast",
            section: "Feedback",
            title: "Toast",
            build: |_, cx| stateless(toast, cx),
        },
        Story {
            id: "feedback.toasts",
            section: "Feedback",
            title: "Toast stack",
            build: |_, cx| stateless(toasts, cx),
        },
        Story {
            id: "feedback.failure",
            section: "Feedback",
            title: "Failure view",
            build: |_, cx| stateless(failures, cx),
        },
        Story {
            id: "feedback.loading",
            section: "Feedback",
            title: "Loading",
            build: |_, cx| stateless(loading, cx),
        },
        Story {
            id: "feedback.progress",
            section: "Feedback",
            title: "Progress",
            build: |_, cx| stateless(progress, cx),
        },
        Story {
            id: "feedback.steps",
            section: "Feedback",
            title: "Step list",
            build: |_, cx| stateless(steps, cx),
        },
    ]
}

const KINDS: [(&str, Kind); 4] = [
    ("Info", Kind::Info),
    ("Success", Kind::Success),
    ("Warning", Kind::Warning),
    ("Danger", Kind::Danger),
];

fn banners(_: &mut Window, _: &mut App) -> AnyElement {
    let kinds = KINDS
        .iter()
        .fold(v_flex().w_full().gap_3(), |col, (name, kind)| {
            col.child(Banner::new(
                format!("banner-{name}"),
                *kind,
                format!("{name}: one tint level per kind."),
            ))
        });
    let actions = Banner::new(
        "banner-actions",
        Kind::Warning,
        "The repository cannot be watched. Changes show up after a refresh.",
    )
    .action(ActionButton::new("banner-retry", "Retry").small())
    .action(ActionButton::ghost("banner-details", "Details").small())
    .on_close("Dismiss", |_, _, _| {});
    let long = Banner::new(
        "banner-long",
        Kind::Danger,
        div().child(
            "A long message wraps over several lines instead of pushing the actions away. \
             It may be any element, such as text with a bold part or a link. More words \
             follow here so that it wraps in a narrow window as well.",
        ),
    )
    .action(ActionButton::new("banner-long-action", "Retry").small());
    let pane = v_flex()
        .w_full()
        .border_1()
        .child(Banner::new(
            "pane",
            Kind::Info,
            "Inside a pane: hairline below.",
        ))
        .child(div().h(rems(3.)));
    let dialog = v_flex().w_full().border_1().child(div().h(rems(3.))).child(
        Banner::new(
            "dialog",
            Kind::Info,
            "Tenon switches to Turkish when it restarts.",
        )
        .placement(BannerPlacement::DialogBottom)
        .action(ActionButton::ghost("later", "Later").small())
        .action(ActionButton::primary("restart", "Restart now").small()),
    );
    v_flex()
        .w_full()
        .child(specimen(
            "Kinds",
            "Info, success, warning and danger: icon in the kind's color on a 10% tint.",
            kinds,
        ))
        .child(specimen(
            "Actions, close and wrapping",
            "Actions sit on the right; the message takes the rest and wraps.",
            v_flex().w_full().gap_3().child(actions).child(long),
        ))
        .child(specimen(
            "Placement",
            "Pane: hairline below. Dialog bottom: hairline above, for restart strips and notices.",
            variants()
                .columns(2)
                .variant("Pane", pane)
                .variant("Dialog bottom", dialog),
        ))
        .into_any_element()
}

fn callouts(_: &mut Window, _: &mut App) -> AnyElement {
    let kinds = KINDS
        .iter()
        .fold(v_flex().w_full().gap_3(), |col, (name, kind)| {
            col.child(Callout::new(
                format!("callout-{name}"),
                *kind,
                format!("{name}: a note inside content, rounded and tinted."),
            ))
        });
    specimen(
        "Kinds",
        "An inline boxed note; the icon can be replaced.",
        v_flex().w_full().gap_3().child(kinds).child(
            Callout::new(
                "callout-icon",
                Kind::Info,
                "With another icon and a longer text that wraps once the window is narrow enough.",
            )
            .icon(Ph::Sparkle),
        ),
    )
    .into_any_element()
}

fn sentences(_: &mut Window, _: &mut App) -> AnyElement {
    specimen(
        "Outcome sentences",
        "What happened, one sentence each: a green mark for fine, a warning mark for something \
         held back (with a link that opens it), a muted one for a plain fact. A muted line \
         can say why.",
        v_flex()
            .w(rems(34.))
            .gap_1p5()
            .child(
                StatusSentence::new(
                    "sentence-staged",
                    Ph::ShieldCheck,
                    "Only staged changes were sent (6 files).",
                )
                .detail("Untracked and unstaged files are never sent."),
            )
            .child(
                StatusSentence::new(
                    "sentence-left",
                    Ph::Prohibit,
                    "3 files left out or reduced: lockfile, binary, over the size limit.",
                )
                .tone(Tone::Warning)
                .action(Link::new("sentence-left-show", "Show").on_click(|_, _, _| {})),
            )
            .child(
                StatusSentence::new(
                    "sentence-masked",
                    Ph::EyeSlash,
                    "2 values masked before sending.",
                )
                .tone(Tone::Warning)
                .action(Link::new("sentence-masked-show", "Show").on_click(|_, _, _| {})),
            )
            .child(
                StatusSentence::new("sentence-none", Ph::Check, "No value looked like a secret.")
                    .detail("Masking is always on."),
            )
            .child(
                StatusSentence::new(
                    "sentence-muted",
                    Ph::Info,
                    "Nothing was sent: the request was cancelled.",
                )
                .tone(Tone::Muted),
            ),
    )
    .into_any_element()
}

fn stats(card: &str, clickable: bool) -> Vec<StatTile> {
    let usage = StatTile::new(format!("{card}-usage"), "This month", "$1.24");
    let usage = if clickable {
        usage.on_click(|_: &ClickEvent, _, _| {})
    } else {
        usage
    };
    vec![
        StatTile::new(format!("{card}-provider"), "Provider", "Claude"),
        StatTile::new(format!("{card}-model"), "Model", "Sonnet"),
        usage,
    ]
}

fn status_cards(_: &mut Window, _: &mut App) -> AnyElement {
    let on = StatusCard::new(
        "card-on",
        Ph::Sparkle,
        "AI commit messages",
        "Writes a message from the staged changes.",
    )
    .control(
        Switch::new("card-on-switch")
            .checked(true)
            .accessibility_label("AI commit messages"),
    )
    .stats(stats("card-on", true));
    let off = StatusCard::new(
        "card-off",
        Ph::Sparkle,
        "AI commit messages",
        "Off. Nothing is sent anywhere.",
    )
    .control(
        Switch::new("card-off-switch")
            .checked(false)
            .accessibility_label("AI commit messages"),
    )
    .stats(stats("card-off", true))
    .stats_dimmed(true);
    let hero = StatusCard::new(
        "card-hero",
        Ph::ShieldCheck,
        "Hero only",
        "No stats strip, no control.",
    );
    let two = StatusCard::new("card-two", Ph::Info, "Two cells", "A strip of any length.").stats([
        StatTile::new("card-two-files", "Files", "1,204"),
        StatTile::new("card-two-commits", "Commits", "8,911"),
    ]);
    let dot = StatusCard::new(
        "card-dot",
        Ph::Folder,
        "Command line",
        "Whether the tenon command is on your PATH.",
    )
    .stats([
        StatTile::new("card-dot-state", "In tenon", "On")
            .dot(Tone::Success)
            .on_click(|_: &ClickEvent, _, _| {}),
        StatTile::new("card-dot-version", "Version", "0.14.2"),
    ]);
    let note = StatusCard::new(
        "card-note",
        Ph::Sparkle,
        "Usage",
        "What this month's requests cost.",
    )
    .stats([
        StatTile::new("card-note-cost", "Estimated cost", "$0.00").note("subscription"),
        StatTile::new("card-note-requests", "Requests", "12"),
    ]);
    v_flex()
        .w_full()
        .child(specimen(
            "On",
            "Hero row with a switch; the last cell is clickable (chevron, hover).",
            on,
        ))
        .child(specimen("Off", "The stats fade and stop reacting.", off))
        .child(specimen(
            "Dot and note",
            "A stat can lead its value with a status dot (and be clickable), or follow it with a muted note.",
            v_flex().gap_3().child(dot).child(note),
        ))
        .child(specimen(
            "Without stats, and with two cells",
            "",
            v_flex().gap_3().child(hero).child(two),
        ))
        .into_any_element()
}

fn empty_states(_: &mut Window, _: &mut App) -> AnyElement {
    let frame = |content: EmptyState| div().w_full().h(rems(14.)).border_1().child(content);
    v_flex()
        .w_full()
        .child(specimen(
            "Full",
            "Icon, title, description and one default small button; no illustrations.",
            variants()
                .columns(2)
                .variant(
                    "Icon, title, description and action",
                    frame(
                        EmptyState::new("empty-full", "No changes")
                            .icon(Ph::Tray)
                            .description("The working tree matches HEAD.")
                            .action(ActionButton::new("empty-refresh", "Refresh").small()),
                    ),
                )
                .variant(
                    "Title only",
                    frame(EmptyState::new("empty-title", "No stashes")),
                )
                .variant(
                    "Failure with Retry",
                    frame(
                        EmptyState::new("empty-failure", "The repository cannot be read")
                            .icon(Ph::Warning)
                            .description("Its folder may have moved.")
                            .action(ActionButton::new("empty-retry", "Retry").small()),
                    ),
                ),
        ))
        .child(specimen(
            "Compact line",
            "One muted line in the middle of a pane (EmptyState::line), for a pane with nothing to show and no action.",
            variants().columns(2).variant(
                "Line",
                frame(EmptyState::line(
                    "empty-line",
                    "Select a file to see its changes",
                )),
            ),
        ))
        .into_any_element()
}

fn dimmed(_: &mut Window, _: &mut App) -> AnyElement {
    let content = |id: &'static str| {
        h_flex()
            .gap_2()
            .child(ActionButton::new(id, "Click me"))
            .child(
                Switch::new(format!("{id}-switch"))
                    .checked(true)
                    .accessibility_label("Feature"),
            )
    };
    specimen(
        "On and off",
        "Dimmed content is half opaque and ignores the pointer.",
        variants()
            .variant("Not dimmed", Dimmed::new(false, content("dimmed-off")))
            .variant("Dimmed", Dimmed::new(true, content("dimmed-on"))),
    )
    .into_any_element()
}

fn bisect(_: &mut Window, _: &mut App) -> AnyElement {
    let buttons = || {
        [
            ActionButton::new("bisect-good", "Good").small(),
            ActionButton::new("bisect-bad", "Bad").small(),
            ActionButton::ghost("bisect-skip", "Skip").small(),
            ActionButton::ghost("bisect-reset", "Reset").small(),
        ]
    };
    let ready = Banner::new(
        "bisect-ready",
        Kind::Info,
        "Bisecting: about 4 steps left. Mark the checked out commit.",
    )
    .actions(buttons());
    let running = Banner::new("bisect-running", Kind::Info, "Running the test command...")
        .busy(true)
        .actions([ActionButton::ghost("bisect-stop", "Stop").small()]);
    let found = Banner::new(
        "bisect-found",
        Kind::Success,
        "The first bad commit is 3f9a2c1.",
    )
    .actions([
        ActionButton::new("bisect-show", "Show commit").small(),
        ActionButton::ghost("bisect-done", "Reset").small(),
    ]);
    specimen(
        "States",
        "Marking, running (spinner in place of the icon) and done; `actions` adds several buttons at once.",
        v_flex().w_full().gap_3().child(ready).child(running).child(found),
    )
    .into_any_element()
}

fn notices(_: &mut Window, _: &mut App) -> AnyElement {
    let missing = Notice::new("notice-missing", Kind::Warning, "Git was not found")
        .body("Tenon needs git 2.34 or newer to read and change repositories.")
        .action(ActionButton::primary("n-install", "Install").small())
        .action(ActionButton::new("n-download", "Download").small())
        .action(ActionButton::ghost("n-later", "Not now").small());
    let plain = Notice::new("notice-plain", Kind::Info, "Title only");
    let error = Notice::new("notice-error", Kind::Danger, "The program cannot run")
        .body("Check the path in Preferences.");
    specimen(
        "Notice",
        "A callout that asks for something: title, body, wrapping actions.",
        v_flex()
            .w_full()
            .gap_3()
            .child(missing)
            .child(plain)
            .child(error),
    )
    .into_any_element()
}

fn sample_toast(id: &'static str, kind: Kind, title: &'static str, message: &'static str) -> Toast {
    Toast::new(id, kind)
        .title(title)
        .message(message)
        .on_close("Close", |_, _, _| {})
}

fn toast(_: &mut Window, _: &mut App) -> AnyElement {
    let lines = [
        "error: failed to push some refs",
        "hint: Updates were rejected",
    ];
    let cells = variants()
        .columns(2)
        .variant(
            "Success",
            sample_toast("t-ok", Kind::Success, "", "Fetched origin").title("Fetched"),
        )
        .variant(
            "Warning",
            sample_toast(
                "t-warn",
                Kind::Warning,
                "Stopped at conflicts",
                "Resolve them, then continue.",
            ),
        )
        .variant(
            "Error, message only",
            Toast::new("t-msg", Kind::Danger).message("Could not open the repository."),
        )
        .variant(
            "Actions",
            sample_toast(
                "t-act",
                Kind::Info,
                "Update available",
                "Version 0.15 is ready.",
            )
            .action(ActionButton::primary("t-restart", "Restart").small())
            .action(ActionButton::ghost("t-later", "Later").small()),
        )
        .variant(
            "Details collapsed",
            sample_toast(
                "t-det",
                Kind::Danger,
                "Push failed",
                "The remote has newer commits.",
            )
            .details("Show details", "Hide details", lines),
        )
        .variant(
            "Details open",
            sample_toast(
                "t-det2",
                Kind::Danger,
                "Push failed",
                "The remote has newer commits.",
            )
            .details("Show details", "Hide details", lines)
            .expanded(true),
        );
    let bare = variants()
        .columns(2)
        .variant(
            "Body only (inside another frame)",
            div().w(rems(23.)).p_3().child(
                ToastBody::new(Kind::Success)
                    .title("Copied")
                    .message("git fetch --prune origin"),
            ),
        )
        .variant(
            "Body with an action",
            div().w(rems(23.)).p_3().child(
                ToastBody::new(Kind::Success)
                    .title("Deleted feature/login")
                    .action(ActionButton::new("body-undo", "Undo").small()),
            ),
        )
        .variant(
            "Body, message only",
            div()
                .w(rems(23.))
                .p_3()
                .child(ToastBody::new(Kind::Warning).message("Stopped at conflicts.")),
        );
    v_flex()
        .w_full()
        .child(specimen(
            "Toast",
            "One notification card: kind icon, title, message, actions, an expander for details and a close button.",
            cells,
        ))
        .child(specimen(
            "ToastBody",
            "The inside of a toast without the card, shadow or close button, for a frame that brings its own (gpui-kit's notification list). Styled: the caller sets a height or overflow.",
            bare,
        ))
        .into_any_element()
}

fn stack_of(id: &'static str, expanded: bool) -> ToastStack {
    ToastStack::new(
        id,
        vec![
            sample_toast("s1", Kind::Success, "Fetched", "origin, 3 new commits"),
            sample_toast(
                "s2",
                Kind::Warning,
                "Stopped at conflicts",
                "Resolve them to continue.",
            ),
            sample_toast(
                "s3",
                Kind::Danger,
                "Push failed",
                "The remote has newer commits.",
            ),
            sample_toast(
                "s4",
                Kind::Info,
                "Update available",
                "Version 0.15 is ready.",
            ),
        ],
    )
    .expanded(expanded)
}

fn toasts(_: &mut Window, _: &mut App) -> AnyElement {
    specimen(
        "Stack of four",
        "Collapsed, the newest is in front and the top edges of two before it peek; expanded (pointer over it), all show.",
        h_flex()
            .gap_8()
            .items_start()
            .child(stack_of("stack-collapsed", false))
            .child(stack_of("stack-expanded", true)),
    )
    .into_any_element()
}

fn failures(_: &mut Window, _: &mut App) -> AnyElement {
    let full = FailureView::new("f-full", "Push was rejected")
        .summary("The remote has commits you do not have.")
        .hint("Pull first, then push again.")
        .command("Command", "git push origin main")
        .output(
            "Output",
            [
                "To github.com:example/repo.git",
                " ! [rejected]        main -> main (fetch first)",
                "error: failed to push some refs",
            ],
        )
        .copy("Copy")
        .action(ActionButton::new("f-pull", "Pull").small())
        .on_retry("Retry", |_, _, _| {});
    let conflicts = FailureView::new("f-conf", "Merge stopped at conflicts")
        .kind(Kind::Warning)
        .summary("2 files need a decision.")
        .command("Command", "git merge feature");
    let bare = FailureView::new("f-bare", "Something went wrong");
    specimen(
        "Failure view",
        "A readable failure: what, why, what to try, the command and its output, then Retry.",
        v_flex()
            .w_full()
            .gap_6()
            .child(full)
            .child(conflicts)
            .child(bare),
    )
    .into_any_element()
}

fn loading(_: &mut Window, _: &mut App) -> AnyElement {
    let spinners = h_flex()
        .gap_4()
        .items_center()
        .child(Spinner::new().xsmall())
        .child(Spinner::new().small())
        .child(Spinner::new())
        .child(Spinner::new().small().tone(Tone::Accent));
    let inline = v_flex()
        .gap_2()
        .child(InlineLoading::new("il-1", "Reading history"))
        .child(InlineLoading::new("il-2", "Checking for git").size(LoadingSize::XSmall))
        .child(InlineLoading::new("il-3", "Scanning").detail("1,204 folders"));
    let skeleton = v_flex()
        .w_full()
        .gap_3()
        .child(SkeletonRows::new(4))
        .child(SkeletonRows::new(3).lead(true));
    v_flex()
        .w_full()
        .child(specimen(
            "Spinner",
            "Extra small, small and medium; muted by default.",
            spinners,
        ))
        .child(specimen(
            "Inline loading",
            "A spinner and a short text.",
            inline,
        ))
        .child(specimen(
            "Skeleton rows",
            "Pulsing placeholders for a list on its way, plain or with a lead mark.",
            skeleton,
        ))
        .into_any_element()
}

fn progress(_: &mut Window, _: &mut App) -> AnyElement {
    let bars = v_flex()
        .w_full()
        .gap_3()
        .child(ProgressBar::new("pb-0").fraction(0.0))
        .child(ProgressBar::new("pb-40").fraction(0.4))
        .child(ProgressBar::new("pb-100").fraction(1.0))
        .child(ProgressBar::new("pb-ind"))
        .child(
            ProgressBar::new("pb-s")
                .fraction(0.6)
                .size(LoadingSize::Small),
        )
        .child(
            ProgressBar::new("pb-m")
                .fraction(0.6)
                .size(LoadingSize::Medium),
        )
        .child(ProgressBar::new("pb-d").fraction(0.6).kind(Kind::Danger));
    let tasks = v_flex()
        .w_full()
        .gap_4()
        .child(
            TaskProgress::new("tp-1", "Fetch origin")
                .detail("Receiving objects: 4,210 of 9,880")
                .fraction(Some(0.42))
                .percent_text("42%")
                .on_cancel("Cancel", |_, _, _| {}),
        )
        .child(
            TaskProgress::new("tp-2", "Pull")
                .detail("Waiting for the remote")
                .on_cancel("Cancel", |_, _, _| {}),
        );
    let rings = h_flex()
        .gap_4()
        .child(ProgressRing::new("pr-1").fraction(Some(0.3)))
        .child(ProgressRing::new("pr-2").fraction(Some(0.8)))
        .child(ProgressRing::new("pr-3"));
    v_flex()
        .w_full()
        .child(specimen(
            "Bars",
            "Determinate, empty, full, indeterminate, sizes and a failed one.",
            bars,
        ))
        .child(specimen(
            "Task progress",
            "Title, detail, percent, bar and Cancel.",
            tasks,
        ))
        .child(specimen("Ring", "For a toolbar slot.", rings))
        .into_any_element()
}

fn steps(_: &mut Window, _: &mut App) -> AnyElement {
    let list = StepList::new(
        "steps",
        [
            Step::new("Open the repository", StepState::Ok)
                .timing("12 ms")
                .rating("Fast", Tone::Success),
            Step::new("Read status", StepState::Warn)
                .timing("640 ms")
                .rating("Slow", Tone::Warning)
                .detail("Many untracked files."),
            Step::new("Walk history", StepState::Fail)
                .timing("5.2 s")
                .rating("Very slow", Tone::Danger)
                .detail("The commit-graph is missing."),
            Step::new("Measure the watcher", StepState::Running),
            Step::new("Count objects", StepState::Pending),
            Step::new("Live changes", StepState::Skipped),
        ],
    );
    specimen(
        "Step list",
        "Pending and skipped are quiet, running has a spinner; ended steps carry timing, a rating badge and a detail.",
        div().max_w(rems(32.)).child(list),
    )
    .into_any_element()
}

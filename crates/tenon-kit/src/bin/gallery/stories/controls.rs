//! Stories of `tenon_kit::controls`.

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::{
    AnyElement, AnyView, App, AppContext as _, ClickEvent, Context, Entity, IntoElement,
    ParentElement as _, Render, Styled as _, Subscription, Window, div, px, rems,
};
use tenon_kit::controls::{
    ActionButton, ButtonKind, ButtonSize, IconButton, Link, SearchField, SearchSize, Segment,
    Segmented, SegmentedSize, Stepper,
};
use tenon_kit::icons::Ph;

use super::{Story, specimen, stateless, variants};

pub(crate) fn stories() -> Vec<Story> {
    vec![
        Story {
            id: "controls.button",
            section: "Controls",
            title: "Button",
            build: |_, cx| stateless(buttons, cx),
        },
        Story {
            id: "controls.icon-button",
            section: "Controls",
            title: "Icon button",
            build: |_, cx| stateless(icon_buttons, cx),
        },
        Story {
            id: "controls.link",
            section: "Controls",
            title: "Link",
            build: |_, cx| stateless(links, cx),
        },
        Story {
            id: "controls.segmented",
            section: "Controls",
            title: "Segmented",
            build: |_, cx| cx.new(|_| SegmentedDemo::default()).into(),
        },
        Story {
            id: "controls.stepper",
            section: "Controls",
            title: "Stepper",
            build: |_, cx| cx.new(|_| StepperDemo { size: 13 }).into(),
        },
        Story {
            id: "controls.search-field",
            section: "Controls",
            title: "Search field",
            build: |window, cx| -> AnyView { cx.new(|cx| SearchDemo::new(window, cx)).into() },
        },
    ]
}

fn kind_name(kind: ButtonKind) -> &'static str {
    match kind {
        ButtonKind::Primary => "Primary",
        ButtonKind::Outline => "Outline",
        ButtonKind::Ghost => "Ghost",
        ButtonKind::Danger => "Danger",
    }
}

const KINDS: [ButtonKind; 4] = [
    ButtonKind::Primary,
    ButtonKind::Outline,
    ButtonKind::Ghost,
    ButtonKind::Danger,
];

fn buttons(_: &mut Window, _: &mut App) -> AnyElement {
    let kinds = KINDS.iter().fold(variants(), |grid, kind| {
        grid.variant(
            kind_name(*kind),
            ActionButton::new(format!("kind-{}", kind_name(*kind)), "Commit").kind(*kind),
        )
    });
    let sizes = [
        ("Medium (h_8): dialogs", ButtonSize::Medium),
        ("Small (h_6): header", ButtonSize::Small),
        ("XSmall (h_5): in a pane", ButtonSize::XSmall),
    ]
    .into_iter()
    .fold(variants(), |grid, (label, size)| {
        grid.variant(
            label,
            h_flex()
                .gap_2()
                .child(ActionButton::primary("size-primary", "Commit").size(size))
                .child(ActionButton::new("size-outline", "Cancel").size(size))
                .child(ActionButton::ghost("size-ghost", "Skip").size(size)),
        )
    });
    let states = variants()
        .variant("Default", ActionButton::primary("state-default", "Commit"))
        .variant(
            "Disabled",
            ActionButton::primary("state-disabled", "Commit")
                .disabled(true)
                .tooltip("Stage a file first"),
        )
        .variant(
            "Loading",
            ActionButton::primary("state-loading", "Pushing").loading(true),
        )
        .variant(
            "Selected",
            ActionButton::outline("state-selected", "Open in").selected(true),
        )
        .variant(
            "With icon",
            ActionButton::outline("state-icon", "Fetch").icon(Ph::ArrowsClockwise),
        )
        .variant(
            "Danger with icon",
            ActionButton::danger("state-danger", "Discard").icon(Ph::Trash),
        )
        .variant(
            "Disabled outline",
            ActionButton::outline("state-disabled-outline", "Pull").disabled(true),
        )
        .variant(
            "Disabled ghost",
            ActionButton::ghost("state-disabled-ghost", "Skip").disabled(true),
        )
        .variant(
            "Caret (a picker)",
            ActionButton::ghost("state-caret", "Author")
                .xsmall()
                .caret(true),
        )
        .variant(
            "Caret, open",
            ActionButton::outline("state-caret-open", "Branch: main")
                .xsmall()
                .caret(true)
                .selected(true),
        );
    v_flex()
        .w_full()
        .child(specimen(
            "Presets",
            "Primary for the one action a view is about, outline for the rest, ghost in toolbars, danger for what destroys work. A text action is a Link.",
            kinds,
        ))
        .child(specimen(
            "Sizes",
            "Medium is the default; small in headers, xsmall for buttons that live inside a pane.",
            sizes,
        ))
        .child(specimen("States", "", states))
        .into_any_element()
}

fn links(_: &mut Window, _: &mut App) -> AnyElement {
    let nothing = |_: &ClickEvent, _: &mut Window, _: &mut App| {};
    let sentence = |id: &'static str| {
        h_flex()
            .gap_1()
            .child("tenon sets its own default, or")
            .child(Link::new(id, "look again").on_click(nothing))
            .child("later.")
    };
    v_flex()
        .w_full()
        .child(specimen(
            "Link",
            "Text in the link color that does something. It takes its parent's text size; a chevron marks a link that opens another page, and turns down on a link that shows something in place while it is open. Hover underlines it, Tab reaches it.",
            variants()
                .variant("Default", Link::new("link-default", "Look again").on_click(nothing))
                .variant(
                    "With a chevron",
                    Link::new("link-chevron", "Open licenses")
                        .chevron()
                        .on_click(nothing),
                )
                .variant(
                    "Disclosure, closed",
                    Link::new("link-closed", "Show details")
                        .disclosure(false)
                        .on_click(nothing),
                )
                .variant(
                    "Disclosure, open",
                    Link::new("link-open", "Hide details")
                        .disclosure(true)
                        .on_click(nothing),
                )
                .variant(
                    "Disabled",
                    Link::new("link-disabled", "Look again")
                        .disabled(true)
                        .on_click(nothing),
                ),
        ))
        .child(specimen(
            "Inside a sentence",
            "The same link in a text_xs footer and a text_sm line.",
            variants()
                .columns(2)
                .variant("text_xs footer", div().text_xs().child(sentence("link-xs")))
                .variant("text_sm line", div().text_sm().child(sentence("link-sm"))),
        ))
        .into_any_element()
}

gpui_kit::actions!(gallery_controls, [Refresh]);

fn icon_buttons(_: &mut Window, _: &mut App) -> AnyElement {
    let sizes = [
        ("XSmall (default)", ButtonSize::XSmall),
        ("Small", ButtonSize::Small),
        ("Medium", ButtonSize::Medium),
    ]
    .into_iter()
    .fold(variants(), |grid, (label, size)| {
        grid.variant(
            label,
            IconButton::new(format!("size-{label}"), Ph::Copy, "Copy").size(size),
        )
    });
    let states = variants()
        .variant(
            "Ghost",
            IconButton::new("ib-ghost", Ph::GitBranch, "Branches"),
        )
        .variant(
            "Outline",
            IconButton::new("ib-outline", Ph::Plus, "New branch").kind(ButtonKind::Outline),
        )
        .variant(
            "Danger",
            IconButton::new("ib-danger", Ph::Trash, "Delete").kind(ButtonKind::Danger),
        )
        .variant(
            "Selected (toggle on)",
            IconButton::new("ib-selected", Ph::SidebarSimple, "Hide sidebar")
                .small()
                .selected(true),
        )
        .variant(
            "With a dot (filters apply while hidden)",
            IconButton::new("ib-dot", Ph::Funnel, "Show filters")
                .small()
                .dot(true),
        )
        .variant(
            "Disabled",
            IconButton::new("ib-disabled", Ph::ArrowUp, "Push").disabled(true),
        )
        .variant(
            "Loading",
            IconButton::new("ib-loading", Ph::ArrowsClockwise, "Refreshing")
                .small()
                .loading(true),
        );
    v_flex()
        .w_full()
        .child(specimen(
            "Sizes",
            "Ghost and extra small by default. The label is required: it is the tooltip (hover to see) and the accessible name.",
            sizes,
        ))
        .child(specimen("Kinds and states", "", states))
        .child(specimen(
            "Tooltip with a key binding",
            "tooltip_action shows the action's shortcut in the tooltip (when one is bound in the context); accessible_label names the button apart from its tooltip.",
            variants()
                .variant(
                    "IconButton",
                    IconButton::new("ib-action", Ph::ArrowsClockwise, "Refresh")
                        .tooltip_action("Refresh the repository", &Refresh, None)
                        .accessible_label("Refresh"),
                )
                .variant(
                    "ActionButton",
                    ActionButton::new("ab-action", "Refresh")
                        .tooltip_action("Refresh the repository", &Refresh, None)
                        .accessible_label("Refresh repository"),
                ),
        ))
        .into_any_element()
}

#[derive(Default)]
struct SegmentedDemo {
    theme: usize,
    view: usize,
    mode: usize,
    compact: usize,
    wide: usize,
    counted: usize,
}

impl Render for SegmentedDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let set = move |field: fn(&mut SegmentedDemo) -> &mut usize| {
            let entity = entity.clone();
            move |index: usize, _: &mut Window, cx: &mut App| {
                entity.update(cx, |this, cx| {
                    *field(this) = index;
                    cx.notify();
                })
            }
        };
        let text = [
            Segment::new("System"),
            Segment::new("Light"),
            Segment::new("Dark"),
        ];
        let view = [
            Segment::new("Unified").icon(Ph::Rows),
            Segment::new("Side by side").icon(Ph::Columns),
        ];
        let icons = [
            Segment::new("List").icon(Ph::List).icon_only(),
            Segment::new("Tree").icon(Ph::TreeStructure).icon_only(),
        ];
        let compact = [
            Segment::new("Fit"),
            Segment::new("100%"),
            Segment::new("200%"),
        ];
        let wide = [Segment::new("Local Changes"), Segment::new("All Commits")];
        let counted = [
            Segment::new("Branches").count(12),
            Segment::new("Tags").count(148),
            Segment::new("Stashes").count(0),
        ];
        let disabled = [
            Segment::new("Merge"),
            Segment::new("Squash").disabled(true),
            Segment::new("Rebase"),
        ];
        v_flex()
            .w_full()
            .child(specimen(
                "Standard",
                "Text segments; the selected one is raised.",
                variants()
                    .variant(
                        "Theme",
                        Segmented::new("seg-theme", text.clone())
                            .selected(self.theme)
                            .on_change(set(|this| &mut this.theme)),
                    )
                    .variant(
                        "With icons",
                        Segmented::new("seg-view", view)
                            .selected(self.view)
                            .on_change(set(|this| &mut this.view)),
                    )
                    .variant(
                        "Icon only (tooltips)",
                        Segmented::new("seg-icons", icons)
                            .selected(self.mode)
                            .on_change(set(|this| &mut this.mode)),
                    )
                    .variant(
                        "With counts (References)",
                        Segmented::new("seg-counts", counted)
                            .selected(self.counted)
                            .on_change(set(|this| &mut this.counted)),
                    ),
            ))
            .child(specimen(
                "Small",
                "For bars inside a pane (previews, tables).",
                variants().variant(
                    "Small",
                    Segmented::new("seg-compact", compact)
                        .size(SegmentedSize::Small)
                        .selected(self.compact)
                        .on_change(set(|this| &mut this.compact)),
                ),
            ))
            .child(specimen(
                "Full width and disabled",
                "Segments share the width they are given. A disabled segment cannot be picked.",
                variants()
                    .columns(2)
                    .variant(
                        "Full width",
                        Segmented::new("seg-wide", wide)
                            .full_width(true)
                            .selected(self.wide)
                            .on_change(set(|this| &mut this.wide)),
                    )
                    .variant(
                        "A disabled segment",
                        Segmented::new("seg-one-disabled", disabled.clone()),
                    )
                    .variant(
                        "Everything disabled",
                        Segmented::new("seg-disabled", disabled)
                            .selected(2)
                            .disabled(true),
                    ),
            ))
    }
}

struct StepperDemo {
    size: i32,
}

impl Render for StepperDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let size = self.size;
        let stepper = move |id: &'static str| {
            let entity = entity.clone();
            Stepper::new(
                id,
                size,
                "Decrease code font size",
                "Increase code font size",
            )
            .value_label("Code font size")
            .range(9, 24)
            .on_change(move |value, _, cx| {
                entity.update(cx, |this, cx| {
                    this.size = value;
                    cx.notify();
                })
            })
        };
        v_flex().w_full().child(specimen(
            "Stepper",
            "A number with minus and plus, kept within its range (9 to 24 here); a button at an end is dimmed. All three share one value.",
            variants()
                .variant("Code font size", stepper("stepper-a"))
                .variant("Disabled", stepper("stepper-b").disabled(true))
                .variant(
                    "Step 5, range 0 to 100",
                    Stepper::new("stepper-c", size * 4, "Decrease", "Increase")
                        .range(0, 100)
                        .step(5),
                ),
        ))
    }
}

struct SearchDemo {
    plain: Entity<InputState>,
    hint: Entity<InputState>,
    standard: Entity<InputState>,
    borderless: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl SearchDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let make = |window: &mut Window, cx: &mut Context<Self>, placeholder: &'static str| {
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        };
        let plain = make(window, cx, "Filter branches");
        let hint = make(window, cx, "Search commits");
        let standard = make(window, cx, "Search licenses");
        let borderless = make(window, cx, "Filter authors");
        // The hint depends on the text, so the page redraws when it changes.
        let subscriptions = [&plain, &hint, &standard, &borderless]
            .into_iter()
            .map(|state| {
                cx.subscribe(state, |_, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                })
            })
            .collect();
        Self {
            plain,
            hint,
            standard,
            borderless,
            _subscriptions: subscriptions,
        }
    }
}

impl Render for SearchDemo {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        v_flex().w_full().child(specimen(
            "Search field",
            "Type to see the clear button; the shortcut hint shows while the field is empty.",
            variants()
                .columns(2)
                .variant(
                    "Small, fixed width (16rem)",
                    SearchField::new(&self.plain, "Filter branches").width(rems(16.)),
                )
                .variant(
                    "Small, with a shortcut hint",
                    SearchField::new(&self.hint, "Search commits")
                        .width(rems(16.))
                        .hint("Ctrl+F"),
                )
                .variant(
                    "Medium size, fills the cell",
                    SearchField::new(&self.standard, "Search licenses").size(SearchSize::Medium),
                )
                .variant(
                    "Borderless, in a bar",
                    SearchField::new(&self.borderless, "Filter authors")
                        .borderless()
                        .width(px(240.)),
                )
                .variant(
                    "Disabled",
                    SearchField::new(&self.plain, "Filter branches")
                        .width(rems(16.))
                        .disabled(true),
                ),
        ))
    }
}

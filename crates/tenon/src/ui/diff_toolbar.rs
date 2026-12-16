//! The toolbar in the header above a diff: the stage buttons (Local Changes), the change
//! arrows with their position, the layout switch, the Options popover and the file's `···`
//! menu. What does not apply is left out, and the labels give way to icons as the pane
//! narrows (`crate::diff_toolbar`). The options live in [`diff_settings`], shared by every
//! diff in the window.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use gpui_kit::base::PopoverState;
use gpui_kit::component::{
    ActiveTheme as _, ElementExt as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    diff::DiffState,
};
use gpui_kit::{
    Anchor, AnyElement, App, ClickEvent, Context, Div, Entity, IntoElement, ParentElement as _,
    Render, Styled as _, Subscription, Window, div,
};
use tenon_kit::code::{ChangeNav, StageGroup};
use tenon_kit::controls::{ActionButton, IconButton, Link, Segment, Segmented, Stepper};
use tenon_kit::form::{OptionRow, OptionsPanel, SwitchRow};
use tenon_kit::menu::{DropdownMenu as _, Menu, Popover};

use super::diff_settings;
use super::diff_view::{DiffKeys, KEY_CONTEXT, KeysState, NextChange, PreviousChange};
use super::icons::Ph;
use crate::diff_toolbar::{Controls, Density, LayoutControl, PaneKind, StageLabel, stage_label};
use crate::i18n::fl;

/// A button's handler.
pub(super) type Click = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The stage buttons of a file in Local Changes.
pub(super) struct StageSpec {
    /// The file is in the staged list: the buttons unstage.
    pub(super) staged: bool,
    /// How many lines are selected in the diff.
    pub(super) selected: usize,
    pub(super) on_stage: Click,
    /// Discarding, for unstaged changes only.
    pub(super) on_discard: Option<Click>,
}

/// What a header's toolbar has, made once per draw.
pub(super) struct DiffToolbar {
    state: Entity<DiffState>,
    keys: DiffKeys,
    kind: PaneKind,
    stage: Option<StageSpec>,
    menu: Option<Rc<dyn Fn() -> Menu>>,
}

impl DiffToolbar {
    pub(super) fn new(state: &Entity<DiffState>, keys: &DiffKeys) -> Self {
        Self {
            state: state.clone(),
            keys: keys.clone(),
            kind: PaneKind::Text,
            stage: None,
            menu: None,
        }
    }

    /// What the pane under the header shows.
    pub(super) fn kind(mut self, kind: PaneKind) -> Self {
        self.kind = kind;
        self
    }

    pub(super) fn stage(mut self, stage: StageSpec) -> Self {
        self.stage = Some(stage);
        self
    }

    /// The `···` menu, built when it opens.
    pub(super) fn menu(mut self, menu: impl Fn() -> Menu + 'static) -> Self {
        self.menu = Some(Rc::new(menu));
        self
    }

    /// The groups of buttons, in order; each is drawn apart from the next by a divider.
    pub(super) fn groups<V: 'static>(self, cx: &mut Context<V>) -> Vec<AnyElement> {
        let density = Density::of(self.keys.header_width());
        let controls = Controls::of(self.kind);
        let mut groups = Vec::new();
        if let Some(stage) = &self.stage {
            groups.push(stage_group(stage, self.kind, density).into_any_element());
        }
        if controls.navigation {
            groups.push(self.keys.nav(&self.state, cx).into_any_element());
        }
        if controls.layout || controls.options {
            let mut group = gpui_kit::component::h_flex().gap_1().items_center();
            if controls.layout && density.layout != LayoutControl::InOptions {
                group = group.child(layout_switch(
                    density.layout == LayoutControl::Labelled,
                    diff_settings::get(cx).side_by_side,
                ));
            }
            if controls.options {
                group = group.child(options(density, cx.theme().muted_foreground));
            }
            groups.push(group.into_any_element());
        }
        if let Some(menu) = self.menu {
            groups.push(more_button(menu).into_any_element());
        }
        groups
    }
}

/// `element` (the header) with its width recorded in `keys`.
pub(super) fn measured(keys: &DiffKeys, element: impl IntoElement) -> Div {
    let keys = keys.clone();
    div()
        .w_full()
        .flex_none()
        .child(element)
        .on_prepaint(move |bounds, window, _| keys.set_header_width(bounds.size.width, window))
}

fn stage_group(stage: &StageSpec, kind: PaneKind, density: Density) -> StageGroup {
    let text = kind == PaneKind::Text;
    let label = match (stage_label(text, stage.selected), stage.staged) {
        (StageLabel::File, false) => fl!("diff-stage-file"),
        (StageLabel::File, true) => fl!("diff-unstage-file"),
        (StageLabel::Lines(count), false) => fl!("diff-stage-lines-count", count = count),
        (StageLabel::Lines(count), true) => fl!("diff-unstage-lines-count", count = count),
    };
    let on_stage = stage.on_stage.clone();
    let mut group = StageGroup::new("diff-stage", label)
        .icon(if stage.staged { Ph::Minus } else { Ph::Plus })
        .compact(!density.labels)
        .selection(if text { Some(stage.selected) } else { None })
        .on_stage(move |event, window, cx| on_stage(event, window, cx));
    if text && stage.selected > 0 {
        group = group.tooltip_action(
            if stage.staged {
                fl!("diff-unstage-lines")
            } else {
                fl!("diff-stage-lines")
            },
            &super::local_changes::StageLines,
            Some(KEY_CONTEXT),
        );
    }
    if let Some(discard) = stage.on_discard.clone() {
        group = group.discard(fl!("diff-hunk-discard"), move |event, window, cx| {
            discard(event, window, cx)
        });
        if text && stage.selected > 0 {
            group = group.discard_tooltip(
                fl!("diff-discard-lines"),
                &super::local_changes::DiscardLines,
                Some(KEY_CONTEXT),
            );
        }
    }
    group
}

fn layout_switch(labels: bool, side_by_side: bool) -> impl IntoElement {
    Segmented::new(
        "diff-layout",
        [
            Segment::new(fl!("diff-unified")).icon(Ph::Rows),
            Segment::new(fl!("diff-side-by-side")).icon(Ph::Columns),
        ],
    )
    .small()
    .labels(labels)
    .selected(usize::from(side_by_side))
    .on_change(|index, _, cx| diff_settings::update(cx, |p| p.side_by_side = index == 1))
}

fn options(density: Density, muted: gpui_kit::Hsla) -> impl IntoElement {
    let content = move |_: &mut PopoverState, _: &mut Window, cx: &mut Context<PopoverState>| {
        options_panel(density, cx)
    };
    if density.labels {
        Popover::new("diff-options")
            .anchor(Anchor::TopRight)
            .trigger(
                ActionButton::ghost("diff-options-button", fl!("diff-options"))
                    .small()
                    .icon_color(muted)
                    .icon(Ph::SlidersHorizontal),
            )
            .p_0()
            .content(content)
            .into_any_element()
    } else {
        Popover::new("diff-options")
            .anchor(Anchor::TopRight)
            .trigger(
                IconButton::new(
                    "diff-options-button",
                    Ph::SlidersHorizontal,
                    fl!("diff-options"),
                )
                .small(),
            )
            .p_0()
            .content(content)
            .into_any_element()
    }
}

fn options_panel(density: Density, cx: &App) -> OptionsPanel {
    let preferences = diff_settings::get(cx);
    let entire = preferences.entire_file;
    let switch = |id: &'static str,
                  icon: Ph,
                  label: String,
                  hint: String,
                  checked: bool,
                  change: fn(&mut crate::settings::DiffPreferences, bool)| {
        SwitchRow::new(id, label)
            .icon(icon)
            .description(hint)
            .checked(checked)
            .small()
            .on_change(move |checked, _, cx| diff_settings::update(cx, |p| change(p, checked)))
    };
    let mut panel = OptionsPanel::new(fl!("diff-options-title"))
        .note(fl!("diff-options-scope"))
        .child(switch(
            "diff-opt-whitespace",
            Ph::Paragraph,
            fl!("diff-ignore-whitespace"),
            fl!("diff-ignore-whitespace-hint"),
            preferences.ignore_whitespace,
            |p, on| p.ignore_whitespace = on,
        ))
        .child(switch(
            "diff-opt-entire",
            Ph::FileText,
            fl!("diff-entire-file"),
            fl!("diff-entire-file-hint"),
            entire,
            |p, on| p.entire_file = on,
        ))
        .child(switch(
            "diff-opt-wrap",
            Ph::ArrowUDownLeft,
            fl!("diff-wrap-lines"),
            fl!("diff-wrap-lines-hint"),
            preferences.wrap_lines,
            |p, on| p.wrap_lines = on,
        ))
        .child(
            OptionRow::new(fl!("diff-context-label"))
                .icon(Ph::ArrowsOutLineVertical)
                .description(if entire {
                    fl!("diff-context-hint-entire")
                } else {
                    fl!("diff-context-hint")
                })
                .disabled(entire)
                .control(
                    Stepper::new(
                        "diff-context",
                        i32::try_from(preferences.context_lines).unwrap_or(i32::MAX),
                        fl!("diff-less-context"),
                        fl!("diff-more-context"),
                    )
                    .range(0, 50)
                    .disabled(entire)
                    .on_change(|value, _, cx| {
                        diff_settings::update(cx, |p| {
                            p.context_lines = u32::try_from(value).unwrap_or(0)
                        })
                    }),
                ),
        );
    if density.layout == LayoutControl::InOptions {
        panel = panel.child(
            OptionRow::new(fl!("diff-layout"))
                .icon(Ph::Columns)
                .control(
                    Segmented::new(
                        "diff-layout",
                        [
                            Segment::new(fl!("diff-unified")).icon(Ph::Rows).icon_only(),
                            Segment::new(fl!("diff-side-by-side"))
                                .icon(Ph::Columns)
                                .icon_only(),
                        ],
                    )
                    .small()
                    .selected(usize::from(preferences.side_by_side))
                    .on_change(|index, _, cx| {
                        diff_settings::update(cx, |p| p.side_by_side = index == 1)
                    }),
                ),
        );
    }
    panel.footer(
        fl!("diff-options-saved"),
        Link::new("diff-options-reset", fl!("diff-options-reset")).on_click(|_, _, cx| {
            diff_settings::update(cx, |p| {
                let defaults = crate::settings::DiffPreferences::default();
                p.ignore_whitespace = defaults.ignore_whitespace;
                p.entire_file = defaults.entire_file;
                p.wrap_lines = defaults.wrap_lines;
                p.context_lines = defaults.context_lines;
            })
        }),
    )
}

fn more_button(menu: Rc<dyn Fn() -> Menu>) -> impl IntoElement {
    let label = fl!("diff-more-actions");
    Button::new("diff-more")
        .ghost()
        .small()
        .icon(Ph::DotsThree)
        .accessibility_label(label.clone())
        .tooltip(label)
        .dropdown_menu_with_anchor(Anchor::TopRight, move |popup, window, cx| {
            menu().build(popup, window, cx)
        })
}

/// The change arrows and the position between them. A view of its own that watches the
/// diff, so moving through the changes redraws only these.
pub(super) struct DiffNav {
    state: Entity<DiffState>,
    keys: Weak<RefCell<KeysState>>,
    _observe: Subscription,
}

impl DiffNav {
    pub(super) fn new(state: &Entity<DiffState>, keys: &DiffKeys, cx: &mut Context<Self>) -> Self {
        Self {
            state: state.clone(),
            keys: keys.downgrade(),
            _observe: cx.observe(state, |_, _, cx| cx.notify()),
        }
    }
}

impl Render for DiffNav {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let keys = DiffKeys::upgrade(&self.keys);
        let position = keys
            .as_ref()
            .and_then(|keys| keys.position(self.state.read(cx)));
        let button = |id: &'static str, icon: Ph, label: String, forward: bool| {
            let (state, keys) = (self.state.clone(), keys.clone());
            let button = IconButton::new(id, icon, label.clone())
                .small()
                .icon_color(cx.theme().muted_foreground);
            let button = if forward {
                button.tooltip_action(label, &NextChange, Some(KEY_CONTEXT))
            } else {
                button.tooltip_action(label, &PreviousChange, Some(KEY_CONTEXT))
            };
            button.on_click(move |_, window, cx| {
                if let Some(keys) = &keys {
                    keys.step_change(forward, &state, window, cx);
                }
            })
        };
        let nav = ChangeNav::new(
            "diff-change-nav",
            button(
                "previous-change",
                Ph::ArrowUp,
                fl!("diff-previous-change"),
                false,
            ),
            button("next-change", Ph::ArrowDown, fl!("diff-next-change"), true),
        );
        match position {
            Some((current, total)) => nav.position(
                fl!("diff-change-position", current = current, total = total),
                fl!(
                    "diff-change-position-label",
                    current = current,
                    total = total
                ),
            ),
            None => nav,
        }
    }
}

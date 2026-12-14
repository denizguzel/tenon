//! How diffs are shown, shared by every diff in the window and saved in the settings:
//! whitespace, context lines, side by side, line wrapping.

use std::sync::atomic::{AtomicU32, Ordering};

use gpui_kit::component::diff::DiffChangeIndicator;
use gpui_kit::{App, Global};
use tenon_model::DiffOptions;

use crate::settings::DiffPreferences;

/// The fewest and most unchanged lines shown around a change.
const CONTEXT_RANGE: (u32, u32) = (0, 50);

/// Context lines that show a whole file (more than any file git diffs as text; a
/// larger number risks overflowing git's `int` arithmetic).
const ENTIRE_FILE_CONTEXT: u32 = 1_000_000;

/// The unchanged lines shown around a change as last set, `u32::MAX` for the entire file.
/// Views load every diff with the whole file as context and cut it down themselves
/// ([`shown_context`]), so the rest of the file can be expanded without asking again.
static SHOWN_CONTEXT: AtomicU32 = AtomicU32::new(3);

fn remember(preferences: &DiffPreferences) {
    let shown = if preferences.entire_file {
        u32::MAX
    } else {
        preferences.context_lines
    };
    SHOWN_CONTEXT.store(shown, Ordering::Relaxed);
}

/// The unchanged lines the diffs show around each change, `None` for the entire file.
pub(crate) fn shown_context() -> Option<usize> {
    match SHOWN_CONTEXT.load(Ordering::Relaxed) {
        u32::MAX => None,
        lines => Some(lines as usize),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DiffSettings(pub(crate) DiffPreferences);

impl Global for DiffSettings {}

pub(crate) fn init(preferences: DiffPreferences, cx: &mut App) {
    crate::commits::set_date_format(preferences.date_style, preferences.clock_style);
    remember(&preferences);
    cx.set_global(DiffSettings(preferences));
}

pub(crate) fn get(cx: &App) -> DiffPreferences {
    cx.try_global::<DiffSettings>()
        .map(|settings| settings.0)
        .unwrap_or_default()
}

/// Changes the settings; views observing [`DiffSettings`] reload their diffs.
pub(crate) fn update(cx: &mut App, change: impl FnOnce(&mut DiffPreferences)) {
    let mut preferences = get(cx);
    change(&mut preferences);
    preferences.context_lines = preferences
        .context_lines
        .clamp(CONTEXT_RANGE.0, CONTEXT_RANGE.1);
    crate::commits::set_date_format(preferences.date_style, preferences.clock_style);
    remember(&preferences);
    cx.set_global(DiffSettings(preferences));
}

/// How diffs mark changed lines: `+` and `−`, or only by their color.
pub(crate) fn change_indicator(cx: &App) -> DiffChangeIndicator {
    if get(cx).change_signs {
        DiffChangeIndicator::Signs
    } else {
        DiffChangeIndicator::None
    }
}

/// What to load a diff with: always the whole file as context, which the diff view folds
/// to the preferred context and lets the user expand step by step.
pub(crate) fn options(cx: &App) -> DiffOptions {
    DiffOptions {
        context_lines: ENTIRE_FILE_CONTEXT,
        ignore_whitespace: get(cx).ignore_whitespace,
    }
}

/// The button that shows changed files as a list or as a folder tree.
pub(crate) fn tree_toggle(id: &'static str, cx: &App) -> gpui_kit::component::button::Button {
    use gpui_kit::component::{Sizable as _, button::ButtonVariants as _};
    let tree = get(cx).changes_tree;
    let label = if tree {
        crate::i18n::fl!("changes-view-list")
    } else {
        crate::i18n::fl!("changes-view-tree")
    };
    gpui_kit::component::button::Button::new(id)
        .ghost()
        .xsmall()
        .icon(if tree {
            super::icons::Ph::TreeStructure
        } else {
            super::icons::Ph::List
        })
        .accessibility_label(label.clone())
        .tooltip(label)
        .on_click(move |_, _, cx| update(cx, |p| p.changes_tree = !tree))
}

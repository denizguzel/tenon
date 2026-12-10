//! How diffs are shown, shared by every diff in the window and saved in the settings:
//! whitespace, context lines, side by side, line wrapping.

use gpui_kit::component::diff::DiffChangeIndicator;
use gpui_kit::{App, Global};
use tenon_model::DiffOptions;

use crate::settings::DiffPreferences;

/// The fewest and most unchanged lines shown around a change.
const CONTEXT_RANGE: (u32, u32) = (0, 50);

/// Context lines that show a whole file (more than any file git diffs as text; a
/// larger number risks overflowing git's `int` arithmetic).
const ENTIRE_FILE_CONTEXT: u32 = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DiffSettings(pub(crate) DiffPreferences);

impl Global for DiffSettings {}

pub(crate) fn init(preferences: DiffPreferences, cx: &mut App) {
    crate::commits::set_date_format(preferences.date_style, preferences.clock_style);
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

pub(crate) fn options(cx: &App) -> DiffOptions {
    let preferences = get(cx);
    DiffOptions {
        context_lines: if preferences.entire_file {
            ENTIRE_FILE_CONTEXT
        } else {
            preferences.context_lines
        },
        ignore_whitespace: preferences.ignore_whitespace,
    }
}

//! The one diff component: every diff in the window (Local Changes, History's Changes
//! tab, file history, Compare) is drawn by [`diff`] with the shared preferences applied,
//! and offers the same [`toolbar`]: previous/next change, whitespace, context lines,
//! entire file, wrapping and side by side. The options live in [`diff_settings`], so a
//! change in one view shows in all of them.

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    diff::{Diff, DiffFile, DiffMode, DiffState},
    h_flex,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _,
    Styled as _, div,
};
use tenon_model::DiffOptions;

use super::diff_settings;
use crate::i18n::fl;
use crate::ui::icons::Ph;

/// A diff of `state` with the preferences applied: change signs, syntax highlighting
/// and wrapping. File headers are hidden; the views name the file themselves.
pub(super) fn diff(state: &Entity<DiffState>, cx: &App) -> Diff {
    let preferences = diff_settings::get(cx);
    Diff::new(state)
        .change_indicator(diff_settings::change_indicator(cx))
        .syntax_highlight(preferences.syntax_highlight)
        .soft_wrap(preferences.wrap_lines)
        .header_visible(false)
        .size_full()
}

/// The display mode the preferences ask for.
pub(super) fn mode(cx: &App) -> DiffMode {
    if diff_settings::get(cx).side_by_side {
        DiffMode::Split
    } else {
        DiffMode::Unified
    }
}

/// A new, empty diff state in the preferred mode, showing every line git supplies.
pub(super) fn new_state<V: 'static>(cx: &mut Context<V>) -> Entity<DiffState> {
    let mode = mode(cx);
    cx.new(|cx| {
        DiffState::new(Vec::<DiffFile>::new(), cx)
            .with_mode(mode)
            // git already cut the context to the preference (or the whole file); the kit
            // would fold it again to its own three lines.
            .with_context_lines(None)
    })
}

/// Follows a preference change: switches the display mode in place, and returns whether
/// the diff has to be loaded again because the options git diffs with changed.
pub(super) fn follow_settings(
    state: &Entity<DiffState>,
    options: &mut DiffOptions,
    cx: &mut App,
) -> bool {
    sync_mode(state, cx);
    let current = diff_settings::options(cx);
    if current == *options {
        return false;
    }
    *options = current;
    true
}

/// Switches `state` to the preferred display mode if it is not in it.
pub(super) fn sync_mode(state: &Entity<DiffState>, cx: &mut App) {
    let mode = mode(cx);
    if state.read(cx).mode() != mode {
        state.update(cx, |state, cx| state.set_mode(mode, cx));
    }
}

/// The header row above a diff: `title` on the left, then `actions` (e.g. staging
/// selected lines) and the [`toolbar`] on the right.
pub(super) fn header<V: 'static>(
    title: impl IntoElement,
    actions: Option<AnyElement>,
    state: &Entity<DiffState>,
    cx: &mut Context<V>,
) -> impl IntoElement {
    let theme = cx.theme();
    h_flex()
        .flex_none()
        .h_7()
        .px_2()
        .gap_1p5()
        .border_b_1()
        .border_color(theme.border)
        .bg(theme.background)
        .child(h_flex().flex_1().min_w_0().gap_1p5().child(title))
        .children(actions)
        .child(toolbar(state, cx))
}

/// The diff options as icon buttons. They change the shared preferences; the views
/// follow through [`follow_settings`].
pub(super) fn toolbar<V: 'static>(state: &Entity<DiffState>, cx: &mut Context<V>) -> AnyElement {
    let preferences = diff_settings::get(cx);
    let button = |id: &'static str, icon: Ph, tooltip: String| {
        Button::new(id).ghost().xsmall().icon(icon).tooltip(tooltip)
    };
    let previous = state.clone();
    let next = state.clone();
    h_flex()
        .flex_none()
        .gap_0p5()
        .child(
            button("previous-change", Ph::ArrowUp, fl!("diff-previous-change")).on_click(
                move |_, _, cx| previous.update(cx, |state, cx| state.previous_change(cx)),
            ),
        )
        .child(
            button("next-change", Ph::ArrowDown, fl!("diff-next-change"))
                .on_click(move |_, _, cx| next.update(cx, |state, cx| state.next_change(cx))),
        )
        .child(div().w_1())
        .child(
            button("whitespace", Ph::Paragraph, fl!("diff-ignore-whitespace"))
                .toggled(preferences.ignore_whitespace)
                .on_click(|_, _, cx| {
                    diff_settings::update(cx, |diff| {
                        diff.ignore_whitespace = !diff.ignore_whitespace;
                    });
                }),
        )
        .child(
            button(
                "less-context",
                Ph::ArrowsInLineVertical,
                fl!("diff-less-context"),
            )
            .disabled(preferences.entire_file)
            .on_click(|_, _, cx| {
                diff_settings::update(cx, |diff| {
                    diff.context_lines = diff.context_lines.saturating_sub(1);
                });
            }),
        )
        .child(
            button(
                "more-context",
                Ph::ArrowsOutLineVertical,
                fl!("diff-more-context"),
            )
            .disabled(preferences.entire_file)
            .on_click(|_, _, cx| diff_settings::update(cx, |diff| diff.context_lines += 1)),
        )
        .child(
            button("entire-file", Ph::FileText, fl!("diff-entire-file"))
                .toggled(preferences.entire_file)
                .on_click(|_, _, cx| {
                    diff_settings::update(cx, |diff| diff.entire_file = !diff.entire_file);
                }),
        )
        .child(
            button("wrap", Ph::ArrowUDownLeft, fl!("diff-wrap-lines"))
                .toggled(preferences.wrap_lines)
                .on_click(|_, _, cx| {
                    diff_settings::update(cx, |diff| diff.wrap_lines = !diff.wrap_lines);
                }),
        )
        .child(
            button("split", Ph::Columns, fl!("diff-side-by-side"))
                .toggled(preferences.side_by_side)
                .on_click(|_, _, cx| {
                    diff_settings::update(cx, |diff| diff.side_by_side = !diff.side_by_side);
                }),
        )
        .into_any_element()
}

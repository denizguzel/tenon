//! The one diff component: every diff in the window (Local Changes, History's Changes
//! tab, file history, Compare) is drawn by [`diff`] with the shared preferences applied,
//! and offers the same [`toolbar`]: previous/next change, whitespace, context lines,
//! entire file, wrapping and side by side. The options live in [`diff_settings`], so a
//! change in one view shows in all of them.

use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    diff::{Diff, DiffFile, DiffFileStatus, DiffMode, DiffState},
    h_flex,
    menu::{DropdownMenu as _, PopupMenuItem},
    tooltip::Tooltip,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, ElementId, Entity, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div,
    prelude::FluentBuilder as _,
};
use tenon_model::DiffOptions;

use super::diff_settings;
use crate::i18n::fl;
use crate::ui::icons::Ph;

/// A diff of `state` with the preferences applied: change signs, syntax highlighting
/// and wrapping. File headers are hidden; the views name the file themselves.
pub(super) fn diff(state: &Entity<DiffState>, cx: &App) -> Diff {
    let preferences = diff_settings::get(cx);
    let toggle_state = state.clone();
    Diff::new(state)
        .change_indicator(diff_settings::change_indicator(cx))
        .syntax_highlight(preferences.syntax_highlight)
        .soft_wrap(preferences.wrap_lines)
        .header_visible(false)
        // Views with several files show the headers; the whole row opens and folds its
        // file, not only the kit's chevron.
        .render_header(move |file, _, cx| file_header(file, &toggle_state, cx))
        .size_full()
}

fn file_header(file: &DiffFile, state: &Entity<DiffState>, cx: &App) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    let name: String = match (file.original_path(), file.modified_path()) {
        (Some(old), Some(new)) if old != new => format!("{old} \u{2192} {new}"),
        _ => file.path().to_string(),
    };
    let status = match file.status() {
        DiffFileStatus::Added => Some(fl!("change-added")),
        DiffFileStatus::Deleted => Some(fl!("change-deleted")),
        _ => None,
    };
    let path = file.path().clone();
    let state = state.clone();
    h_flex()
        .id(ElementId::Name(format!("file-header:{path}").into()))
        .w_full()
        .min_w_0()
        .gap_2()
        .cursor_pointer()
        .on_click(move |_, _, cx| {
            // The pinned copy of an open file's header lies over the header itself; only
            // the top one may toggle, or the two clicks cancel out.
            cx.stop_propagation();
            state.update(cx, |state, cx| {
                let collapsed = state.is_file_collapsed(&path);
                state.set_file_collapsed(&path, !collapsed, cx);
            });
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_medium()
                .child(name),
        )
        .when(
            // A whole file shown for reference or with conflict markers has no counts.
            !matches!(
                file.status(),
                DiffFileStatus::Unchanged | DiffFileStatus::Conflicted
            ),
            |this| {
                this.child(div().flex_none().text_xs().text_color(muted).child(format!(
                    "+{} \u{2212}{}",
                    file.additions(),
                    file.deletions()
                )))
            },
        )
        .children(status.map(|status| div().flex_none().text_xs().text_color(muted).child(status)))
        .into_any_element()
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
/// selected lines) and the [`toolbar`] on the right, each group set apart by a divider.
pub(super) fn header<V: 'static>(
    title: impl IntoElement,
    actions: Option<AnyElement>,
    state: &Entity<DiffState>,
    cx: &mut Context<V>,
) -> impl IntoElement {
    let theme = cx.theme();
    let border = theme.border;
    h_flex()
        .flex_none()
        .h_7()
        .px_2()
        .gap_1p5()
        .border_b_1()
        .border_color(border)
        .bg(theme.background)
        .child(h_flex().flex_1().min_w_0().gap_1p5().child(title))
        .when_some(actions, |this, actions| {
            this.child(actions).child(divider(border))
        })
        .child(toolbar(state, cx))
}

/// The thin line between groups of toolbar buttons.
fn divider(color: Hsla) -> impl IntoElement {
    div().flex_none().w_px().h_4().mx_0p5().bg(color)
}

/// The diff options in three groups: moving between changes, a View menu with what the
/// diff shows, and unified or side by side as a segment. They change the shared
/// preferences; the views follow through [`follow_settings`].
pub(super) fn toolbar<V: 'static>(state: &Entity<DiffState>, cx: &mut Context<V>) -> AnyElement {
    let theme = cx.theme().clone();
    let preferences = diff_settings::get(cx);
    let button = |id: &'static str, icon: Ph, tooltip: String| {
        Button::new(id).ghost().xsmall().icon(icon).tooltip(tooltip)
    };
    let previous = state.clone();
    let next = state.clone();
    let view = Button::new("diff-view")
        .ghost()
        .xsmall()
        .icon(Ph::Eye)
        .label(fl!("diff-view"))
        .dropdown_menu(move |menu, _, cx| {
            let preferences = diff_settings::get(cx);
            let context = i64::from(preferences.context_lines);
            let toggle =
                |label: String,
                 checked: bool,
                 change: fn(&mut crate::settings::DiffPreferences)| {
                    PopupMenuItem::new(label)
                        .checked(checked)
                        .on_click(move |_, _, cx| diff_settings::update(cx, change))
                };
            menu.min_w(gpui_kit::px(220.))
                .item(toggle(
                    fl!("diff-ignore-whitespace"),
                    preferences.ignore_whitespace,
                    |diff| diff.ignore_whitespace = !diff.ignore_whitespace,
                ))
                .item(toggle(
                    fl!("diff-entire-file"),
                    preferences.entire_file,
                    |diff| diff.entire_file = !diff.entire_file,
                ))
                .item(toggle(
                    fl!("diff-wrap-lines"),
                    preferences.wrap_lines,
                    |diff| diff.wrap_lines = !diff.wrap_lines,
                ))
                .separator()
                .label(fl!("diff-context-lines", count = context))
                .item(
                    PopupMenuItem::new(fl!("diff-more-context"))
                        .icon(Ph::ArrowsOutLineVertical)
                        .disabled(preferences.entire_file)
                        .on_click(|_, _, cx| {
                            diff_settings::update(cx, |diff| diff.context_lines += 1)
                        }),
                )
                .item(
                    PopupMenuItem::new(fl!("diff-less-context"))
                        .icon(Ph::ArrowsInLineVertical)
                        .disabled(preferences.entire_file || preferences.context_lines == 0)
                        .on_click(|_, _, cx| {
                            diff_settings::update(cx, |diff| {
                                diff.context_lines = diff.context_lines.saturating_sub(1);
                            })
                        }),
                )
        });
    let segment = |id: &'static str, icon: Ph, tooltip: String, split: bool| {
        let selected = preferences.side_by_side == split;
        h_flex()
            .id(id)
            .h_full()
            .px_1p5()
            .items_center()
            .rounded(theme.radius)
            .cursor_pointer()
            .text_color(if selected {
                theme.foreground
            } else {
                theme.muted_foreground
            })
            .when(selected, |this| this.bg(theme.background).shadow_xs())
            .when(!selected, |this| {
                this.hover(|this| this.text_color(theme.foreground))
            })
            .child(Icon::new(icon).size_3p5())
            .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
            .on_click(move |_, _, cx| {
                diff_settings::update(cx, |diff| diff.side_by_side = split);
            })
    };
    let layout = h_flex()
        .flex_none()
        .h_6()
        .p_0p5()
        .gap_0p5()
        .rounded(theme.radius)
        .bg(theme.muted)
        .child(segment(
            "diff-unified",
            Ph::Rows,
            fl!("diff-unified"),
            false,
        ))
        .child(segment(
            "diff-split",
            Ph::Columns,
            fl!("diff-side-by-side"),
            true,
        ));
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
        .child(divider(theme.border))
        .child(view)
        .child(divider(theme.border))
        .child(layout)
        .into_any_element()
}

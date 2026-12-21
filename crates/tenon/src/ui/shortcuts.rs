//! Help > Keyboard shortcuts: every shortcut in one list. The keys come from the bindings
//! themselves, so the list cannot fall behind them.

use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _, WindowExt as _, h_flex, kbd::Kbd as KeyText,
    scroll::ScrollableElement as _, v_flex,
};
use gpui_kit::{
    Action, App, Keystroke, ParentElement as _, SharedString, Styled as _, Window, div,
};
use tenon_kit::dialog::DialogFooter;
use tenon_kit::foundations::Kbd;

use super::palette::{shortcut_in, shortcut_text};
use super::{app_menu, diff_view, history, local_changes, start};
use crate::i18n::fl;

/// A heading and its rows: what a shortcut does and its keys.
struct Group {
    title: SharedString,
    rows: Vec<(SharedString, SharedString)>,
}

pub(super) fn open(window: &mut Window, cx: &mut App) {
    let groups = std::rc::Rc::new(groups(window, cx));
    window.open_dialog(cx, move |dialog, _, cx| {
        let groups = std::rc::Rc::clone(&groups);
        let theme = cx.theme();
        let (border, muted) = (theme.border, theme.muted_foreground);
        let list = v_flex().gap_4().pr_4().children(groups.iter().map(|group| {
            v_flex()
                .child(
                    div()
                        .pb_1()
                        .text_xs()
                        .font_semibold()
                        .text_color(muted)
                        .child(group.title.clone()),
                )
                .children(group.rows.iter().map(|(label, keys)| {
                    h_flex()
                        .py_1()
                        .gap_3()
                        .justify_between()
                        .border_t_1()
                        .border_color(border)
                        .text_sm()
                        .child(div().min_w_0().truncate().child(label.clone()))
                        .child(Kbd::new(keys))
                }))
        }));
        dialog
            .title(super::dialogs::heading(fl!("shortcuts-title"), None, cx))
            .w(super::dialogs::wide_width(cx))
            .child(
                div()
                    .h(super::theme::zoomed(480., cx))
                    .child(div().size_full().overflow_y_scrollbar().child(list)),
            )
            .footer(DialogFooter::close(fl!("dialog-close")))
    });
}

/// The menu bar's shortcuts by menu, then those of the single views.
fn groups(window: &Window, cx: &App) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for command in app_menu::commands(super::view_options(cx)) {
        let Some(keys) = shortcut_text(command.action.as_ref(), window) else {
            continue;
        };
        let row = (command.label, keys);
        match groups.iter_mut().find(|group| group.title == command.menu) {
            Some(group) => group.rows.push(row),
            None => groups.push(Group {
                title: command.menu,
                rows: vec![row],
            }),
        }
    }
    let mut commit = view_group(
        fl!("shortcuts-commit"),
        local_changes::KEY_CONTEXT,
        vec![(
            fl!("shortcuts-commit-write"),
            Box::new(local_changes::GenerateMessage),
        )],
        window,
    );
    // The message field's own key, which is no action of ours.
    if let Ok(stroke) = Keystroke::parse(super::primary!("enter")) {
        commit.rows.insert(
            0,
            (
                fl!("shortcuts-commit-run").into(),
                KeyText::format(&stroke).into(),
            ),
        );
    }
    let mut files = view_group(
        fl!("shortcuts-files"),
        local_changes::UNSTAGED_KEY_CONTEXT,
        vec![(
            fl!("shortcuts-discard-files"),
            Box::new(local_changes::DiscardFiles),
        )],
        window,
    );
    // The lists hear this key themselves (`LocalChangesView::key_down`).
    if let Ok(stroke) = Keystroke::parse("space") {
        files.rows.insert(
            0,
            (
                fl!("shortcuts-stage-files").into(),
                KeyText::format(&stroke).into(),
            ),
        );
    }
    groups.push(files);
    groups.push(commit);
    groups.push(view_group(
        fl!("shortcuts-diff"),
        diff_view::KEY_CONTEXT,
        vec![
            (fl!("diff-next-change"), Box::new(diff_view::NextChange)),
            (
                fl!("diff-previous-change"),
                Box::new(diff_view::PreviousChange),
            ),
            (
                fl!("shortcuts-stage-lines"),
                Box::new(local_changes::StageLines),
            ),
            (
                fl!("shortcuts-stage-hunk"),
                Box::new(local_changes::StageHunk),
            ),
            (
                fl!("shortcuts-discard-lines"),
                Box::new(local_changes::DiscardLines),
            ),
            (
                fl!("shortcuts-discard-hunk"),
                Box::new(local_changes::DiscardHunk),
            ),
        ],
        window,
    ));
    groups.push(view_group(
        fl!("shortcuts-history"),
        history::KEY_CONTEXT,
        vec![
            (
                fl!("shortcuts-history-search"),
                Box::new(history::FocusSearch),
            ),
            (
                fl!("menu-commit-copy-info"),
                Box::new(history::CopyCommitInfo),
            ),
        ],
        window,
    ));
    groups.push(view_group(
        fl!("shortcuts-start"),
        start::KEY_CONTEXT,
        vec![
            (fl!("shortcuts-start-open"), Box::new(start::OpenSelected)),
            (
                fl!("shortcuts-start-rename"),
                Box::new(start::RenameSelected),
            ),
            (
                fl!("shortcuts-start-remove"),
                Box::new(start::ForgetSelected),
            ),
        ],
        window,
    ));
    groups
}

fn view_group(
    title: String,
    context: &str,
    actions: Vec<(String, Box<dyn Action>)>,
    window: &Window,
) -> Group {
    Group {
        title: title.into(),
        rows: actions
            .into_iter()
            .filter_map(|(label, action)| {
                Some((label.into(), shortcut_in(context, action.as_ref(), window)?))
            })
            .collect(),
    }
}

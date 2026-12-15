//! The sections of the Preferences dialog: the navigation on the left and the cards of rows
//! of General, Appearance, Git and Integrations.

use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputState, Textarea, TextareaState},
    select::Select,
    switch::Switch,
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Role, StatefulInteractiveElement as _, Styled as _, div,
    prelude::FluentBuilder as _, px, rems,
};

use crate::i18n::fl;
use crate::ui::icons::Ph;

use super::{
    Choice, Draft, Environment, Folders, HostRows, THEMES, add_folder, host_row, pick_git,
    sections, selected,
};

/// The hosting service rows: host, kind and web address, each with a remove button, and
/// an Add button below.
fn host_rows(rows: &Entity<HostRows>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let list = rows.read(cx);
    let mut column = v_flex().gap_1p5();
    if !list.0.is_empty() {
        column = column.child(
            h_flex()
                .gap_2()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(div().flex_1().child(fl!("preferences-hosting-host")))
                .child(div().w(rems(11.)).child(fl!("preferences-hosting-kind")))
                .child(div().flex_1().child(fl!("preferences-hosting-web")))
                .child(div().w(rems(1.75))),
        );
    }
    for (ix, row) in list.0.iter().enumerate() {
        let remove = {
            let rows = rows.clone();
            Button::new(("pref-host-remove", ix))
                .icon(Ph::Trash)
                .ghost()
                .small()
                .accessibility_label(fl!("preferences-hosting-remove"))
                .tooltip(fl!("preferences-hosting-remove"))
                .on_click(move |_, _, cx| {
                    rows.update(cx, |rows, cx| {
                        if ix < rows.0.len() {
                            rows.0.remove(ix);
                        }
                        cx.notify();
                    });
                })
        };
        column = column.child(
            h_flex()
                .gap_2()
                .child(div().flex_1().child(Input::new(&row.host).small()))
                .child(
                    div()
                        .w(rems(11.))
                        .child(Select::new(&row.kind).small().id(("pref-host-kind", ix))),
                )
                .child(div().flex_1().child(Input::new(&row.web).small()))
                .child(remove),
        );
    }
    let add = {
        let rows = rows.clone();
        Button::new("pref-host-add")
            .icon(Ph::Plus)
            .label(fl!("preferences-hosting-add"))
            .outline()
            .small()
            .on_click(move |_, window, cx| {
                let row = host_row(None, window, cx);
                rows.update(cx, |rows, cx| {
                    rows.0.push(row);
                    cx.notify();
                });
            })
    };
    column.child(h_flex().child(add)).into_any_element()
}

pub(super) fn section_hint(tab: usize) -> String {
    match tab {
        0 => fl!("preferences-general-hint"),
        1 => fl!("preferences-appearance-hint"),
        2 => fl!("preferences-git-hint"),
        3 => fl!("preferences-integrations-hint"),
        _ => fl!("preferences-ai-hint"),
    }
}

/// The navigation on the left: one row per section, the selected one on a tint of the
/// accent.
pub(super) fn navigation(
    draft: &Entity<Draft>,
    tab: usize,
    focus: &FocusHandle,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    // As tall as the body, so its divider runs from top to bottom.
    let mut nav = v_flex()
        .track_focus(focus)
        .flex_none()
        .h_full()
        .w(rems(11.))
        .pr_3()
        .gap_0p5()
        .border_r_1()
        .border_color(theme.border);
    for (ix, (icon, label)) in sections().into_iter().enumerate() {
        let selected = ix == tab;
        let draft = draft.clone();
        nav = nav.child(
            h_flex()
                .id(("pref-section", ix))
                .test_support()
                .role(Role::Tab)
                .aria_label(label.clone())
                .aria_selected(selected)
                .h_8()
                .px_2()
                .gap_2()
                .rounded(theme.radius)
                .text_sm()
                .cursor_pointer()
                .when(selected, |this| {
                    this.bg(theme.primary.opacity(0.12))
                        .font_medium()
                        .text_color(theme.foreground)
                })
                .when(!selected, |this| {
                    this.text_color(theme.muted_foreground)
                        .hover(|this| this.bg(theme.muted).text_color(theme.foreground))
                })
                .child(Icon::new(icon).size_4().text_color(if selected {
                    theme.primary
                } else {
                    theme.muted_foreground
                }))
                .child(label)
                .on_click(move |_: &ClickEvent, _, cx| {
                    draft.update(cx, |draft, cx| {
                        draft.tab = ix;
                        cx.notify();
                    });
                }),
        );
    }
    nav.into_any_element()
}

/// A titled card of settings rows, separated by hairlines.
pub(super) fn group(title: Option<String>, rows: Vec<AnyElement>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let mut card = v_flex()
        .rounded(theme.radius_lg)
        .border_1()
        .border_color(theme.border)
        .bg(theme.muted.opacity(0.3));
    for (ix, row) in rows.into_iter().enumerate() {
        card = card.child(
            div()
                .when(ix > 0, |this| this.border_t_1().border_color(theme.border))
                .child(row),
        );
    }
    v_flex()
        .gap_2()
        .children(title.map(|title| {
            div()
                .px_1()
                .text_xs()
                .font_medium()
                .text_color(theme.muted_foreground)
                .child(title)
        }))
        .child(card)
        .into_any_element()
}

/// The name of a setting with an optional description under it.
fn caption(label: String, description: Option<String>, cx: &App) -> gpui_kit::Div {
    v_flex()
        .gap_0p5()
        .child(div().text_sm().child(label))
        .children(description.map(|text| {
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(text)
        }))
}

/// A setting with its control on the right.
pub(super) fn row(
    label: String,
    description: Option<String>,
    control: impl IntoElement,
    cx: &App,
) -> AnyElement {
    h_flex()
        .px_4()
        .py_3()
        .gap_6()
        .justify_between()
        .child(caption(label, description, cx).flex_1().min_w_0())
        .child(div().flex_none().child(control))
        .into_any_element()
}

/// A setting whose control needs the whole width, under its name.
pub(super) fn wide_row(
    label: String,
    description: Option<String>,
    control: impl IntoElement,
    cx: &App,
) -> AnyElement {
    v_flex()
        .px_4()
        .py_3()
        .gap_2()
        .child(caption(label, description, cx))
        .child(control)
        .into_any_element()
}

/// A select of the usual width for the right side of a row.
fn select(state: &Entity<Choice>, id: &'static str) -> impl IntoElement {
    div().w(rems(14.)).child(Select::new(state).small().id(id))
}

/// A switch bound to one of the draft's flags.
fn switch(
    draft: &Entity<Draft>,
    id: &'static str,
    checked: bool,
    set: fn(&mut Draft, bool),
) -> Switch {
    let draft = draft.clone();
    Switch::new(id)
        .checked(checked)
        .on_click(move |checked, _, cx| {
            draft.update(cx, |draft, cx| {
                set(draft, *checked);
                cx.notify();
            });
        })
}

pub(super) fn general_page(
    language: &Entity<Choice>,
    folders: &Entity<Folders>,
    fetch: &Entity<Choice>,
    cx: &App,
) -> Vec<AnyElement> {
    vec![
        group(
            None,
            vec![
                row(
                    fl!("preferences-language"),
                    Some(fl!("preferences-language-restart")),
                    select(language, "pref-language"),
                    cx,
                ),
                row(
                    fl!("preferences-fetch"),
                    None,
                    select(fetch, "pref-fetch"),
                    cx,
                ),
            ],
            cx,
        ),
        group(
            None,
            vec![wide_row(
                fl!("preferences-folders"),
                Some(crate::i18n::fl_os!(
                    "preferences-folders-description",
                    "preferences-folders-description-macos"
                )),
                folder_list(folders, cx),
                cx,
            )],
            cx,
        ),
    ]
}

/// The source folders, one per line with where it lives and a remove button, and an Add
/// button that picks another with the system's dialog.
fn folder_list(folders: &Entity<Folders>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    // Rows between hairlines, inside the setting's card rather than a card of their own.
    let mut list = v_flex().border_y_1().border_color(theme.border);
    let paths = &folders.read(cx).0;
    if paths.is_empty() {
        list = list.child(
            div()
                .px_3()
                .py_2()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(fl!("preferences-folders-empty")),
        );
    }
    for (ix, path) in paths.iter().enumerate() {
        let (icon, place, shown) = match tenon_backend::locate(path) {
            tenon_backend::Location::Wsl { distro, path } => (Ph::FaLinux, distro, path),
            tenon_backend::Location::Local(path) => (
                crate::ui::icons::LOCAL_LOGO,
                crate::i18n::fl_os!(
                    "preferences-windows",
                    "preferences-windows-macos",
                    "preferences-windows-linux"
                ),
                path,
            ),
        };
        let remove = {
            let folders = folders.clone();
            Button::new(("pref-folder-remove", ix))
                .icon(Ph::X)
                .ghost()
                .xsmall()
                .accessibility_label(fl!("preferences-folders-remove"))
                .tooltip(fl!("preferences-folders-remove"))
                .on_click(move |_, _, cx| {
                    folders.update(cx, |folders, cx| {
                        if ix < folders.0.len() {
                            folders.0.remove(ix);
                        }
                        cx.notify();
                    });
                })
        };
        list = list.child(
            h_flex()
                .h_8()
                .pl_3()
                .pr_1()
                .gap_2()
                .when(ix > 0, |this| this.border_t_1().border_color(theme.border))
                .child(
                    Icon::new(Ph::Folder)
                        .size_4()
                        .text_color(theme.muted_foreground),
                )
                .child(div().flex_1().min_w_0().truncate().text_sm().child(shown))
                .child(
                    h_flex()
                        .flex_none()
                        .h_5()
                        .px_1p5()
                        .gap_1()
                        .rounded(theme.radius)
                        .bg(theme.muted)
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(Icon::new(icon).size_3())
                        .child(place),
                )
                .child(remove),
        );
    }
    let add = {
        let folders = folders.clone();
        Button::new("pref-folders-add")
            .icon(Ph::Plus)
            .label(fl!("preferences-folders-add"))
            .outline()
            .small()
            .on_click(move |_, window, cx| add_folder(&folders, window, cx))
    };
    v_flex()
        .gap_2()
        .child(list)
        .child(h_flex().child(add))
        .into_any_element()
}

/// The name and email the avatar preview shows: the first environment's global identity,
/// or a stand-in while it is empty.
pub(super) fn identity(environments: &[Environment], cx: &App) -> (String, String) {
    let value = |state: Option<&Entity<InputState>>| {
        state
            .map(|state| state.read(cx).value().trim().to_owned())
            .filter(|value| !value.is_empty())
    };
    let first = environments.first();
    (
        value(first.map(|e| &e.name)).unwrap_or_else(|| "Tenon".to_owned()),
        value(first.map(|e| &e.email)).unwrap_or_else(|| "tenon@example.com".to_owned()),
    )
}

/// The avatar `name` <`email`> would get with the choices in the dialog; a generated one
/// gives way to another when clicked.
fn avatar_preview(
    draft: &Entity<Draft>,
    avatar_style: &Entity<Choice>,
    (name, email): (String, String),
    cx: &mut App,
) -> AnyElement {
    let gravatar = draft.read(cx).gravatar;
    let style = selected(avatar_style, cx)
        .and_then(|ix| crate::avatar::AvatarStyle::ALL.get(ix).copied())
        .unwrap_or_default();
    let (picture, generated) =
        crate::ui::avatars::preview(&name, &email, gravatar, style, px(32.), cx);
    let preview = div().id("pref-avatar-preview").flex_none().child(picture);
    if !generated {
        return preview.into_any_element();
    }
    let tooltip = fl!("avatar-shuffle-tooltip");
    preview
        .role(Role::Button)
        .aria_label(fl!("avatar-shuffle-tooltip"))
        .cursor_pointer()
        .rounded(px(32. * 0.3))
        .hover(|this| this.opacity(0.8))
        .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
        .on_click(move |_: &ClickEvent, _, cx| crate::ui::avatars::shuffle(&email, cx))
        .into_any_element()
}

pub(super) fn appearance_page(
    draft: &Entity<Draft>,
    font_size: &Entity<Choice>,
    [date_style, clock_style, avatar_style]: [&Entity<Choice>; 3],
    identity: (String, String),
    cx: &mut App,
) -> Vec<AnyElement> {
    let preview = avatar_preview(draft, avatar_style, identity, cx);
    let view = draft.read(cx);
    let options = [
        (Ph::Monitor, fl!("theme-system")),
        (Ph::Sun, fl!("theme-light")),
        (Ph::Moon, fl!("theme-dark")),
    ];
    let mut themes = crate::ui::style::segmented(cx);
    for (ix, (icon, label)) in options.into_iter().enumerate() {
        let selected = ix == view.theme;
        let draft = draft.clone();
        themes = themes.child(
            h_flex()
                .id(("pref-theme", ix))
                .test_support()
                .role(Role::Button)
                .aria_label(label.clone())
                .aria_selected(selected)
                .map(|this| crate::ui::style::segment(this, selected, cx))
                .child(Icon::new(icon).size_3p5())
                .child(label)
                .on_click(move |_: &ClickEvent, window, cx| {
                    draft.update(cx, |draft, cx| {
                        draft.theme = ix;
                        cx.notify();
                    });
                    crate::ui::theme::set_preference(THEMES[ix], Some(window), cx);
                }),
        );
    }
    vec![
        group(
            None,
            vec![
                row(fl!("preferences-theme"), None, themes, cx),
                row(
                    fl!("preferences-code-font-size"),
                    None,
                    select(font_size, "pref-font-size"),
                    cx,
                ),
                row(
                    fl!("preferences-date-format"),
                    None,
                    h_flex()
                        .gap_2()
                        .child(
                            div()
                                .w(rems(9.))
                                .child(Select::new(date_style).small().id("pref-date-style")),
                        )
                        .child(
                            div()
                                .w(rems(7.))
                                .child(Select::new(clock_style).small().id("pref-clock-style")),
                        ),
                    cx,
                ),
            ],
            cx,
        ),
        group(
            Some(fl!("preferences-diff")),
            vec![
                row(
                    fl!("preferences-syntax-highlight"),
                    None,
                    switch(draft, "pref-syntax", view.syntax_highlight, |draft, on| {
                        draft.syntax_highlight = on
                    }),
                    cx,
                ),
                row(
                    fl!("preferences-change-signs"),
                    None,
                    switch(draft, "pref-signs", view.change_signs, |draft, on| {
                        draft.change_signs = on
                    }),
                    cx,
                ),
            ],
            cx,
        ),
        group(
            Some(fl!("preferences-avatars")),
            vec![
                row(
                    fl!("preferences-gravatar"),
                    None,
                    switch(draft, "pref-gravatar", view.gravatar, |draft, on| {
                        draft.gravatar = on
                    }),
                    cx,
                ),
                row(
                    fl!("preferences-avatar-style"),
                    Some(fl!("preferences-avatar-style-description")),
                    h_flex()
                        .gap_3()
                        .child(preview)
                        .child(select(avatar_style, "pref-avatar-style")),
                    cx,
                ),
            ],
            cx,
        ),
        group(
            Some(fl!("preferences-sidebar")),
            vec![row(
                fl!("preferences-sidebar-counts"),
                None,
                switch(
                    draft,
                    "pref-sidebar-counts",
                    view.sidebar_counts,
                    |draft, on| draft.sidebar_counts = on,
                ),
                cx,
            )],
            cx,
        ),
    ]
}

pub(super) fn git_page(
    draft: &Entity<Draft>,
    order: &Entity<Choice>,
    pull_mode: &Entity<Choice>,
    (git_program, git_status): (&Entity<InputState>, String),
    environments: &[Environment],
    cx: &App,
) -> Vec<AnyElement> {
    let theme = cx.theme();
    let autostash = draft.read(cx).autostash;
    let browse = {
        let input = git_program.clone();
        Button::new("pref-git-browse")
            .small()
            .outline()
            .label(fl!("preferences-git-program-browse"))
            .on_click(move |_, window, cx| pick_git(&input, window, cx))
    };
    let mut page = vec![
        group(
            None,
            vec![
                wide_row(
                    fl!("preferences-git-program"),
                    Some(crate::i18n::fl_os!(
                        "preferences-git-program-description",
                        "preferences-git-program-description-macos",
                        "preferences-git-program-description-linux"
                    )),
                    v_flex()
                        .gap_1p5()
                        .child(
                            h_flex()
                                .gap_2()
                                .child(div().flex_1().child(Input::new(git_program).small()))
                                .child(browse),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(git_status),
                        ),
                    cx,
                ),
                row(
                    fl!("preferences-commit-order"),
                    None,
                    select(order, "pref-order"),
                    cx,
                ),
            ],
            cx,
        ),
        group(
            Some(fl!("preferences-pull")),
            vec![
                row(
                    fl!("preferences-pull-mode"),
                    Some(fl!("preferences-pull-mode-description")),
                    select(pull_mode, "pref-pull-mode"),
                    cx,
                ),
                row(
                    fl!("preferences-pull-autostash"),
                    Some(fl!("preferences-pull-autostash-description")),
                    switch(draft, "pref-autostash", autostash, |draft, on| {
                        draft.autostash = on
                    }),
                    cx,
                ),
            ],
            cx,
        ),
        caption(
            fl!("preferences-identity"),
            Some(crate::i18n::fl_os!(
                "preferences-identity-description",
                "preferences-identity-description-macos",
                "preferences-identity-description-linux"
            )),
            cx,
        )
        .px_1()
        .into_any_element(),
    ];
    for environment in environments {
        let (icon, place) = match &environment.distro {
            None => (
                crate::ui::icons::LOCAL_LOGO,
                crate::i18n::fl_os!(
                    "preferences-windows",
                    "preferences-windows-macos",
                    "preferences-windows-linux"
                ),
            ),
            Some(distro) => (Ph::FaLinux, fl!("location-wsl", distro = distro.as_str())),
        };
        let input =
            |state: &Entity<InputState>| div().w(rems(18.)).child(Input::new(state).small());
        page.push(
            v_flex()
                .gap_2()
                .child(
                    h_flex()
                        .px_1()
                        .gap_1p5()
                        .text_xs()
                        .font_medium()
                        .text_color(theme.muted_foreground)
                        .child(Icon::new(icon).size_3p5())
                        .child(place),
                )
                .child(group(
                    None,
                    vec![
                        row(
                            fl!("repo-settings-name"),
                            None,
                            input(&environment.name),
                            cx,
                        ),
                        row(
                            fl!("repo-settings-email"),
                            None,
                            input(&environment.email),
                            cx,
                        ),
                    ],
                    cx,
                ))
                .into_any_element(),
        );
    }
    page
}

pub(super) fn integrations_page(
    commands: &Entity<TextareaState>,
    hosting: &Entity<HostRows>,
    cx: &App,
) -> Vec<AnyElement> {
    vec![
        group(
            None,
            vec![wide_row(
                fl!("preferences-commands"),
                Some(crate::i18n::fl_os!(
                    "preferences-commands-description",
                    "preferences-commands-description-macos"
                )),
                Textarea::new(commands).small(),
                cx,
            )],
            cx,
        ),
        group(
            None,
            vec![wide_row(
                fl!("preferences-hosting"),
                Some(fl!("preferences-hosting-description")),
                host_rows(hosting, cx),
                cx,
            )],
            cx,
        ),
    ]
}

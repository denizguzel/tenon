//! The preferences dialog, in sections listed on the left: General (language, source
//! folders, automatic fetch), Appearance (theme, code font, diffs), Git (commit order, the
//! global identity of each environment) and Integrations (custom commands, hosting
//! services). Each section is cards of rows: the setting's name on the left, its control on
//! the right.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::base::IndexPath;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::{DialogAction, DialogClose, DialogFooter},
    h_flex,
    input::{Input, InputState, Textarea, TextareaState},
    scroll::ScrollableElement as _,
    select::{Select, SelectState},
    switch::Switch,
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, WeakEntity, Window, div, prelude::FluentBuilder as _, px, rems,
};
use tenon_backend::Router;

use super::workspace::Workspace;
use crate::hosting::{HostService, ServiceKind};
use crate::i18n::{self, fl};
use crate::settings::{Settings, ThemePreference};
use crate::ui::icons::Ph;

const THEMES: [ThemePreference; 3] = [
    ThemePreference::System,
    ThemePreference::Light,
    ThemePreference::Dark,
];
const FETCH_MINUTES: [u32; 4] = [0, 5, 10, 30];
const CODE_FONT_SIZES: [u32; 5] = [11, 12, 13, 14, 16];
const IDENTITY_KEYS: [&str; 2] = ["user.name", "user.email"];

type Choice = SelectState<Vec<SharedString>>;

/// The choices being edited that are not kept in an input; applied when the dialog is
/// confirmed (the theme applies at once so it can be previewed).
struct Draft {
    tab: usize,
    theme: usize,
    syntax_highlight: bool,
    change_signs: bool,
    gravatar: bool,
    sidebar_counts: bool,
    autostash: bool,
}

/// The source folders being edited, in the order they were added.
struct Folders(Vec<String>);

/// One server in Integrations > Hosting services.
struct HostRow {
    host: Entity<InputState>,
    kind: Entity<Choice>,
    web: Entity<InputState>,
}

/// The hosting service rows being edited.
struct HostRows(Vec<HostRow>);

fn host_row(service: Option<&HostService>, window: &mut Window, cx: &mut App) -> HostRow {
    let kinds = ServiceKind::ALL
        .iter()
        .map(|kind| SharedString::from(kind_label(*kind)))
        .collect();
    let kind = service
        .and_then(|service| ServiceKind::ALL.iter().position(|k| *k == service.kind))
        .unwrap_or(0);
    HostRow {
        host: cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(fl!("preferences-hosting-host-placeholder"))
                .default_value(service.map(|s| s.host.clone()).unwrap_or_default())
        }),
        kind: choice(kinds, Some(kind), window, cx),
        web: cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(fl!("preferences-hosting-web-placeholder"))
                .default_value(service.and_then(|s| s.web.clone()).unwrap_or_default())
        }),
    }
}

fn kind_label(kind: ServiceKind) -> String {
    match kind {
        ServiceKind::Github => fl!("hosting-kind-github"),
        ServiceKind::Gitlab => fl!("hosting-kind-gitlab"),
        ServiceKind::Bitbucket => fl!("hosting-kind-bitbucket"),
        ServiceKind::BitbucketServer => fl!("hosting-kind-bitbucket-server"),
    }
}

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

/// A place with its own global git config: Windows, or a WSL distribution.
struct Environment {
    distro: Option<String>,
    name: Entity<InputState>,
    email: Entity<InputState>,
    /// The values read when the dialog opened; `None` until they arrive (or if reading
    /// failed), in which case nothing is written back.
    loaded: Rc<RefCell<Option<[Option<String>; 2]>>>,
}

pub(super) fn open(
    workspace: WeakEntity<Workspace>,
    tab: usize,
    settings: &Settings,
    router: Arc<Router>,
    distros: Vec<String>,
    window: &mut Window,
    cx: &mut App,
) {
    let mut languages: Vec<Option<String>> = vec![None];
    languages.extend(i18n::available().into_iter().map(Some));
    let draft = cx.new(|_| Draft {
        tab: tab.min(TAB_COUNT - 1),
        theme: THEMES
            .iter()
            .position(|t| *t == settings.theme)
            .unwrap_or(0),
        syntax_highlight: settings.diff.syntax_highlight,
        change_signs: settings.diff.change_signs,
        gravatar: settings.diff.gravatar,
        sidebar_counts: settings.diff.sidebar_counts,
        autostash: settings.pull.autostash,
    });

    let language_labels: Vec<SharedString> = languages
        .iter()
        .map(|language| match language.as_deref() {
            None => fl!("preferences-language-system").into(),
            Some(locale) => language_name(locale).into(),
        })
        .collect();
    let language = choice(
        language_labels,
        languages.iter().position(|l| *l == settings.language),
        window,
        cx,
    );
    let fetch_labels: Vec<SharedString> = FETCH_MINUTES
        .iter()
        .map(|minutes| match minutes {
            0 => fl!("preferences-fetch-off").into(),
            &minutes => fl!("preferences-fetch-minutes", minutes = u64::from(minutes)).into(),
        })
        .collect();
    let fetch = choice(
        fetch_labels,
        Some(
            FETCH_MINUTES
                .iter()
                .position(|m| *m == settings.auto_fetch_minutes)
                .unwrap_or(2),
        ),
        window,
        cx,
    );
    let font_size = choice(
        CODE_FONT_SIZES
            .iter()
            .map(|size| SharedString::from(size.to_string()))
            .collect(),
        Some(
            CODE_FONT_SIZES
                .iter()
                .position(|s| *s == settings.diff.code_font_size)
                .unwrap_or(2),
        ),
        window,
        cx,
    );
    // Each style shown by an example, the last day of February at half past two.
    let example = tenon_model::Signature {
        name: String::new(),
        email: String::new(),
        time: 1_709_217_000,
        offset: 0,
    };
    let date_style = choice(
        crate::commits::DateStyle::ALL
            .iter()
            .map(|style| {
                let shown = crate::commits::format_date_as(&example, *style, Default::default());
                SharedString::from(shown.split(' ').next().unwrap_or_default().to_owned())
            })
            .collect(),
        crate::commits::DateStyle::ALL
            .iter()
            .position(|s| *s == settings.diff.date_style),
        window,
        cx,
    );
    let clock_style = choice(
        crate::commits::ClockStyle::ALL
            .iter()
            .map(|style| {
                let shown = crate::commits::format_date_as(&example, Default::default(), *style);
                SharedString::from(
                    shown
                        .split_once(' ')
                        .map_or("", |(_, time)| time)
                        .to_owned(),
                )
            })
            .collect(),
        crate::commits::ClockStyle::ALL
            .iter()
            .position(|s| *s == settings.diff.clock_style),
        window,
        cx,
    );
    let avatar_style = choice(
        crate::avatar::AvatarStyle::ALL
            .iter()
            .map(|style| SharedString::from(avatar_style_label(*style)))
            .collect(),
        crate::avatar::AvatarStyle::ALL
            .iter()
            .position(|s| *s == settings.diff.avatar_style),
        window,
        cx,
    );
    let order = choice(
        vec![
            fl!("preferences-order-date").into(),
            fl!("preferences-order-topological").into(),
        ],
        Some(usize::from(settings.diff.topological)),
        window,
        cx,
    );
    let pull_mode = choice(
        vec![
            fl!("preferences-pull-merge").into(),
            fl!("preferences-pull-rebase").into(),
        ],
        Some(usize::from(settings.pull.rebase)),
        window,
        cx,
    );
    let git_program = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(fl!("preferences-git-program-placeholder"))
            .default_value(settings.git_program.clone().unwrap_or_default())
    });
    let folders = cx.new(|_| Folders(settings.source_folders.clone()));
    let commands = cx.new(|cx| {
        TextareaState::new(window, cx)
            .auto_grow(3, 10)
            .placeholder(fl!("preferences-commands-placeholder"))
            .default_value(crate::custom::to_lines(&settings.custom_commands))
    });
    let hosting_rows = settings
        .hosting
        .iter()
        .map(|service| host_row(Some(service), window, cx))
        .collect();
    let hosting = cx.new(|_| HostRows(hosting_rows));

    // Windows first, then every WSL distribution with a repository open or listed.
    let environments: Rc<Vec<Environment>> = Rc::new(
        std::iter::once(None)
            .chain(distros.into_iter().map(Some))
            .map(|distro| Environment {
                distro,
                name: cx.new(|cx| InputState::new(window, cx)),
                email: cx.new(|cx| InputState::new(window, cx)),
                loaded: Rc::new(RefCell::new(None)),
            })
            .collect(),
    );
    for environment in environments.iter() {
        load_identity(environment, &router, window, cx);
    }

    // The theme last saved; closing the dialog goes back to it from a preview.
    let saved_theme = Rc::new(Cell::new(settings.theme));
    // The settings last saved (or as the dialog opened), to tell whether Save has
    // anything to do. Taken at the first render, when every field is set.
    let saved_values: Rc<RefCell<Option<Values>>> = Rc::new(RefCell::new(None));
    // The dialog focuses its first focusable element; the rail takes that, so the dialog
    // does not open with a focus ring on the first setting.
    let rail_focus = cx.focus_handle();
    let focus_rail = Rc::new(Cell::new(true));
    window.open_dialog(cx, move |dialog, window, cx| {
        if focus_rail.replace(false) {
            let rail = rail_focus.clone();
            window.defer(cx, move |window, cx| rail.focus(window, cx));
        }
        let draft_view = draft.read(cx);
        let tab = draft_view.tab;
        let pages = match tab {
            0 => general_page(&language, &folders, &fetch, cx),
            1 => appearance_page(
                &draft,
                &font_size,
                [&date_style, &clock_style, &avatar_style],
                identity(&environments, cx),
                cx,
            ),
            2 => {
                let status = workspace
                    .upgrade()
                    .map(|workspace| workspace.read(cx).git.status_text())
                    .unwrap_or_default();
                git_page(
                    &draft,
                    &order,
                    &pull_mode,
                    (&git_program, status),
                    &environments,
                    cx,
                )
            }
            _ => integrations_page(&commands, &hosting, cx),
        };
        let title = sections()[tab.min(3)].1.clone();
        let content = v_flex()
            .id("pref-content")
            .flex_1()
            .min_w_0()
            .h_full()
            .pl_5()
            .pr_4()
            .gap_5()
            .overflow_y_scrollbar()
            .child(
                v_flex()
                    .gap_0p5()
                    .child(div().text_base().font_semibold().child(title))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(section_hint(tab)),
                    ),
            )
            .children(pages);
        let body = h_flex()
            .items_start()
            .h(rems(32.))
            .child(navigation(&draft, tab, &rail_focus, cx))
            .child(content);

        let ok = OkState {
            draft: draft.clone(),
            language: language.clone(),
            languages: languages.clone(),
            fetch: fetch.clone(),
            font_size: font_size.clone(),
            date_style: date_style.clone(),
            clock_style: clock_style.clone(),
            avatar_style: avatar_style.clone(),
            order: order.clone(),
            pull_mode: pull_mode.clone(),
            git_program: git_program.clone(),
            folders: folders.clone(),
            commands: commands.clone(),
            hosting: hosting.clone(),
            environments: Rc::clone(&environments),
            router: Arc::clone(&router),
            workspace: workspace.clone(),
        };
        let changed = {
            let mut saved = saved_values.borrow_mut();
            let saved = saved.get_or_insert_with(|| ok.values(cx));
            ok.changed(saved, cx)
        };
        let ok_values = Rc::clone(&saved_values);
        let ok_saved = Rc::clone(&saved_theme);
        let close_workspace = workspace.clone();
        let close_saved = Rc::clone(&saved_theme);
        dialog
            .title(super::dialogs::heading_with(
                Ph::Gear,
                fl!("preferences-title"),
                None,
                cx,
            ))
            .w(super::theme::zoomed(820., cx))
            .child(body)
            .footer(super::dialogs::bar(
                DialogFooter::new()
                    .child(super::dialogs::slot(DialogClose::new().child(
                        Button::new("close").label(fl!("dialog-close")).ghost(),
                    )))
                    .child(super::dialogs::slot(
                        DialogAction::new().child(
                            Button::new("ok")
                                .label(fl!("preferences-save"))
                                .primary()
                                .disabled(!changed),
                        ),
                    )),
            ))
            // Saving keeps the dialog open, so several changes can be saved and seen in
            // turn; Close leaves.
            .on_ok(move |_, window, cx| {
                let values = ok.apply(window, cx);
                ok_saved.set(values.theme);
                *ok_values.borrow_mut() = Some(values);
                window.push_notification(super::toast::success(fl!("preferences-saved")), cx);
                false
            })
            .on_close(move |_, window, cx| {
                // A theme that was only previewed goes back to the saved one.
                let saved = close_saved.get();
                if super::theme::preference(cx) != saved {
                    super::theme::set_preference(saved, Some(window), cx);
                    let _ = close_workspace.update(cx, |_, cx| cx.notify());
                }
            })
    });
}

/// Lets the user pick the git program with the system's file dialog.
fn pick_git(input: &Entity<InputState>, window: &mut Window, cx: &mut App) {
    let picked = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some(fl!("preferences-git-program-pick").into()),
    });
    let input = input.clone();
    window
        .spawn(cx, async move |cx| {
            if let Ok(Ok(Some(paths))) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = cx.update(|window, cx| {
                    input.update(cx, |input, cx| {
                        input.set_value(path.display().to_string(), window, cx)
                    })
                });
            }
        })
        .detach();
}

fn avatar_style_label(style: crate::avatar::AvatarStyle) -> String {
    use crate::avatar::AvatarStyle;
    match style {
        AvatarStyle::Initials => fl!("avatar-style-initials"),
        AvatarStyle::Glass => fl!("avatar-style-glass"),
        AvatarStyle::Shapes => fl!("avatar-style-shapes"),
        AvatarStyle::Rings => fl!("avatar-style-rings"),
        AvatarStyle::Identicon => fl!("avatar-style-identicon"),
        AvatarStyle::Thumbs => fl!("avatar-style-thumbs"),
        AvatarStyle::NotionistsNeutral => fl!("avatar-style-notionists"),
        AvatarStyle::LoreleiNeutral => fl!("avatar-style-lorelei"),
        AvatarStyle::BotttsNeutral => fl!("avatar-style-bottts"),
        AvatarStyle::FunEmoji => fl!("avatar-style-fun-emoji"),
    }
}

fn choice(
    items: Vec<SharedString>,
    selected: Option<usize>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<Choice> {
    cx.new(|cx| SelectState::new(items, selected.map(IndexPath::new), window, cx))
}

fn selected(state: &Entity<Choice>, cx: &App) -> Option<usize> {
    state.read(cx).selected_index(cx).map(|ix| ix.row)
}

/// The sections in the navigation on the left: their icon and name.
fn sections() -> [(Ph, String); 4] {
    [
        (Ph::SlidersHorizontal, fl!("preferences-tab-general")),
        (Ph::TextAa, fl!("preferences-tab-appearance")),
        (Ph::GitBranch, fl!("preferences-tab-git")),
        (Ph::Package, fl!("preferences-tab-integrations")),
    ]
}

/// The sections in the rail; Integrations is the last one.
const TAB_COUNT: usize = 4;
pub(super) const INTEGRATIONS_TAB: usize = TAB_COUNT - 1;

fn section_hint(tab: usize) -> String {
    match tab {
        0 => fl!("preferences-general-hint"),
        1 => fl!("preferences-appearance-hint"),
        2 => fl!("preferences-git-hint"),
        _ => fl!("preferences-integrations-hint"),
    }
}

/// The navigation on the left: one row per section, the selected one on a tint of the
/// accent.
fn navigation(draft: &Entity<Draft>, tab: usize, focus: &FocusHandle, cx: &App) -> AnyElement {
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
fn group(title: Option<String>, rows: Vec<AnyElement>, cx: &App) -> AnyElement {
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
fn row(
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
fn wide_row(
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

fn general_page(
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
                Some(fl!("preferences-folders-description")),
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
            tenon_backend::Location::Wsl { distro, path } => (Ph::LinuxLogo, distro, path),
            tenon_backend::Location::Local(path) => {
                (Ph::WindowsLogo, fl!("preferences-windows"), path)
            }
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
fn identity(environments: &[Environment], cx: &App) -> (String, String) {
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
    let (picture, generated) = super::avatars::preview(&name, &email, gravatar, style, px(32.), cx);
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
        .on_click(move |_: &ClickEvent, _, cx| super::avatars::shuffle(&email, cx))
        .into_any_element()
}

fn appearance_page(
    draft: &Entity<Draft>,
    font_size: &Entity<Choice>,
    [date_style, clock_style, avatar_style]: [&Entity<Choice>; 3],
    identity: (String, String),
    cx: &mut App,
) -> Vec<AnyElement> {
    let preview = avatar_preview(draft, avatar_style, identity, cx);
    let theme = cx.theme();
    let view = draft.read(cx);
    let options = [
        (Ph::Monitor, fl!("theme-system")),
        (Ph::Sun, fl!("theme-light")),
        (Ph::Moon, fl!("theme-dark")),
    ];
    let mut themes = h_flex()
        .h(rems(1.875))
        .p_0p5()
        .gap_0p5()
        .rounded(theme.radius)
        .bg(theme.muted);
    for (ix, (icon, label)) in options.into_iter().enumerate() {
        let selected = ix == view.theme;
        let draft = draft.clone();
        themes = themes.child(
            h_flex()
                .id(("pref-theme", ix))
                .role(Role::Button)
                .aria_label(label.clone())
                .aria_selected(selected)
                .h_full()
                .px_3()
                .gap_1p5()
                .rounded(theme.radius)
                .text_sm()
                .cursor_pointer()
                .when(selected, |this| {
                    this.bg(theme.background)
                        .shadow_xs()
                        .font_medium()
                        .text_color(theme.foreground)
                })
                .when(!selected, |this| {
                    this.text_color(theme.muted_foreground)
                        .hover(|this| this.text_color(theme.foreground))
                })
                .child(Icon::new(icon).size_3p5())
                .child(label)
                .on_click(move |_: &ClickEvent, window, cx| {
                    draft.update(cx, |draft, cx| {
                        draft.theme = ix;
                        cx.notify();
                    });
                    super::theme::set_preference(THEMES[ix], Some(window), cx);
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

fn git_page(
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
                    Some(fl!("preferences-git-program-description")),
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
            Some(fl!("preferences-identity-description")),
            cx,
        )
        .px_1()
        .into_any_element(),
    ];
    for environment in environments {
        let (icon, place) = match &environment.distro {
            None => (Ph::WindowsLogo, fl!("preferences-windows")),
            Some(distro) => (Ph::LinuxLogo, fl!("location-wsl", distro = distro.as_str())),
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

fn integrations_page(
    commands: &Entity<TextareaState>,
    hosting: &Entity<HostRows>,
    cx: &App,
) -> Vec<AnyElement> {
    vec![
        group(
            None,
            vec![wide_row(
                fl!("preferences-commands"),
                Some(fl!("preferences-commands-description")),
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

/// Reads an environment's global identity in the background and fills its inputs.
fn load_identity(
    environment: &Environment,
    router: &Arc<Router>,
    window: &mut Window,
    cx: &mut App,
) {
    let router = Arc::clone(router);
    let distro = environment.distro.clone();
    let (name, email, loaded) = (
        environment.name.clone(),
        environment.email.clone(),
        Rc::clone(&environment.loaded),
    );
    window
        .spawn(cx, async move |cx| {
            let keys = IDENTITY_KEYS.map(str::to_owned).to_vec();
            let result = cx
                .background_spawn(async move {
                    router.environment(distro.as_deref())?.global_config(keys)
                })
                .await;
            let values = match result {
                Ok(values) => values,
                Err(error) => {
                    tracing::warn!("cannot read the global git identity: {error}");
                    return;
                }
            };
            let value = |key: &str| {
                values
                    .iter()
                    .find(|value| value.key == key)
                    .and_then(|value| value.effective.clone())
            };
            let current = [value(IDENTITY_KEYS[0]), value(IDENTITY_KEYS[1])];
            let _ = cx.update(|window, cx| {
                for (input, value) in [(&name, &current[0]), (&email, &current[1])] {
                    let value = value.clone().unwrap_or_default();
                    input.update(cx, |input, cx| input.set_value(value, window, cx));
                }
            });
            *loaded.borrow_mut() = Some(current);
        })
        .detach();
}

/// What Save reads and applies.
struct OkState {
    draft: Entity<Draft>,
    language: Entity<Choice>,
    languages: Vec<Option<String>>,
    fetch: Entity<Choice>,
    font_size: Entity<Choice>,
    date_style: Entity<Choice>,
    clock_style: Entity<Choice>,
    avatar_style: Entity<Choice>,
    order: Entity<Choice>,
    pull_mode: Entity<Choice>,
    git_program: Entity<InputState>,
    folders: Entity<Folders>,
    commands: Entity<TextareaState>,
    hosting: Entity<HostRows>,
    environments: Rc<Vec<Environment>>,
    router: Arc<Router>,
    workspace: WeakEntity<Workspace>,
}

/// Every setting the dialog shows apart from the git identities, as Save would store
/// them; two equal ones mean nothing changed.
#[derive(Clone, PartialEq)]
struct Values {
    theme: ThemePreference,
    syntax_highlight: bool,
    change_signs: bool,
    gravatar: bool,
    sidebar_counts: bool,
    language: Option<String>,
    fetch: u32,
    code_font_size: u32,
    topological: bool,
    pull: crate::settings::PullPreferences,
    date_style: crate::commits::DateStyle,
    clock_style: crate::commits::ClockStyle,
    avatar_style: crate::avatar::AvatarStyle,
    git_program: Option<String>,
    folders: Vec<String>,
    commands: Vec<crate::custom::CustomCommand>,
    hosting: Vec<HostService>,
}

impl OkState {
    /// What the dialog shows now.
    fn values(&self, cx: &App) -> Values {
        let draft = self.draft.read(cx);
        Values {
            theme: THEMES[draft.theme],
            syntax_highlight: draft.syntax_highlight,
            change_signs: draft.change_signs,
            gravatar: draft.gravatar,
            sidebar_counts: draft.sidebar_counts,
            language: selected(&self.language, cx)
                .and_then(|ix| self.languages.get(ix).cloned())
                .flatten(),
            fetch: FETCH_MINUTES[selected(&self.fetch, cx).unwrap_or(2).min(3)],
            code_font_size: CODE_FONT_SIZES[selected(&self.font_size, cx).unwrap_or(2).min(4)],
            topological: selected(&self.order, cx) == Some(1),
            pull: crate::settings::PullPreferences {
                rebase: selected(&self.pull_mode, cx) == Some(1),
                autostash: draft.autostash,
            },
            date_style: selected(&self.date_style, cx)
                .and_then(|ix| crate::commits::DateStyle::ALL.get(ix).copied())
                .unwrap_or_default(),
            clock_style: selected(&self.clock_style, cx)
                .and_then(|ix| crate::commits::ClockStyle::ALL.get(ix).copied())
                .unwrap_or_default(),
            avatar_style: selected(&self.avatar_style, cx)
                .and_then(|ix| crate::avatar::AvatarStyle::ALL.get(ix).copied())
                .unwrap_or_default(),
            git_program: Some(self.git_program.read(cx).value().trim().to_owned())
                .filter(|program| !program.is_empty()),
            folders: self.folders.read(cx).0.clone(),
            commands: crate::custom::parse_lines(&self.commands.read(cx).value()),
            hosting: self
                .hosting
                .read(cx)
                .0
                .iter()
                .filter_map(|row| {
                    let kind = selected(&row.kind, cx).unwrap_or(0);
                    HostService::new(
                        &row.host.read(cx).value(),
                        ServiceKind::ALL[kind.min(ServiceKind::ALL.len() - 1)],
                        &row.web.read(cx).value(),
                    )
                })
                .collect(),
        }
    }

    /// Whether Save has anything to store: a setting differs from `saved`, or a git
    /// identity differs from what was read or last written.
    fn changed(&self, saved: &Values, cx: &App) -> bool {
        self.values(cx) != *saved
            || self
                .environments
                .iter()
                .any(|environment| !identity_changes(environment, cx).is_empty())
    }

    /// Saves every setting and returns what was saved.
    fn apply(&self, window: &mut Window, cx: &mut App) -> Values {
        let values = self.values(cx);
        let saved = values.clone();
        cx.set_global(super::sync_dialogs::PullSettings(values.pull));
        super::diff_settings::update(cx, |p| {
            p.syntax_highlight = values.syntax_highlight;
            p.change_signs = values.change_signs;
            p.gravatar = values.gravatar;
            p.sidebar_counts = values.sidebar_counts;
            p.topological = values.topological;
            p.code_font_size = values.code_font_size;
            p.date_style = values.date_style;
            p.clock_style = values.clock_style;
            p.avatar_style = values.avatar_style;
        });
        let _ = self.workspace.update(cx, |workspace, cx| {
            workspace.apply_preferences(
                super::workspace::AppliedPreferences {
                    theme: values.theme,
                    language: values.language,
                    source_folders: values.folders,
                    auto_fetch_minutes: values.fetch,
                    custom_commands: values.commands,
                    hosting: values.hosting,
                    git_program: values.git_program,
                },
                window,
                cx,
            );
        });
        for environment in self.environments.iter() {
            save_identity(environment, &self.router, window, cx);
        }
        saved
    }
}

/// The identity keys of `environment` edited in the dialog, with their new values (`None`
/// unsets one). Empty until the current values have been read.
fn identity_changes(environment: &Environment, cx: &App) -> Vec<(String, Option<String>)> {
    let Some(original) = environment.loaded.borrow().clone() else {
        return Vec::new();
    };
    let edited = [
        environment.name.read(cx).value().trim().to_owned(),
        environment.email.read(cx).value().trim().to_owned(),
    ];
    IDENTITY_KEYS
        .iter()
        .zip(edited)
        .zip(original)
        .filter(|((_, new), old)| *new != old.clone().unwrap_or_default())
        .map(|((key, new), _)| ((*key).to_owned(), (!new.is_empty()).then_some(new)))
        .collect()
}

/// Writes the identity keys of an environment that were changed in the dialog.
fn save_identity(
    environment: &Environment,
    router: &Arc<Router>,
    window: &mut Window,
    cx: &mut App,
) {
    let changes = identity_changes(environment, cx);
    if changes.is_empty() {
        return;
    }
    // What is written now is what a later save compares against.
    if let Some(loaded) = environment.loaded.borrow_mut().as_mut() {
        for (key, value) in &changes {
            if let Some(ix) = IDENTITY_KEYS.iter().position(|k| k == key) {
                loaded[ix] = value.clone();
            }
        }
    }
    let router = Arc::clone(router);
    let distro = environment.distro.clone();
    window
        .spawn(cx, async move |cx| {
            let result = cx
                .background_spawn(async move {
                    let backend = router.environment(distro.as_deref())?;
                    for (key, value) in changes {
                        backend.set_global_config(key, value)?;
                    }
                    Ok::<_, tenon_model::Error>(())
                })
                .await;
            if let Err(error) = result {
                let _ = cx.update(|window, cx| {
                    window.push_notification(
                        super::toast::error(crate::text::error(&error))
                            .title(fl!("preferences-identity-failed")),
                        cx,
                    );
                });
            }
        })
        .detach();
}

/// A language's own name, so users can find theirs whatever the current language.
fn language_name(locale: &str) -> String {
    match locale {
        "en-US" => "English".into(),
        "tr-TR" => "Türkçe".into(),
        other => other.into(),
    }
}

/// Picks a folder with the system's dialog and adds it to the source folders.
fn add_folder(folders: &Entity<Folders>, window: &mut Window, cx: &mut App) {
    let folders = folders.clone();
    super::dialogs::pick_folder(
        fl!("preferences-folders-add"),
        window,
        cx,
        move |path, _, cx| {
            folders.update(cx, |folders, cx| {
                if !folders.0.iter().any(|f| f.eq_ignore_ascii_case(&path)) {
                    folders.0.push(path);
                }
                cx.notify();
            });
        },
    );
}

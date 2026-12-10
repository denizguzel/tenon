//! The preferences dialog, in tabs: General (language, source folders, automatic
//! fetch), Appearance (theme, code font, diffs), Git (commit order, the global identity of
//! each environment) and Integrations (custom commands).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::base::IndexPath;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    dialog::{DialogAction, DialogClose, DialogFooter},
    form::{Field, Form},
    h_flex,
    input::{Input, InputState, Textarea, TextareaState},
    notification::Notification,
    radio::RadioGroup,
    select::{Select, SelectState},
    tab::{Tab, TabBar},
    v_flex,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, Axis, Entity, IntoElement, ParentElement as _, Pixels,
    SharedString, Styled as _, WeakEntity, Window, div, rems,
};
use tenon_backend::Router;

use super::workspace::Workspace;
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
    settings: &Settings,
    router: Arc<Router>,
    distros: Vec<String>,
    window: &mut Window,
    cx: &mut App,
) {
    let mut languages: Vec<Option<String>> = vec![None];
    languages.extend(i18n::available().into_iter().map(Some));
    let draft = cx.new(|_| Draft {
        tab: 0,
        theme: THEMES
            .iter()
            .position(|t| *t == settings.theme)
            .unwrap_or(0),
        syntax_highlight: settings.diff.syntax_highlight,
        change_signs: settings.diff.change_signs,
        gravatar: settings.diff.gravatar,
        sidebar_counts: settings.diff.sidebar_counts,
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
    let order = choice(
        vec![
            fl!("preferences-order-date").into(),
            fl!("preferences-order-topological").into(),
        ],
        Some(usize::from(settings.diff.topological)),
        window,
        cx,
    );
    let folders = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(fl!("preferences-folders-placeholder"))
            .default_value(settings.source_folders.join("; "))
    });
    let commands = cx.new(|cx| {
        TextareaState::new(window, cx)
            .auto_grow(3, 10)
            .placeholder(fl!("preferences-commands-placeholder"))
            .default_value(crate::custom::to_lines(&settings.custom_commands))
    });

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

    let original_theme = settings.theme;
    let confirmed = Rc::new(Cell::new(false));
    window.open_dialog(cx, move |dialog, _, cx| {
        let draft_view = draft.read(cx);
        let tab = draft_view.tab;
        let label = super::theme::zoomed(150., cx);
        let page = match tab {
            0 => general_page(&language, &folders, &fetch, label),
            1 => appearance_page(&draft, &font_size, label, cx),
            2 => git_page(&order, &environments, label, cx),
            _ => integrations_page(&commands),
        };
        let tabs = {
            let draft = draft.clone();
            TabBar::new("preferences-tabs")
                .underline()
                .selected_index(tab)
                .on_click(move |ix, _, cx| {
                    draft.update(cx, |draft, cx| {
                        draft.tab = *ix;
                        cx.notify();
                    });
                })
                .child(Tab::new().label(fl!("preferences-tab-general")))
                .child(Tab::new().label(fl!("preferences-tab-appearance")))
                .child(Tab::new().label(fl!("preferences-tab-git")))
                .child(Tab::new().label(fl!("preferences-tab-integrations")))
        };

        let ok = OkState {
            draft: draft.clone(),
            language: language.clone(),
            languages: languages.clone(),
            fetch: fetch.clone(),
            font_size: font_size.clone(),
            order: order.clone(),
            folders: folders.clone(),
            commands: commands.clone(),
            environments: Rc::clone(&environments),
            router: Arc::clone(&router),
            workspace: workspace.clone(),
        };
        let ok_confirmed = Rc::clone(&confirmed);
        let cancel_workspace = workspace.clone();
        let cancel_confirmed = Rc::clone(&confirmed);
        dialog
            .title(fl!("preferences-title"))
            .w(super::theme::zoomed(640., cx))
            .child(
                v_flex()
                    .gap_4()
                    .child(tabs)
                    .child(div().min_h(rems(24.)).child(page)),
            )
            .footer(
                DialogFooter::new()
                    .child(super::dialogs::slot(DialogClose::new().child(
                        Button::new("cancel").label(fl!("dialog-cancel")).outline(),
                    )))
                    .child(super::dialogs::slot(DialogAction::new().child(
                        Button::new("ok").label(fl!("preferences-save")).primary(),
                    ))),
            )
            .on_ok(move |_, window, cx| {
                ok_confirmed.set(true);
                ok.apply(window, cx);
                true
            })
            .on_close(move |_, window, cx| {
                // Cancelling restores the theme that was previewed.
                if !cancel_confirmed.get() {
                    super::theme::set_preference(original_theme, Some(window), cx);
                    let _ = cancel_workspace.update(cx, |_, cx| cx.notify());
                }
            })
    });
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

fn general_page(
    language: &Entity<Choice>,
    folders: &Entity<InputState>,
    fetch: &Entity<Choice>,
    label: Pixels,
) -> AnyElement {
    let folders_for_button = folders.clone();
    Form::new()
        .label_layout(Axis::Horizontal)
        .label_width(label)
        .child(
            Field::new()
                .label(fl!("preferences-language"))
                .child(Select::new(language).id("pref-language"))
                .description(fl!("preferences-language-restart")),
        )
        .child(
            Field::new()
                .label(fl!("preferences-folders"))
                .child(
                    h_flex().gap_2().child(Input::new(folders).flex_1()).child(
                        Button::new("pref-folders-add")
                            .icon(Ph::FolderOpen)
                            .outline()
                            .tooltip(fl!("preferences-folders-add"))
                            .on_click(move |_, window, cx| {
                                add_folder(&folders_for_button, window, cx)
                            }),
                    ),
                )
                .description(fl!("preferences-folders-description")),
        )
        .child(
            Field::new()
                .label(fl!("preferences-fetch"))
                .child(Select::new(fetch).id("pref-fetch")),
        )
        .into_any_element()
}

fn appearance_page(
    draft: &Entity<Draft>,
    font_size: &Entity<Choice>,
    label: Pixels,
    cx: &App,
) -> AnyElement {
    let view = draft.read(cx);
    let on_theme = {
        let draft = draft.clone();
        move |ix: &usize, window: &mut Window, cx: &mut App| {
            draft.update(cx, |draft, cx| {
                draft.theme = *ix;
                cx.notify();
            });
            super::theme::set_preference(THEMES[*ix], Some(window), cx);
        }
    };
    let check = |id: &'static str, label: String, checked: bool, set: fn(&mut Draft, bool)| {
        let draft = draft.clone();
        Checkbox::new(id)
            .label(label)
            .checked(checked)
            .on_click(move |checked, _, cx| {
                draft.update(cx, |draft, cx| {
                    set(draft, *checked);
                    cx.notify();
                });
            })
    };
    Form::new()
        .label_layout(Axis::Horizontal)
        .label_width(label)
        .child(
            Field::new().label(fl!("preferences-theme")).child(
                RadioGroup::horizontal("pref-theme")
                    .children([fl!("theme-system"), fl!("theme-light"), fl!("theme-dark")])
                    .selected_index(Some(view.theme))
                    .on_change(on_theme),
            ),
        )
        .child(
            Field::new()
                .label(fl!("preferences-code-font-size"))
                .child(Select::new(font_size).id("pref-font-size")),
        )
        .child(
            Field::new().label(fl!("preferences-diff")).child(
                v_flex()
                    .gap_2()
                    .child(check(
                        "pref-syntax",
                        fl!("preferences-syntax-highlight"),
                        view.syntax_highlight,
                        |draft, on| draft.syntax_highlight = on,
                    ))
                    .child(check(
                        "pref-signs",
                        fl!("preferences-change-signs"),
                        view.change_signs,
                        |draft, on| draft.change_signs = on,
                    )),
            ),
        )
        .child(Field::new().label(fl!("preferences-avatars")).child(check(
            "pref-gravatar",
            fl!("preferences-gravatar"),
            view.gravatar,
            |draft, on| draft.gravatar = on,
        )))
        .child(Field::new().label(fl!("preferences-sidebar")).child(check(
            "pref-sidebar-counts",
            fl!("preferences-sidebar-counts"),
            view.sidebar_counts,
            |draft, on| draft.sidebar_counts = on,
        )))
        .into_any_element()
}

fn git_page(
    order: &Entity<Choice>,
    environments: &[Environment],
    label: Pixels,
    cx: &App,
) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    let mut page = v_flex()
        .gap_4()
        .child(
            Form::new()
                .label_layout(Axis::Horizontal)
                .label_width(label)
                .child(
                    Field::new()
                        .label(fl!("preferences-commit-order"))
                        .child(Select::new(order).id("pref-order")),
                ),
        )
        .child(
            v_flex()
                .gap_1()
                .child(div().font_semibold().child(fl!("preferences-identity")))
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(fl!("preferences-identity-description")),
                ),
        );
    for environment in environments {
        let place = match &environment.distro {
            None => fl!("preferences-windows"),
            Some(distro) => fl!("location-wsl", distro = distro.as_str()),
        };
        page = page.child(
            v_flex()
                .gap_2()
                .child(div().text_sm().font_medium().text_color(muted).child(place))
                .child(
                    Form::new()
                        .label_layout(Axis::Horizontal)
                        .label_width(label)
                        .child(
                            Field::new()
                                .label(fl!("repo-settings-name"))
                                .child(Input::new(&environment.name)),
                        )
                        .child(
                            Field::new()
                                .label(fl!("repo-settings-email"))
                                .child(Input::new(&environment.email)),
                        ),
                ),
        );
    }
    page.into_any_element()
}

fn integrations_page(commands: &Entity<TextareaState>) -> AnyElement {
    Form::new()
        .label_layout(Axis::Vertical)
        .child(
            Field::new()
                .label(fl!("preferences-commands"))
                .child(Textarea::new(commands).small())
                .description(fl!("preferences-commands-description")),
        )
        .into_any_element()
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
    order: Entity<Choice>,
    folders: Entity<InputState>,
    commands: Entity<TextareaState>,
    environments: Rc<Vec<Environment>>,
    router: Arc<Router>,
    workspace: WeakEntity<Workspace>,
}

impl OkState {
    fn apply(&self, window: &mut Window, cx: &mut App) {
        let draft = self.draft.read(cx);
        let theme = THEMES[draft.theme];
        let (syntax_highlight, change_signs, gravatar, sidebar_counts) = (
            draft.syntax_highlight,
            draft.change_signs,
            draft.gravatar,
            draft.sidebar_counts,
        );
        let language = selected(&self.language, cx)
            .and_then(|ix| self.languages.get(ix).cloned())
            .flatten();
        let fetch = FETCH_MINUTES[selected(&self.fetch, cx).unwrap_or(2).min(3)];
        let code_font_size = CODE_FONT_SIZES[selected(&self.font_size, cx).unwrap_or(2).min(4)];
        let topological = selected(&self.order, cx) == Some(1);
        let folders: Vec<String> = self
            .folders
            .read(cx)
            .value()
            .split(';')
            .map(str::trim)
            .filter(|folder| !folder.is_empty())
            .map(str::to_owned)
            .collect();
        let commands = crate::custom::parse_lines(&self.commands.read(cx).value());
        super::diff_settings::update(cx, |p| {
            p.syntax_highlight = syntax_highlight;
            p.change_signs = change_signs;
            p.gravatar = gravatar;
            p.sidebar_counts = sidebar_counts;
            p.topological = topological;
            p.code_font_size = code_font_size;
        });
        let _ = self.workspace.update(cx, |workspace, cx| {
            workspace.apply_preferences(theme, language, folders, fetch, commands, cx);
        });
        for environment in self.environments.iter() {
            save_identity(environment, &self.router, window, cx);
        }
    }
}

/// Writes the identity keys of an environment that were changed in the dialog.
fn save_identity(
    environment: &Environment,
    router: &Arc<Router>,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(original) = environment.loaded.borrow().clone() else {
        return;
    };
    let edited = [
        environment.name.read(cx).value().trim().to_owned(),
        environment.email.read(cx).value().trim().to_owned(),
    ];
    let changes: Vec<(String, Option<String>)> = IDENTITY_KEYS
        .iter()
        .zip(edited)
        .zip(original)
        .filter(|((_, new), old)| *new != old.clone().unwrap_or_default())
        .map(|((key, new), _)| ((*key).to_owned(), (!new.is_empty()).then_some(new)))
        .collect();
    if changes.is_empty() {
        return;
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
                        Notification::error(crate::text::error(&error))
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

/// Picks a folder with the system's dialog and adds it to the source folders field.
fn add_folder(folders: &Entity<InputState>, window: &mut Window, cx: &mut App) {
    let folders = folders.clone();
    super::dialogs::pick_folder(
        fl!("preferences-folders-add"),
        window,
        cx,
        move |path, window, cx| {
            folders.update(cx, |input, cx| {
                let current = input.value().trim().trim_end_matches(';').trim().to_owned();
                let value = if current.is_empty() {
                    path
                } else {
                    format!("{current}; {path}")
                };
                input.set_value(value, window, cx);
            });
        },
    );
}

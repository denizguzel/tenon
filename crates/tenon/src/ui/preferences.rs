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
    ActiveTheme as _, Disableable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::{DialogAction, DialogClose, DialogFooter},
    h_flex,
    input::{InputState, TextareaState},
    scroll::ScrollableElement as _,
    select::SelectState,
    v_flex,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, Styled as _, WeakEntity, Window, div, rems,
};
use tenon_backend::Router;

use super::workspace::Workspace;
use crate::hosting::{HostService, ServiceKind};
use crate::i18n::{self, fl};
use crate::settings::{Settings, ThemePreference};
use crate::ui::icons::Ph;

mod ai;
mod pages;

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

/// A place with its own global git config: Windows, or a WSL distribution.
struct Environment {
    distro: Option<String>,
    name: Entity<InputState>,
    email: Entity<InputState>,
    /// The values read when the dialog opened; `None` until they arrive (or if reading
    /// failed), in which case nothing is written back.
    loaded: Rc<RefCell<Option<[Option<String>; 2]>>>,
}

/// Everything the dialog edits: the controls its pages show and Save reads.
#[derive(Clone)]
struct Form {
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
    ai: ai::AiForm,
    router: Arc<Router>,
    workspace: WeakEntity<Workspace>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn open(
    workspace: WeakEntity<Workspace>,
    tab: usize,
    settings: &Settings,
    router: Arc<Router>,
    distros: Vec<String>,
    repo: Option<String>,
    window: &mut Window,
    cx: &mut App,
) {
    let form = Form::new(workspace, tab, settings, router, distros, repo, window, cx);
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
        let body = form.body(&rail_focus, cx);
        let changed = {
            let mut saved = saved_values.borrow_mut();
            let saved = saved.get_or_insert_with(|| form.values(cx));
            form.changed(saved, cx)
        };
        let ok_form = form.clone();
        let ok_values = Rc::clone(&saved_values);
        let ok_saved = Rc::clone(&saved_theme);
        let close_workspace = form.workspace.clone();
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
            .footer(footer(changed))
            // Saving keeps the dialog open, so several changes can be saved and seen in
            // turn; Close leaves.
            .on_ok(move |_, window, cx| {
                let values = ok_form.apply(window, cx);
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

/// The dialog's footer: Close, and Save while there is something to save.
fn footer(changed: bool) -> impl IntoElement {
    super::dialogs::bar(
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
    )
}

/// The choices of the three date and avatar styles, each shown by an example.
fn style_choices(settings: &Settings, window: &mut Window, cx: &mut App) -> [Entity<Choice>; 3] {
    // The last day of February at half past two.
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
    [date_style, clock_style, avatar_style]
}

/// Windows first, then every WSL distribution with a repository open or listed, each with
/// its global git identity being read in the background.
fn environments(
    distros: Vec<String>,
    router: &Arc<Router>,
    window: &mut Window,
    cx: &mut App,
) -> Rc<Vec<Environment>> {
    let environments: Vec<Environment> = std::iter::once(None)
        .chain(distros.into_iter().map(Some))
        .map(|distro| Environment {
            distro,
            name: cx.new(|cx| InputState::new(window, cx)),
            email: cx.new(|cx| InputState::new(window, cx)),
            loaded: Rc::new(RefCell::new(None)),
        })
        .collect();
    for environment in &environments {
        load_identity(environment, router, window, cx);
    }
    Rc::new(environments)
}

impl Form {
    /// Builds the controls with the values of `settings`; `tab` is the section shown first.
    #[allow(clippy::too_many_arguments)]
    fn new(
        workspace: WeakEntity<Workspace>,
        tab: usize,
        settings: &Settings,
        router: Arc<Router>,
        distros: Vec<String>,
        repo: Option<String>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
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
        let [date_style, clock_style, avatar_style] = style_choices(settings, window, cx);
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
        let environments = environments(distros, &router, window, cx);
        // The AI settings in use: generations since the start may have counted usage.
        let ai = ai::AiForm::new(&super::ai::settings(cx), repo, window, cx);
        Self {
            draft,
            language,
            languages,
            fetch,
            font_size,
            date_style,
            clock_style,
            avatar_style,
            order,
            pull_mode,
            git_program,
            folders,
            commands,
            hosting,
            environments,
            ai,
            router,
            workspace,
        }
    }

    /// The navigation and the section it selects.
    fn body(&self, rail_focus: &FocusHandle, cx: &mut App) -> impl IntoElement + use<> {
        let tab = self.draft.read(cx).tab;
        let pages = self.pages(tab, cx);
        let title = sections()[tab.min(TAB_COUNT - 1)].1.clone();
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
                            .child(pages::section_hint(tab)),
                    ),
            )
            .children(pages);
        h_flex()
            .items_start()
            .h(rems(32.))
            .child(pages::navigation(&self.draft, tab, rail_focus, cx))
            .child(content)
    }

    /// The cards of section `tab`.
    fn pages(&self, tab: usize, cx: &mut App) -> Vec<AnyElement> {
        match tab {
            0 => pages::general_page(&self.language, &self.folders, &self.fetch, cx),
            1 => pages::appearance_page(
                &self.draft,
                &self.font_size,
                [&self.date_style, &self.clock_style, &self.avatar_style],
                pages::identity(&self.environments, cx),
                cx,
            ),
            2 => {
                let status = self
                    .workspace
                    .upgrade()
                    .map(|workspace| workspace.read(cx).git.status_text())
                    .unwrap_or_default();
                pages::git_page(
                    &self.draft,
                    &self.order,
                    &self.pull_mode,
                    (&self.git_program, status),
                    &self.environments,
                    cx,
                )
            }
            3 => pages::integrations_page(&self.commands, &self.hosting, cx),
            _ => ai::page(&self.ai, cx),
        }
    }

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
            ai: self.ai.values(cx),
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
        ai::AiForm::apply(&values.ai, cx);
        for environment in self.environments.iter() {
            save_identity(environment, &self.router, window, cx);
        }
        saved
    }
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
    ai: crate::ai::AiSettings,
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
fn sections() -> [(Ph, String); TAB_COUNT] {
    [
        (Ph::SlidersHorizontal, fl!("preferences-tab-general")),
        (Ph::TextAa, fl!("preferences-tab-appearance")),
        (Ph::GitBranch, fl!("preferences-tab-git")),
        (Ph::Package, fl!("preferences-tab-integrations")),
        (Ph::Sparkle, fl!("preferences-tab-ai")),
    ]
}

/// The sections in the rail.
const TAB_COUNT: usize = 5;
pub(super) const INTEGRATIONS_TAB: usize = 3;
pub(super) const AI_TAB: usize = 4;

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

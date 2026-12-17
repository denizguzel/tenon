//! The Preferences dialog: one modal of a fixed size (`tenon_kit::dialog::ModalShell`) with a
//! left navigation (the search, then General, Appearance, Git, Integrations, AI and, under
//! a divider, the open repository's own page) and the selected page of grouped, hairline
//! separated rows on its right, which scrolls inside the dialog. Under 640 px the nav
//! becomes an icon rail. A row with a chevron opens a subpage that slides in with a back
//! button naming its parent. Typing in the search replaces the page with the matching
//! settings, grouped under breadcrumb headers with Show.
//!
//! Every change applies at once: switches, segments, selects and lists when they change,
//! text when its field loses focus or takes Enter, and whatever is left when the dialog
//! closes. Only the language waits for a restart, which a strip at the bottom offers.

use crate::ui::toast::ToastExt as _;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use gpui_kit::base::IndexPath;
use gpui_kit::component::{
    ActiveTheme as _, WindowExt as _,
    input::{InputEvent, InputState, TextareaState},
    select::{SelectEvent, SelectState},
};
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, EventEmitter, FocusHandle,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render, SharedString,
    Styled as _, Subscription, WeakEntity, Window, div,
};
use tenon_backend::Router;
use tenon_kit::controls::{ActionButton, SearchField, SearchSize};
use tenon_kit::dialog::ModalShell;
use tenon_kit::feedback::{Banner, BannerPlacement, Kind};
use tenon_kit::navigation::{NavStack, SettingsNav, slide};
use tenon_kit::setting::SettingsPage;
use tenon_kit::theme::zoomed;

use super::workspace::Workspace;
use crate::hosting::{HostService, ServiceKind};
use crate::i18n::{self, fl};
use crate::settings::{Settings, ThemePreference};
use crate::ui::icons::Ph;

mod ai;
mod pages;
mod repo;
mod search;

const THEMES: [ThemePreference; 3] = [
    ThemePreference::System,
    ThemePreference::Light,
    ThemePreference::Dark,
];
const FETCH_MINUTES: [u32; 4] = [0, 5, 10, 30];
/// The room around the dialog in a small window, in pixels at 100% zoom.
const NAV_MARGIN: f32 = 48.;
/// Below this dialog width the nav shows as an icon rail.
const COMPACT_BELOW: f32 = 640.;
const IDENTITY_KEYS: [&str; 2] = ["user.name", "user.email"];

type Choice = SelectState<Vec<SharedString>>;

/// The tabs, in order; the repository's comes last, after the separator.
const GENERAL: usize = 0;
const APPEARANCE: usize = 1;
const GIT: usize = 2;
pub(super) const INTEGRATIONS_TAB: usize = 3;
pub(super) const AI_TAB: usize = 4;
/// The open repository's own tab (identity, AI and the rest of its `.git/config`). Opening
/// Preferences on it without a repository open shows General.
pub(super) const REPO_TAB: usize = 5;

/// The language Tenon runs in: the setting as it was when Preferences first opened in this
/// process (only Preferences changes it, and only a restart applies it).
static RUNNING_LANGUAGE: OnceLock<Option<String>> = OnceLock::new();

/// The pages opened on top of a tab's own page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sub {
    Folders,
    GitProgram,
    Commands,
    Hosting,
    AiProvider,
    AiPrivacy,
    AiRemotes,
    AiInstructions,
    AiLimit,
    RepoInstructions,
    RepoConfig,
}

impl Sub {
    /// The tab the page belongs to.
    fn tab(self) -> usize {
        match self {
            Sub::Folders => GENERAL,
            Sub::GitProgram => GIT,
            Sub::Commands | Sub::Hosting => INTEGRATIONS_TAB,
            Sub::AiProvider
            | Sub::AiPrivacy
            | Sub::AiRemotes
            | Sub::AiInstructions
            | Sub::AiLimit => AI_TAB,
            Sub::RepoInstructions | Sub::RepoConfig => REPO_TAB,
        }
    }

    fn title(self) -> String {
        match self {
            Sub::Folders => fl!("preferences-folders"),
            Sub::GitProgram => fl!("preferences-git-program"),
            Sub::Commands => fl!("preferences-commands"),
            Sub::Hosting => fl!("preferences-hosting"),
            Sub::AiProvider => fl!("preferences-ai-provider"),
            Sub::AiPrivacy => fl!("preferences-ai-privacy"),
            Sub::AiRemotes => fl!("preferences-ai-off-remotes"),
            Sub::AiInstructions => fl!("preferences-ai-instructions"),
            Sub::AiLimit => fl!("preferences-ai-limit"),
            Sub::RepoInstructions => fl!("preferences-ai-instructions-repo"),
            Sub::RepoConfig => fl!("repo-config-entries"),
        }
    }
}

/// One server in Integrations > Hosting services.
struct HostRow {
    host: Entity<InputState>,
    kind: Entity<Choice>,
    web: Entity<InputState>,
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

/// Every setting the dialog shows apart from the git identities and the repository's
/// config, as they are stored; two equal ones mean nothing changed.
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
    view_switcher: crate::settings::ViewSwitcher,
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

/// The dialog's content: everything it edits, where it is, and what was last applied.
pub(super) struct Preferences {
    workspace: WeakEntity<Workspace>,
    router: Arc<Router>,
    focus: FocusHandle,
    nav: NavStack<Sub>,
    search: Entity<InputState>,
    /// The repository of the active tab, whose own tab shows.
    repo: Option<String>,
    // General
    language: Entity<Choice>,
    languages: Vec<Option<String>>,
    /// The restart strip was put off with Later (until the language changes again).
    later: bool,
    fetch: Entity<Choice>,
    folders: Vec<String>,
    // Appearance
    theme: usize,
    code_font_size: u32,
    date_style: Entity<Choice>,
    clock_style: Entity<Choice>,
    avatar_style: Entity<Choice>,
    syntax_highlight: bool,
    change_signs: bool,
    gravatar: bool,
    sidebar_counts: bool,
    view_switcher: crate::settings::ViewSwitcher,
    // Git
    git_program: Entity<InputState>,
    topological: bool,
    rebase: bool,
    autostash: bool,
    environments: Vec<Environment>,
    /// The environment whose identity shows.
    environment: usize,
    // Integrations
    commands: Entity<TextareaState>,
    hosting: Vec<HostRow>,
    // AI and the repository's tab
    ai: ai::AiForm,
    repo_form: Option<repo::RepoForm>,
    /// What was last applied (or as the dialog opened).
    applied: Values,
    _subscriptions: Vec<Subscription>,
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
    let view =
        cx.new(|cx| Preferences::new(workspace, tab, settings, router, distros, repo, window, cx));
    // The dialog focuses its first focusable element; the view takes that, so it does not
    // open with a focus ring on a field.
    let focus = view.read(cx).focus.clone();
    let first = Rc::new(std::cell::Cell::new(true));
    window.open_dialog(cx, move |dialog, window, cx| {
        if first.replace(false) {
            let focus = focus.clone();
            window.defer(cx, move |window, cx| focus.focus(window, cx));
        }
        let closing = view.clone();
        ModalShell::configure(dialog, cx)
            .child(view.clone())
            // What is still being typed applies as the dialog closes.
            .on_close(move |_, window, cx| {
                closing.update(cx, |this, cx| this.commit(window, cx));
            })
    });
}

/// The choices of the three date and avatar styles, each shown by an example.
fn style_choices(settings: &Settings, window: &mut Window, cx: &mut App) -> [Entity<Choice>; 3] {
    // The 28th of February of this year at half past two: a day above 12, so day and
    // month cannot be mixed up.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(0));
    let example = tenon_model::Signature {
        name: String::new(),
        email: String::new(),
        time: crate::commits::sample_time(now),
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

impl Preferences {
    /// Builds the controls with the values of `settings`; `tab` is the tab shown first.
    #[allow(clippy::too_many_arguments)]
    fn new(
        workspace: WeakEntity<Workspace>,
        tab: usize,
        settings: &Settings,
        router: Arc<Router>,
        distros: Vec<String>,
        repo: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        RUNNING_LANGUAGE.get_or_init(|| settings.language.clone());
        let mut languages: Vec<Option<String>> = vec![None];
        languages.extend(i18n::available().into_iter().map(Some));
        let language_labels: Vec<SharedString> = languages
            .iter()
            .map(|language| SharedString::from(language_label(language.as_deref())))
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
        let [date_style, clock_style, avatar_style] = style_choices(settings, window, cx);
        let git_program = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(fl!("preferences-git-program-placeholder"))
                .default_value(settings.git_program.clone().unwrap_or_default())
        });
        let commands = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(6, 16)
                .placeholder(fl!("preferences-commands-placeholder"))
                .default_value(crate::custom::to_lines(&settings.custom_commands))
        });
        let hosting = settings
            .hosting
            .iter()
            .map(|service| host_row(Some(service), window, cx))
            .collect();
        let environments = environments(distros, &router, window, cx);
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(fl!("preferences-search")));
        // The AI settings in use: generations since the start may have counted usage.
        let ai = ai::AiForm::new(&super::ai::settings(cx), repo.clone(), window, cx);
        // The workspace may be in the middle of an update (it opens Preferences), so the
        // repository is looked up once that is over.
        if repo.is_some() {
            cx.defer_in(window, |this, window, cx| this.load_repo(window, cx));
        }
        let tab = if tab == REPO_TAB && repo.is_none() {
            GENERAL
        } else {
            tab.min(REPO_TAB)
        };

        let mut this = Self {
            workspace,
            router,
            focus: cx.focus_handle(),
            nav: NavStack::new(tab),
            search,
            repo,
            language,
            languages,
            later: false,
            fetch,
            folders: settings.source_folders.clone(),
            theme: THEMES
                .iter()
                .position(|t| *t == settings.theme)
                .unwrap_or(0),
            code_font_size: settings.diff.code_font_size,
            date_style,
            clock_style,
            avatar_style,
            syntax_highlight: settings.diff.syntax_highlight,
            change_signs: settings.diff.change_signs,
            gravatar: settings.diff.gravatar,
            sidebar_counts: settings.diff.sidebar_counts,
            view_switcher: settings.diff.view_switcher,
            git_program,
            topological: settings.diff.topological,
            rebase: settings.pull.rebase,
            autostash: settings.pull.autostash,
            environments,
            environment: 0,
            commands,
            hosting,
            ai,
            repo_form: None,
            applied: Values::placeholder(),
            _subscriptions: Vec::new(),
        };
        this.applied = this.values(cx);
        this.subscribe(window, cx);
        this
    }

    /// Starts reading the open repository's config for its tab.
    fn load_repo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let handle = self
            .workspace
            .upgrade()
            .and_then(|workspace| workspace.read(cx).active_repo_handle(cx));
        let Some(handle) = handle else {
            return;
        };
        let form = repo::RepoForm::new(handle, window, cx);
        self._subscriptions.extend(form.subscribe(window, cx));
        self.repo_form = Some(form);
        cx.notify();
    }

    /// Listens to the fields: the search redraws, choices apply when picked, text when it
    /// is left or confirmed.
    fn subscribe(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut subscriptions = vec![
            cx.subscribe_in(&self.search, window, |_, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe_in(
                &self.language,
                window,
                |this, _, _: &SelectEvent<Vec<SharedString>>, window, cx| {
                    this.later = false;
                    this.changed(window, cx);
                },
            ),
            cx.observe_in(&self.ai.draft, window, |this, _, window, cx| {
                this.changed(window, cx)
            }),
        ];
        for select in [
            &self.fetch,
            &self.date_style,
            &self.clock_style,
            &self.avatar_style,
        ] {
            subscriptions.push(Self::watch_choice(select, window, cx));
        }
        subscriptions.push(Self::watch_text(&self.git_program, window, cx));
        subscriptions.push(Self::watch_text(&self.commands, window, cx));
        for environment in &self.environments {
            subscriptions.push(Self::watch_text(&environment.name, window, cx));
            subscriptions.push(Self::watch_text(&environment.email, window, cx));
        }
        for row in &self.hosting {
            subscriptions.extend(Self::watch_host(row, window, cx));
        }
        for input in self.ai.inputs() {
            subscriptions.push(Self::watch_text(&input, window, cx));
        }
        for textarea in self.ai.textareas() {
            subscriptions.push(Self::watch_text(&textarea, window, cx));
        }
        self._subscriptions = subscriptions;
    }

    /// Applies the settings when `input` loses focus or takes Enter.
    fn watch_text<E: EventEmitter<InputEvent> + 'static>(
        input: &Entity<E>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Subscription {
        cx.subscribe_in(input, window, |this, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                this.changed(window, cx);
            }
        })
    }

    /// Applies the settings when something is picked in `select`.
    fn watch_choice(
        select: &Entity<Choice>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Subscription {
        cx.subscribe_in(
            select,
            window,
            |this, _, _: &SelectEvent<Vec<SharedString>>, window, cx| this.changed(window, cx),
        )
    }

    fn watch_host(row: &HostRow, window: &Window, cx: &mut Context<Self>) -> [Subscription; 3] {
        [
            Self::watch_text(&row.host, window, cx),
            Self::watch_choice(&row.kind, window, cx),
            Self::watch_text(&row.web, window, cx),
        ]
    }

    /// Adds an empty hosting service row.
    fn add_host(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let row = host_row(None, window, cx);
        let subscriptions = Self::watch_host(&row, window, cx);
        self._subscriptions.extend(subscriptions);
        self.hosting.push(row);
        cx.notify();
    }

    /// Applies what changed, then draws again.
    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit(window, cx);
        cx.notify();
    }

    /// Applies every setting that differs from what was last applied, writes the git
    /// identities and repository config entries that were edited.
    fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let values = self.values(cx);
        if values != self.applied {
            self.apply(&values, window, cx);
            self.applied = values;
        }
        for environment in &self.environments {
            save_identity(environment, &self.router, window, cx);
        }
        if let Some(repo) = &mut self.repo_form {
            repo.save(window, cx);
        }
    }

    /// What the dialog shows now.
    fn values(&self, cx: &App) -> Values {
        Values {
            theme: THEMES[self.theme.min(THEMES.len() - 1)],
            syntax_highlight: self.syntax_highlight,
            change_signs: self.change_signs,
            gravatar: self.gravatar,
            sidebar_counts: self.sidebar_counts,
            language: self.selected_language(cx),
            fetch: FETCH_MINUTES[selected(&self.fetch, cx).unwrap_or(2).min(3)],
            code_font_size: self.code_font_size,
            topological: self.topological,
            view_switcher: self.view_switcher,
            pull: crate::settings::PullPreferences {
                rebase: self.rebase,
                autostash: self.autostash,
            },
            date_style: selected(&self.date_style, cx)
                .and_then(|ix| crate::commits::DateStyle::ALL.get(ix).copied())
                .unwrap_or_default(),
            clock_style: selected(&self.clock_style, cx)
                .and_then(|ix| crate::commits::ClockStyle::ALL.get(ix).copied())
                .unwrap_or_default(),
            avatar_style: self.selected_avatar_style(cx),
            git_program: Some(self.git_program.read(cx).value().trim().to_owned())
                .filter(|program| !program.is_empty()),
            folders: self.folders.clone(),
            commands: crate::custom::parse_lines(&self.commands.read(cx).value()),
            ai: self.ai.values(cx),
            hosting: self
                .hosting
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

    /// Stores `values` and puts them to use.
    fn apply(&self, values: &Values, window: &mut Window, cx: &mut App) {
        let values = values.clone();
        cx.set_global(super::sync_dialogs::PullSettings(values.pull));
        super::diff_settings::update(cx, |p| {
            p.syntax_highlight = values.syntax_highlight;
            p.change_signs = values.change_signs;
            p.gravatar = values.gravatar;
            p.sidebar_counts = values.sidebar_counts;
            p.topological = values.topological;
            p.view_switcher = values.view_switcher;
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
    }

    fn selected_language(&self, cx: &App) -> Option<String> {
        selected(&self.language, cx)
            .and_then(|ix| self.languages.get(ix).cloned())
            .flatten()
    }

    fn selected_avatar_style(&self, cx: &App) -> crate::avatar::AvatarStyle {
        selected(&self.avatar_style, cx)
            .and_then(|ix| crate::avatar::AvatarStyle::ALL.get(ix).copied())
            .unwrap_or_default()
    }

    /// The language picked, if Tenon does not run in it yet.
    fn pending_language(&self, cx: &App) -> Option<Option<String>> {
        let picked = self.selected_language(cx);
        let running = RUNNING_LANGUAGE.get().cloned().flatten();
        (picked != running).then_some(picked)
    }

    /// The tabs' titles; the repository's is its folder's name.
    fn tab_title(&self, tab: usize) -> String {
        match tab {
            GENERAL => fl!("preferences-tab-general"),
            APPEARANCE => fl!("preferences-tab-appearance"),
            GIT => fl!("preferences-tab-git"),
            INTEGRATIONS_TAB => fl!("preferences-tab-integrations"),
            AI_TAB => fl!("preferences-tab-ai"),
            _ => self.repo_name(),
        }
    }

    fn tab_icon(tab: usize) -> Ph {
        match tab {
            GENERAL => Ph::SlidersHorizontal,
            APPEARANCE => Ph::PaintBrush,
            GIT => Ph::GitBranch,
            INTEGRATIONS_TAB => Ph::PlugsConnected,
            AI_TAB => Ph::Sparkle,
            _ => Ph::BookBookmark,
        }
    }

    /// The open repository's name, as its tab shows it.
    fn repo_name(&self) -> String {
        self.repo
            .as_deref()
            .map(super::repo_view::repo_title)
            .unwrap_or_default()
    }

    /// A click handler that opens `sub` on top of the current page.
    fn open_sub(
        sub: Sub,
        cx: &Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.nav.push(sub);
            cx.notify();
        })
    }

    /// A click handler that shows `tab`, with `pages` opened on it.
    fn go_to(
        tab: usize,
        pages: Vec<Sub>,
        cx: &Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.clear_search(window, cx);
            this.nav.jump(tab, pages.clone());
            cx.notify();
        })
    }

    /// A click handler that goes back to the parent page.
    fn back(cx: &Context<Self>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(|this, _: &ClickEvent, _, cx| {
            this.nav.pop();
            cx.notify();
        })
    }

    /// A handler for kit controls that report a value (an index, a number), run on the view.
    fn handler<T: 'static>(
        cx: &Context<Self>,
        handle: impl Fn(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) -> impl Fn(T, &mut Window, &mut App) + 'static {
        let view = cx.weak_entity();
        move |value, window, cx| {
            let _ = view.update(cx, |this, cx| handle(this, value, window, cx));
        }
    }

    /// The top of a subpage: back to the tab's page, the title and its hint.
    fn subpage_header(
        &self,
        sub: Sub,
        hint: Option<String>,
        cx: &Context<Self>,
    ) -> tenon_kit::navigation::SubpageHeader {
        let header = tenon_kit::navigation::SubpageHeader::new(
            "pref-back",
            self.tab_title(sub.tab()),
            sub.title(),
        )
        .on_back(Self::back(cx));
        match hint {
            Some(hint) => header.hint(hint),
            None => header,
        }
    }

    fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.search.read(cx).value().is_empty() {
            self.search
                .update(cx, |search, cx| search.set_value("", window, cx));
        }
    }

    fn query(&self, cx: &App) -> SharedString {
        self.search.read(cx).value().trim().to_string().into()
    }

    /// The page of the current tab, or the subpage opened on it.
    fn page(&mut self, cx: &mut Context<Self>) -> SettingsPage {
        match (self.nav.tab(), self.nav.current().copied()) {
            (_, Some(Sub::Folders)) => self.folders_page(cx),
            (_, Some(Sub::GitProgram)) => self.git_program_page(cx),
            (_, Some(Sub::Commands)) => self.commands_page(cx),
            (_, Some(Sub::Hosting)) => self.hosting_page(cx),
            (_, Some(Sub::AiProvider)) => self.ai_provider_page(cx),
            (_, Some(Sub::AiPrivacy)) => self.ai_privacy_page(cx),
            (_, Some(Sub::AiRemotes)) => self.ai_remotes_page(cx),
            (_, Some(Sub::AiInstructions)) => self.ai_instructions_page(cx),
            (_, Some(Sub::AiLimit)) => self.ai_limit_page(cx),
            (_, Some(Sub::RepoInstructions)) => self.repo_instructions_page(cx),
            (_, Some(Sub::RepoConfig)) => self.repo_config_page(cx),
            (APPEARANCE, None) => self.appearance_page(cx),
            (GIT, None) => self.git_page(cx),
            (INTEGRATIONS_TAB, None) => self.integrations_page(cx),
            (AI_TAB, None) => self.ai_page(cx),
            (REPO_TAB, None) if self.repo.is_some() => self.repo_page(cx),
            _ => self.general_page(cx),
        }
    }

    /// The strip at the bottom while a language change waits for a restart.
    fn restart_strip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.later {
            return None;
        }
        let pending = self.pending_language(cx)?;
        let message = match pending.as_deref() {
            None => fl!("preferences-restart-system"),
            Some(locale) => fl!("preferences-restart-to", language = language_name(locale)),
        };
        let later = cx.listener(|this, _: &ClickEvent, _, cx| {
            this.later = true;
            cx.notify();
        });
        let restart = cx.listener(|this, _: &ClickEvent, window, cx| this.restart(window, cx));
        Some(
            Banner::new("pref-restart", Kind::Info, message)
                .placement(BannerPlacement::DialogBottom)
                .icon(Ph::ArrowClockwise)
                .action(
                    ActionButton::ghost("pref-restart-later", fl!("update-later"))
                        .small()
                        .on_click(later),
                )
                .action(
                    ActionButton::primary("pref-restart-now", fl!("preferences-restart-now"))
                        .small()
                        .on_click(restart),
                )
                .into_any_element(),
        )
    }

    /// Saves everything, then starts Tenon again in the new language; open tabs come back.
    fn restart(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit(window, cx);
        // Saved before the new process reads them.
        let _ = self
            .workspace
            .update(cx, |workspace, cx| workspace.remember_window(window, cx));
        let started = std::env::current_exe().and_then(|exe| crate::update::restart(&exe));
        match started {
            Ok(()) => cx.quit(),
            Err(error) => {
                tracing::warn!("restarting for the new language failed: {error}");
                window.push_toast(super::toast::error(fl!("preferences-restart-failed")), cx);
            }
        }
    }

    /// Ctrl+F (Cmd+F) goes to the search; Escape there empties it first.
    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        if keystroke.key == "f" && keystroke.modifiers.secondary(cx) {
            gpui_kit::Focusable::focus_handle(&self.search, cx).focus(window, cx);
            cx.stop_propagation();
        } else if keystroke.key == "escape" && !self.query(cx).is_empty() {
            self.clear_search(window, cx);
            cx.notify();
            cx.stop_propagation();
        }
    }
}

impl Values {
    /// Stands in until the real values are read, right after the view is built.
    fn placeholder() -> Self {
        Self {
            theme: ThemePreference::System,
            syntax_highlight: false,
            change_signs: false,
            gravatar: false,
            sidebar_counts: false,
            language: None,
            fetch: 0,
            code_font_size: 0,
            topological: false,
            view_switcher: Default::default(),
            pull: Default::default(),
            date_style: Default::default(),
            clock_style: Default::default(),
            avatar_style: Default::default(),
            git_program: None,
            folders: Vec::new(),
            commands: Vec::new(),
            hosting: Vec::new(),
            ai: Default::default(),
        }
    }
}

impl Preferences {
    /// Whether the nav shows as an icon rail: when the window leaves the dialog less than
    /// 640 px (at 100% zoom).
    fn compact(&self, window: &Window, cx: &App) -> bool {
        let margin = zoomed(NAV_MARGIN, cx);
        let dialog = zoomed(ModalShell::WIDTH, cx).min(window.viewport_size().width - margin);
        dialog < zoomed(COMPACT_BELOW, cx)
    }
}

impl Render for Preferences {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.query(cx);
        let searching = !query.is_empty();
        let compact = self.compact(window, cx);
        let hint = if cfg!(target_os = "macos") {
            "Cmd+F"
        } else {
            "Ctrl+F"
        };
        let search = SearchField::new(&self.search, fl!("preferences-search"))
            .size(SearchSize::Small)
            .hint(hint);
        let mut nav = SettingsNav::new("pref-nav");
        for tab in GENERAL..REPO_TAB {
            nav = nav.item(Self::tab_icon(tab), self.tab_title(tab));
        }
        if self.repo.is_some() {
            nav = nav
                .divider(fl!("preferences-nav-repository"))
                .trailing(Self::tab_icon(REPO_TAB), self.tab_title(REPO_TAB));
        }
        if searching {
            let counts = self.hit_counts(&query);
            nav = nav.counts(
                (GENERAL..=REPO_TAB)
                    .filter(|tab| *tab != REPO_TAB || self.repo.is_some())
                    .map(|tab| counts[tab]),
            );
        }
        let nav = nav
            .compact(compact)
            .selected((!searching).then(|| self.nav.tab()))
            .on_change(Self::handler(cx, |this, tab, window, cx| {
                this.clear_search(window, cx);
                this.nav.select_tab(tab);
                cx.notify();
            }));
        let nav = if compact { nav } else { nav.search(search) };
        let content = if searching {
            self.results(&query, cx)
        } else {
            let page = self.page(cx);
            slide(
                "pref-page",
                self.nav.direction(),
                self.nav.generation(),
                page,
            )
        };
        // In the rail there is no room for the field in the nav; it tops the page then.
        let compact_search = compact.then(|| {
            div().px_2().pt_3().child(
                SearchField::new(&self.search, fl!("preferences-search"))
                    .size(SearchSize::Small)
                    .hint(hint),
            )
        });
        let mut shell = ModalShell::new(fl!("preferences-title"), fl!("dialog-close"))
            .hint(fl!("preferences-applies-at-once"))
            .nav(nav)
            .children(compact_search)
            .child(content);
        if let Some(strip) = self.restart_strip(cx) {
            shell = shell.strip(strip);
        }
        div()
            .track_focus(&self.focus)
            .w_full()
            .text_color(cx.theme().foreground)
            .on_key_down(cx.listener(Self::on_key))
            .child(shell)
    }
}

/// A hosting service row, filled from `service` or empty.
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

/// Windows first, then every WSL distribution with a repository open or listed, each with
/// its global git identity being read in the background.
fn environments(
    distros: Vec<String>,
    router: &Arc<Router>,
    window: &mut Window,
    cx: &mut App,
) -> Vec<Environment> {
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
    environments
}

/// Lets the user pick the git program with the system's file dialog; it applies at once.
fn pick_git(view: WeakEntity<Preferences>, window: &mut Window, cx: &mut App) {
    let picked = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some(fl!("preferences-git-program-pick").into()),
    });
    window
        .spawn(cx, async move |cx| {
            if let Ok(Ok(Some(paths))) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = cx.update(|window, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.git_program.update(cx, |input, cx| {
                            input.set_value(path.display().to_string(), window, cx)
                        });
                        this.changed(window, cx);
                    });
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
                    window.push_toast(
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

/// A language choice as the select lists it: its own name, or System.
fn language_label(locale: Option<&str>) -> String {
    match locale {
        None => fl!("preferences-language-system"),
        Some(locale) => language_name(locale),
    }
}

/// Picks a folder with the system's dialog and adds it to the source folders.
fn add_folder(view: WeakEntity<Preferences>, window: &mut Window, cx: &mut App) {
    super::dialogs::pick_folder(
        fl!("preferences-folders-add"),
        window,
        cx,
        move |path, window, cx| {
            let _ = view.update(cx, |this, cx| {
                if !this.folders.iter().any(|f| f.eq_ignore_ascii_case(&path)) {
                    this.folders.push(path);
                }
                this.changed(window, cx);
            });
        },
    );
}

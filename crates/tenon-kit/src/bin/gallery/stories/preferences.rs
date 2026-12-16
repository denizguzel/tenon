//! Compositions: the Preferences modal rebuilt from the kit's pieces only.
//!
//! One view serves two stories: `dialog.modal-shell` opens it on General with a language
//! change pending (the restart strip shows), `preferences.b2` on the AI page, whose Provider
//! row drills into its subpage. Tabs, search (with breadcrumb headers and Show), drill-in
//! pages with the slide, switches and segments all work; nothing is saved.

use std::collections::BTreeMap;

use gpui_kit::base::IndexPath;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::select::{Select, SelectState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Subscription, Window, div,
};
use tenon_kit::controls::{
    ActionButton, Link, SearchField, SearchSize, Segment, Segmented, Stepper,
};
use tenon_kit::dialog::ModalShell;
use tenon_kit::feedback::{Banner, BannerPlacement, EmptyState, Kind, StatusCard};
use tenon_kit::foundations::tokens::width;
use tenon_kit::foundations::{Badge, StatusDot, Tone, text};
use tenon_kit::icons::Ph;
use tenon_kit::layout::StatTile;
use tenon_kit::list::{ChoiceList, ChoiceRow, PathRow, Place};
use tenon_kit::navigation::{NavStack, SearchResultHeader, SettingsNav, SubpageHeader, slide};
use tenon_kit::setting::{GroupRow, SettingRow, SettingsGroup, SettingsPage, match_ranges};
use tenon_kit::theme::zoomed;

use super::{Story, specimen};

pub(crate) fn stories() -> Vec<Story> {
    vec![Story {
        id: "preferences.b2",
        section: "Compositions",
        title: "Preferences (B2): AI",
        build: |window, cx| -> AnyView { view(Start::Ai, false, window, cx).into() },
    }]
}

/// The modal, opened on `start`. In a dialog (`in_dialog`) it is the bare shell with its
/// close button; otherwise it is framed on a story page, without one.
pub(crate) fn view(
    start: Start,
    in_dialog: bool,
    window: &mut Window,
    cx: &mut App,
) -> Entity<Preferences> {
    cx.new(|cx| Preferences::new(start, in_dialog, window, cx))
}

/// Where the modal opens. On General a language change is pending, so the restart strip
/// shows.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Start {
    General,
    Ai,
}

/// The pages opened on top of a tab's own page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sub {
    Folders,
    Provider,
}

impl Sub {
    fn title(self) -> &'static str {
        match self {
            Sub::Folders => "Source folders",
            Sub::Provider => "Provider",
        }
    }
}

const GENERAL: usize = 0;
const APPEARANCE: usize = 1;
const GIT: usize = 2;
const INTEGRATIONS: usize = 3;
const AI: usize = 4;
/// The repository's tab, after the separator.
const REPO: usize = 5;

/// The tabs: icon and name.
const TABS: [(Ph, &str); 6] = [
    (Ph::SlidersHorizontal, "General"),
    (Ph::PaintBrush, "Appearance"),
    (Ph::GitBranch, "Git"),
    (Ph::PlugsConnected, "Integrations"),
    (Ph::Sparkle, "AI"),
    (Ph::BookBookmark, "tenon"),
];

const LANGUAGES: [&str; 3] = ["System (English)", "English", "Türkçe"];

/// A setting the search finds: where it lives and what it shows there.
struct Entry {
    tab: usize,
    sub: Option<Sub>,
    group: Option<&'static str>,
    id: &'static str,
    #[allow(dead_code)]
    icon: Option<Ph>,
    title: &'static str,
    value: Option<&'static str>,
    keywords: &'static str,
}

const fn entry(
    tab: usize,
    group: Option<&'static str>,
    id: &'static str,
    icon: Option<Ph>,
    title: &'static str,
    value: Option<&'static str>,
    keywords: &'static str,
) -> Entry {
    Entry {
        tab,
        sub: None,
        group,
        id,
        icon,
        title,
        value,
        keywords,
    }
}

/// Every setting the search knows, in page order.
const ENTRIES: &[Entry] = &[
    entry(
        GENERAL,
        None,
        "language",
        Some(Ph::Translate),
        "Language",
        None,
        "locale türkçe english",
    ),
    entry(
        GENERAL,
        None,
        "fetch",
        Some(Ph::ArrowsClockwise),
        "Fetch automatically",
        None,
        "background remote",
    ),
    entry(
        GENERAL,
        Some("Repositories"),
        "folders",
        Some(Ph::Folders),
        "Source folders",
        Some("3 folders"),
        "palette",
    ),
    entry(
        APPEARANCE,
        None,
        "theme",
        Some(Ph::CircleHalf),
        "Theme",
        None,
        "dark light mode",
    ),
    entry(
        APPEARANCE,
        None,
        "date",
        Some(Ph::CalendarBlank),
        "Date and time",
        None,
        "format clock",
    ),
    entry(
        APPEARANCE,
        Some("Code and diffs"),
        "font",
        Some(Ph::TextAa),
        "Code font size",
        Some("13"),
        "zoom",
    ),
    entry(
        APPEARANCE,
        Some("Code and diffs"),
        "syntax",
        Some(Ph::Palette),
        "Syntax highlighting",
        None,
        "colors tree-sitter",
    ),
    entry(
        APPEARANCE,
        Some("Code and diffs"),
        "signs",
        Some(Ph::PlusMinus),
        "Show + and − marks",
        None,
        "signs diff",
    ),
    entry(
        APPEARANCE,
        Some("Avatars"),
        "gravatar",
        Some(Ph::UserCircle),
        "Load pictures from Gravatar",
        None,
        "avatar picture",
    ),
    entry(
        GIT,
        None,
        "program",
        Some(Ph::Terminal),
        "Git program",
        Some("Find automatically"),
        "path git.exe version",
    ),
    entry(
        GIT,
        None,
        "order",
        Some(Ph::ListNumbers),
        "Commit order",
        None,
        "topological date history",
    ),
    entry(
        GIT,
        Some("Pull"),
        "pull",
        Some(Ph::DownloadSimple),
        "Pull method",
        None,
        "merge rebase",
    ),
    entry(
        GIT,
        Some("Pull"),
        "autostash",
        Some(Ph::Stack),
        "Stash local changes",
        None,
        "autostash",
    ),
    entry(
        GIT,
        Some("Global identity"),
        "name",
        Some(Ph::User),
        "Name",
        None,
        "user.name identity author",
    ),
    entry(
        GIT,
        Some("Global identity"),
        "email",
        Some(Ph::EnvelopeSimple),
        "Email",
        None,
        "user.email identity",
    ),
    entry(
        INTEGRATIONS,
        None,
        "commands",
        Some(Ph::TerminalWindow),
        "Custom commands",
        Some("2 commands"),
        "alias palette",
    ),
    entry(
        INTEGRATIONS,
        None,
        "hosting",
        Some(Ph::Globe),
        "Hosting services",
        Some("1 server"),
        "gitlab bitbucket server",
    ),
    entry(
        AI,
        Some("Where messages come from"),
        "provider",
        Some(Ph::Robot),
        "Provider",
        Some("Claude Code · haiku"),
        "claude codex gemini openai ollama model",
    ),
    entry(
        AI,
        Some("What is sent"),
        "privacy",
        Some(Ph::ShieldCheck),
        "Privacy rules",
        None,
        "secret mask env never send",
    ),
    entry(
        AI,
        Some("What is sent"),
        "remotes",
        Some(Ph::CloudSlash),
        "Off for repositories with these remotes",
        Some("None"),
        "remote url exclude",
    ),
    entry(
        AI,
        Some("How messages are written"),
        "trailer",
        Some(Ph::Signature),
        "Add an Assisted-by trailer",
        None,
        "disclosure trailer",
    ),
    entry(
        AI,
        Some("How messages are written"),
        "limit",
        Some(Ph::Coins),
        "Monthly soft limit",
        Some("None"),
        "cost usd budget price",
    ),
    Entry {
        tab: AI,
        sub: Some(Sub::Provider),
        group: Some("Claude Code"),
        id: "model",
        icon: None,
        title: "Model",
        value: None,
        keywords: "haiku sonnet opus",
    },
    entry(
        REPO,
        Some("Identity"),
        "repo-name",
        Some(Ph::User),
        "Name",
        None,
        "user.name author identity",
    ),
    entry(
        REPO,
        Some("AI"),
        "repo-ai",
        Some(Ph::Sparkle),
        "Use AI in this repository",
        None,
        "ai off",
    ),
];

type Choice = SelectState<Vec<SharedString>>;

/// Search hits in one place: tab, subpage, group and the settings found there.
type Hits<'a> = (usize, Option<Sub>, Option<&'static str>, Vec<&'a Entry>);

pub(crate) struct Preferences {
    in_dialog: bool,
    nav: NavStack<Sub>,
    search: Entity<InputState>,
    language: Entity<Choice>,
    fetch: Entity<Choice>,
    /// The restart strip was put off with Later.
    later: bool,
    theme: usize,
    order: usize,
    pull: usize,
    identity: usize,
    provider: usize,
    font_size: i32,
    flags: BTreeMap<&'static str, bool>,
    name: Entity<InputState>,
    email: Entity<InputState>,
    model: Entity<InputState>,
    repo_name: Entity<InputState>,
    repo_email: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl Preferences {
    fn new(start: Start, in_dialog: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input =
            |placeholder: &str, value: &str, window: &mut Window, cx: &mut Context<Self>| {
                let (placeholder, value) = (placeholder.to_string(), value.to_string());
                cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder(placeholder)
                        .default_value(value)
                })
            };
        let choice =
            |items: &[&str], selected: usize, window: &mut Window, cx: &mut Context<Self>| {
                let items = items.iter().map(|item| SharedString::from(*item)).collect();
                cx.new(|cx| SelectState::new(items, Some(IndexPath::new(selected)), window, cx))
            };
        let search = input("Search settings", "", window, cx);
        let language = choice(
            &LANGUAGES,
            if start == Start::General { 2 } else { 0 },
            window,
            cx,
        );
        let fetch = choice(
            &[
                "Off",
                "Every 5 minutes",
                "Every 10 minutes",
                "Every 30 minutes",
            ],
            2,
            window,
            cx,
        );
        let subscriptions = vec![
            cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.observe(&language, |this, _, cx| {
                this.later = false;
                cx.notify();
            }),
        ];
        Self {
            in_dialog,
            nav: NavStack::new(if start == Start::Ai { AI } else { GENERAL }),
            search,
            language,
            fetch,
            later: false,
            theme: 0,
            order: 0,
            pull: 1,
            identity: 0,
            provider: 0,
            font_size: 13,
            flags: BTreeMap::new(),
            name: input("", "Alex Doe", window, cx),
            email: input("", "alex@example.com", window, cx),
            model: input("haiku", "", window, cx),
            repo_name: input("Alex Doe (global)", "", window, cx),
            repo_email: input("alex@example.com (global)", "alex@work.example", window, cx),
            _subscriptions: subscriptions,
        }
    }

    fn query(&self, cx: &App) -> SharedString {
        self.search.read(cx).value().trim().to_string().into()
    }

    fn language(&self, cx: &App) -> usize {
        self.language
            .read(cx)
            .selected_index(cx)
            .map_or(0, |ix| ix.row)
    }

    fn flag(&self, key: &'static str, default: bool) -> bool {
        self.flags.get(key).copied().unwrap_or(default)
    }

    /// A switch bound to the flag `key`.
    fn switch(
        &self,
        key: &'static str,
        default: bool,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> Switch {
        let view = cx.entity();
        Switch::new(SharedString::from(format!("pref-{key}-switch")))
            .checked(self.flag(key, default))
            .accessibility_label(label)
            .on_click(move |checked: &bool, _, cx| {
                let checked = *checked;
                view.update(cx, |this, cx| {
                    this.flags.insert(key, checked);
                    cx.notify();
                })
            })
    }

    /// A segmented control bound to the index `pick` returns.
    fn segmented(
        &mut self,
        id: &'static str,
        labels: &[&'static str],
        pick: fn(&mut Self) -> &mut usize,
        cx: &mut Context<Self>,
    ) -> Segmented {
        let view = cx.entity();
        Segmented::new(id, labels.iter().map(|label| Segment::new(*label)))
            .selected(*pick(self))
            .on_change(move |ix, _, cx| {
                view.update(cx, |this, cx| {
                    *pick(this) = ix;
                    cx.notify();
                })
            })
    }

    /// A handler that opens `sub` on top of the current page.
    fn open(
        sub: Sub,
        cx: &mut Context<Self>,
    ) -> impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static {
        let view = cx.entity();
        move |_, _, cx| {
            view.update(cx, |this, cx| {
                this.nav.push(sub);
                cx.notify();
            })
        }
    }

    /// A handler that switches to `tab`.
    fn go_to(
        tab: usize,
        cx: &mut Context<Self>,
    ) -> impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static {
        let view = cx.entity();
        move |_, _, cx| {
            view.update(cx, |this, cx| {
                this.nav.select_tab(tab);
                cx.notify();
            })
        }
    }

    fn back(
        cx: &mut Context<Self>,
    ) -> impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static {
        let view = cx.entity();
        move |_, _, cx| {
            view.update(cx, |this, cx| {
                this.nav.pop();
                cx.notify();
            })
        }
    }

    fn input(state: &Entity<InputState>) -> impl IntoElement {
        div()
            .w(width::SETTING_INPUT)
            .child(Input::new(state).small())
    }

    fn select(id: &'static str, state: &Entity<Choice>) -> impl IntoElement {
        div()
            .w(width::SELECT)
            .child(Select::new(state).small().id(id))
    }

    fn general(&mut self, cx: &mut Context<Self>) -> SettingsPage {
        let warning = cx.theme().warning;
        let language = self.language(cx);
        let row = SettingRow::new("pref-language", "Language");
        let row = if language == 0 {
            row.description("Takes effect after restarting Tenon.")
        } else {
            row.rich_description(
                div()
                    .text_color(warning)
                    .child(format!("{} after restarting Tenon.", LANGUAGES[language])),
            )
        };
        SettingsPage::new()
            .hint("Language, background fetching and where your repositories live.")
            .child(
                SettingsGroup::new()
                    .row(row.control(Self::select("pref-language-select", &self.language)))
                    .row(
                        SettingRow::new("pref-fetch", "Fetch automatically")
                            .control(Self::select("pref-fetch-select", &self.fetch)),
                    ),
            )
            .child(
                SettingsGroup::new().title("Repositories").row(
                    SettingRow::new("pref-folders", "Source folders")
                        .description(
                            "The command palette (Ctrl+K) lists the repositories in these folders.",
                        )
                        .value("3 folders")
                        .on_click(Self::open(Sub::Folders, cx)),
                ),
            )
    }

    fn folders(&self, cx: &mut Context<Self>) -> SettingsPage {
        let folders = [
            (r"C:\Users\dev\code", Ph::WindowsLogo, "Windows"),
            (r"D:\work", Ph::WindowsLogo, "Windows"),
            (
                r"\\wsl.localhost\Ubuntu\home\dev\development",
                Ph::FaLinux,
                "Ubuntu",
            ),
        ];
        SettingsPage::new()
            .child(
                SubpageHeader::new("pref-back", "General", "Source folders")
                    .hint("The command palette (Ctrl+K) lists the repositories in these folders.")
                    .on_back(Self::back(cx)),
            )
            .child(
                SettingsGroup::new()
                    .rows(
                        folders
                            .into_iter()
                            .enumerate()
                            .map(|(ix, (path, logo, place))| {
                                GroupRow::bare(
                                    PathRow::new(("pref-folder", ix), path)
                                        .place(Place::new(logo, place))
                                        .on_remove("Remove from the list", |_, _, _| {}),
                                )
                            }),
                    )
                    .footer(
                        ActionButton::new("pref-folder-add", "Add folder…")
                            .small()
                            .icon(Ph::Plus),
                    ),
            )
    }

    fn appearance(&mut self, cx: &mut Context<Self>) -> SettingsPage {
        let view = cx.entity();
        let theme = self.segmented(
            "pref-theme",
            &["System", "Light", "Dark"],
            |this| &mut this.theme,
            cx,
        );
        SettingsPage::new()
            .hint("Theme, fonts, diffs and avatars.")
            .child(
                SettingsGroup::new()
                    .row(SettingRow::new("pref-theme-row", "Theme").control(theme))
                    .row(SettingRow::new("pref-date", "Date and time").value("Dec 15 14:02")),
            )
            .child(
                SettingsGroup::new()
                    .title("Code and diffs")
                    .row(
                        SettingRow::new("pref-font", "Code font size").control(
                            Stepper::new(
                                "pref-font-stepper",
                                self.font_size,
                                "Decrease code font size",
                                "Increase code font size",
                            )
                            .value_label("Code font size")
                            .range(9, 24)
                            .on_change(move |value, _, cx| {
                                view.update(cx, |this, cx| {
                                    this.font_size = value;
                                    cx.notify();
                                })
                            }),
                        ),
                    )
                    .row(
                        SettingRow::new("pref-syntax", "Syntax highlighting").control(self.switch(
                            "syntax",
                            true,
                            "Syntax highlighting",
                            cx,
                        )),
                    )
                    .row(
                        SettingRow::new("pref-signs", "Show + and − marks").control(self.switch(
                            "signs",
                            false,
                            "Show + and − marks",
                            cx,
                        )),
                    ),
            )
            .child(
                SettingsGroup::new().title("Avatars").row(
                    SettingRow::new("pref-gravatar", "Load pictures from Gravatar")
                        .description(
                            "Sends a hash of the email. GitHub private addresses load from GitHub.",
                        )
                        .control(self.switch("gravatar", true, "Load pictures from Gravatar", cx)),
                ),
            )
            .child(
                SettingsGroup::new().title("Sidebar").row(
                    SettingRow::new("pref-counts", "Show how many items each section holds")
                        .control(self.switch("counts", true, "Show counts", cx)),
                ),
            )
    }

    fn git(&mut self, cx: &mut Context<Self>) -> SettingsPage {
        let order = self.segmented(
            "pref-order",
            &["By date", "Branches together"],
            |this| &mut this.order,
            cx,
        );
        let pull = self.segmented("pref-pull", &["Merge", "Rebase"], |this| &mut this.pull, cx);
        let identity = self
            .segmented(
                "pref-identity",
                &["Windows", "Ubuntu"],
                |this| &mut this.identity,
                cx,
            )
            .small();
        SettingsPage::new()
            .hint("The git program, commit order and the identity used for commits.")
            .child(
                SettingsGroup::new()
                    .row(
                        SettingRow::new("pref-program", "Git program")
                            .rich_description(StatusDot::new(Tone::Success, "Git 2.56.0 from PATH"))
                            .value("Find automatically")
                            .on_click(|_, _, _| {}),
                    )
                    .row(
                        SettingRow::new("pref-order-row", "Commit order")
                            .description("How History lists commits.")
                            .control(order),
                    ),
            )
            .child(
                SettingsGroup::new()
                    .title("Pull")
                    .row(
                        SettingRow::new("pref-pull-row", "Pull method")
                            .description("How Pull brings in the remote branch's commits.")
                            .control(pull),
                    )
                    .row(
                        SettingRow::new("pref-autostash", "Stash local changes")
                            .description(
                                "Stashes uncommitted changes before pulling and reapplies them \
                                 afterwards.",
                            )
                            .control(self.switch("autostash", true, "Stash local changes", cx)),
                    ),
            )
            .child(
                SettingsGroup::new()
                    .title("Global identity")
                    .trailing(identity)
                    .row(SettingRow::new("pref-name", "Name").control(Self::input(&self.name)))
                    .row(SettingRow::new("pref-email", "Email").control(Self::input(&self.email)))
                    .footer(
                        h_flex()
                            .flex_wrap()
                            .gap_x_1()
                            .child(
                                "Used for commits in repositories that do not set their own. \
                                 Windows and every WSL distribution keep their own.",
                            )
                            .child(
                                Link::new("pref-identity-repo", "tenon sets its own")
                                    .chevron()
                                    .on_click(Self::go_to(REPO, cx)),
                            ),
                    ),
            )
    }

    fn integrations(&self) -> SettingsPage {
        SettingsPage::new()
            .hint("Custom commands and self-hosted services.")
            .child(
                SettingsGroup::new()
                    .row(
                        SettingRow::new("pref-commands", "Custom commands")
                            .description("Run them from the command palette (Ctrl+K).")
                            .value("2 commands")
                            .on_click(|_, _, _| {}),
                    )
                    .row(
                        SettingRow::new("pref-hosting", "Hosting services")
                            .description(
                                "Self-hosted servers for Open in browser and Create pull request.",
                            )
                            .value("1 server")
                            .on_click(|_, _, _| {}),
                    ),
            )
    }

    fn ai(&self, cx: &mut Context<Self>) -> SettingsPage {
        let on = self.flag("ai", true);
        let description = if on {
            "Claude Code writes them with haiku. Only staged changes are sent, after your OK."
        } else {
            "Nothing is sent until you pick a provider and agree to send your changes there."
        };
        SettingsPage::new()
            .child(
                StatusCard::new(
                    "pref-ai-card",
                    Ph::Sparkle,
                    "Write commit messages with AI",
                    description,
                )
                .control(self.switch("ai", true, "Write commit messages with AI", cx))
                .stats([
                    StatTile::new("ai-stat-month", "This month", "14 messages"),
                    StatTile::new("ai-stat-cost", "Estimated cost", "$0.00").note("subscription"),
                    StatTile::new("ai-stat-state", "In tenon", "On")
                        .dot(Tone::Success)
                        .on_click(Self::go_to(REPO, cx)),
                ])
                .stats_dimmed(!on),
            )
            .child(
                SettingsGroup::new()
                    .title("Where messages come from")
                    .dimmed(!on)
                    .row(
                        SettingRow::new("pref-provider", "Provider")
                            .value("Claude Code · haiku")
                            .disabled(!on)
                            .on_click(Self::open(Sub::Provider, cx)),
                    )
                    .row(
                        SettingRow::new("pref-ai-button", "Show the AI button in the commit box")
                            .description("Ctrl+Shift+M writes a message either way.")
                            .control(
                                self.switch("ai-button", true, "Show the AI button", cx)
                                    .disabled(!on),
                            ),
                    ),
            )
            .child(
                SettingsGroup::new()
                    .title("What is sent")
                    .dimmed(!on)
                    .row(
                        SettingRow::new("pref-privacy", "Privacy rules")
                            .description(
                                "Staged changes only · secrets masked · 9 file patterns never sent",
                            )
                            .on_click(|_, _, _| {}),
                    )
                    .row(
                        SettingRow::new("pref-remotes", "Off for repositories with these remotes")
                            .value("None")
                            .on_click(|_, _, _| {}),
                    )
                    .row(
                        SettingRow::new("pref-last", "What the last request sent")
                            .value("2 min ago")
                            .on_click(|_, _, _| {}),
                    ),
            )
            .child(
                SettingsGroup::new()
                    .title("How messages are written")
                    .dimmed(!on)
                    .row(
                        SettingRow::new("pref-instructions", "Instructions")
                            .value("Your text + CLAUDE.md")
                            .on_click(|_, _, _| {}),
                    )
                    .row(
                        SettingRow::new("pref-trailer", "Add an Assisted-by trailer")
                            .description("Ends messages with “Assisted-by: Claude Code:haiku”.")
                            .control(
                                self.switch("trailer", false, "Add an Assisted-by trailer", cx)
                                    .disabled(!on),
                            ),
                    )
                    .row(
                        SettingRow::new("pref-limit", "Monthly soft limit")
                            .value("None")
                            .on_click(|_, _, _| {}),
                    ),
            )
    }

    fn provider(&self, cx: &mut Context<Self>) -> SettingsPage {
        let view = cx.entity();
        let muted = cx.theme().muted_foreground;
        let claude_code = ChoiceRow::new("Claude Code")
            .description_element(
                h_flex()
                    .flex_wrap()
                    .child("Your own sign-in ·\u{a0}")
                    .child(text::mono(r"~\.local\bin\claude.exe", cx))
                    .child(", version 2.1.347"),
            )
            .trailing(Badge::new("Found").tone(Tone::Success));
        SettingsPage::new()
            .child(
                SubpageHeader::new("pref-back", "AI", "Provider").on_back(Self::back(cx)),
            )
            .child(
                SettingsGroup::new()
                    .row(GroupRow::bare(
                        ChoiceList::new("pref-providers")
                            .divided(true)
                            .selected(self.provider)
                            .on_change(move |ix, _, cx| {
                                view.update(cx, |this, cx| {
                                    this.provider = ix;
                                    cx.notify();
                                })
                            })
                            .row(claude_code)
                            .row(
                                ChoiceRow::new("Claude API key").description(
                                    "Your own key from the Claude Console, billed per request",
                                ),
                            )
                            .row(ChoiceRow::new("OpenAI-compatible or local server").description(
                                "OpenAI, OpenRouter, or Ollama, LM Studio, llama.cpp on this computer",
                            )),
                    ))
                    .footer(
                        h_flex()
                            .flex_wrap()
                            .gap_x_1()
                            .child("Not found on this computer: Codex, Gemini CLI ·")
                            .child(Link::new("pref-look-again", "Look again").on_click(|_, _, _| {})),
                    ),
            )
            .child(
                SettingsGroup::new()
                    .title("Claude Code")
                    .row(
                        SettingRow::new("pref-model", "Model")
                            .description("Leave empty for haiku. Passed to Claude Code as its model.")
                            .control(Self::input(&self.model)),
                    )
                    .row(
                        SettingRow::new("pref-consent", "Sending changes")
                            .description("You agreed on 15 Dec to send staged changes to Claude Code.")
                            .control(ActionButton::new("pref-revoke", "Revoke").small()),
                    )
                    .footer(div().text_color(muted).child(
                        "Tenon runs Claude Code as you installed and signed in to it, and never \
                         reads its credentials. It runs in an empty folder, without tools, and \
                         only sees what Tenon sends.",
                    )),
            )
    }

    fn repo(&self, cx: &mut Context<Self>) -> SettingsPage {
        SettingsPage::new()
            .child(
                h_flex()
                    .px_1()
                    .gap_3()
                    .child(div().min_w_0().flex_1().truncate().child(text::mono(
                        r"\\wsl.localhost\Ubuntu\home\dev\development\tenon",
                        cx,
                    )))
                    .child(div().flex_none().child(text::caption(
                        "Only for this repository. Overrides the other tabs.",
                        cx,
                    ))),
            )
            .child(
                SettingsGroup::new()
                    .title("Identity")
                    .row(
                        SettingRow::new("pref-repo-name", "Name")
                            .control(Self::input(&self.repo_name)),
                    )
                    .row(
                        SettingRow::new("pref-repo-email", "Email")
                            .control(Self::input(&self.repo_email)),
                    )
                    .footer(
                        "Used for commits in this repository only. Leave empty to use your \
                         global git identity.",
                    ),
            )
            .child(
                SettingsGroup::new()
                    .title("AI")
                    .row(
                        SettingRow::new("pref-repo-ai", "Use AI in this repository")
                            .control(self.switch("repo-ai", true, "Use AI in this repository", cx)),
                    )
                    .row(
                        SettingRow::new(
                            "pref-repo-instructions",
                            "Instructions for this repository",
                        )
                        .description("Added after the ones for every repository.")
                        .value("2 lines")
                        .on_click(|_, _, _| {}),
                    ),
            )
            .child(
                SettingsGroup::new().title("Git config").row(
                    SettingRow::new("pref-repo-config", "Other entries in .git/config")
                        .value("3 entries")
                        .on_click(|_, _, _| {}),
                ),
            )
    }

    /// The search results: one group per place, its header a breadcrumb with Show.
    fn results(&self, query: &SharedString, cx: &mut Context<Self>) -> AnyElement {
        let hits = ENTRIES.iter().filter(|entry| {
            !match_ranges(entry.title, query).is_empty()
                || entry.keywords.contains(query.to_lowercase().as_str())
        });
        let mut groups: Vec<Hits> = Vec::new();
        for hit in hits {
            match groups.last_mut() {
                Some((tab, sub, group, rows))
                    if *tab == hit.tab && *sub == hit.sub && *group == hit.group =>
                {
                    rows.push(hit)
                }
                _ => groups.push((hit.tab, hit.sub, hit.group, vec![hit])),
            }
        }
        if groups.is_empty() {
            return div()
                .h_64()
                .child(EmptyState::line(
                    "pref-no-results",
                    format!("No settings match “{query}”."),
                ))
                .into_any_element();
        }
        let page =
            groups.into_iter().enumerate().fold(
                SettingsPage::new(),
                |page, (ix, (tab, sub, group, rows))| {
                    let path = std::iter::once(TABS[tab].1)
                        .chain(sub.map(Sub::title))
                        .chain(group);
                    let view = cx.entity();
                    let search = self.search.clone();
                    let header = SearchResultHeader::new(("pref-show", ix), TABS[tab].0, path)
                        .on_show(move |_, window, cx| {
                            search.update(cx, |state, cx| state.set_value("", window, cx));
                            view.update(cx, |this, cx| {
                                this.nav.jump(tab, sub.into_iter().collect());
                                cx.notify();
                            })
                        });
                    page.child(SettingsGroup::new().title_element(header).rows(
                        rows.into_iter().map(|entry| {
                            let row = SettingRow::new(
                                SharedString::from(format!("pref-hit-{}", entry.id)),
                                entry.title,
                            )
                            .highlight_matches(query.clone());
                            match entry.value {
                                Some(value) => row.value(value),
                                None => row,
                            }
                        }),
                    ))
                },
            );
        page.into_any_element()
    }
}

impl Render for Preferences {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.query(cx);
        let searching = !query.is_empty();
        let view = cx.entity();
        let nav = TABS[..REPO]
            .iter()
            .fold(
                SettingsNav::new("pref-nav").search(
                    SearchField::new(&self.search, "Search settings")
                        .size(SearchSize::Small)
                        .hint("Ctrl+F"),
                ),
                |nav, (icon, label)| nav.item(*icon, *label),
            )
            .divider("This repository")
            .trailing(TABS[REPO].0, TABS[REPO].1)
            .selected((!searching).then(|| self.nav.tab()))
            .on_change({
                let search = self.search.clone();
                move |ix, window, cx| {
                    search.update(cx, |state, cx| state.set_value("", window, cx));
                    view.update(cx, |this, cx| {
                        this.nav.select_tab(ix);
                        cx.notify();
                    })
                }
            });
        let content = if searching {
            self.results(&query, cx)
        } else {
            let page = match (self.nav.tab(), self.nav.current().copied()) {
                (_, Some(Sub::Folders)) => self.folders(cx),
                (_, Some(Sub::Provider)) => self.provider(cx),
                (APPEARANCE, None) => self.appearance(cx),
                (GIT, None) => self.git(cx),
                (INTEGRATIONS, None) => self.integrations(),
                (AI, None) => self.ai(cx),
                (REPO, None) => self.repo(cx),
                _ => self.general(cx),
            };
            slide(
                "pref-page",
                self.nav.direction(),
                self.nav.generation(),
                page,
            )
        };
        let language = self.language(cx);
        let mut shell = ModalShell::new("Preferences", "Close")
            .closable(self.in_dialog)
            .hint("Changes apply at once")
            .nav(nav)
            .child(content);
        if language != 0 && !self.later {
            let later = cx.entity();
            shell = shell.strip(
                Banner::new(
                    "pref-restart",
                    Kind::Info,
                    format!(
                        "Tenon switches to {} when it restarts. Open tabs come back.",
                        LANGUAGES[language]
                    ),
                )
                .placement(BannerPlacement::DialogBottom)
                .icon(Ph::ArrowClockwise)
                .action(
                    ActionButton::ghost("pref-restart-later", "Later")
                        .small()
                        .on_click(move |_, _, cx| {
                            later.update(cx, |this, cx| {
                                this.later = true;
                                cx.notify();
                            })
                        }),
                )
                .action(ActionButton::primary("pref-restart-now", "Restart now").small()),
            );
        }
        if self.in_dialog {
            return shell.into_any_element();
        }
        let theme = cx.theme();
        specimen(
            "Preferences",
            "The Preferences modal from the kit's pieces: ModalShell (fixed 760 by 560), \
             SettingsNav with SearchField and the repository's rows under a divider, SettingsPage, SettingsGroup and SettingRow, StatusCard, \
             SubpageHeader with NavStack and the slide, search results under \
             SearchResultHeader, and the restart strip as a Banner. Changes apply at once; \
             only the language waits for a restart.",
            v_flex().w_full().child(
                div()
                    .w(zoomed(tenon_kit::dialog::ModalShell::WIDTH, cx))
                    .max_w_full()
                    .rounded(theme.radius_lg)
                    .border_1()
                    .border_color(theme.border)
                    .overflow_hidden()
                    .child(shell),
            ),
        )
        .into_any_element()
    }
}

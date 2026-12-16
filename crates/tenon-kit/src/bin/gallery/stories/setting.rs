//! Stories of `tenon_kit::setting`.

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, h_flex,
    input::{Input, InputState, Textarea, TextareaState},
    switch::Switch,
    v_flex,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use tenon_kit::controls::{ActionButton, Link, Segment, Segmented};
use tenon_kit::foundations::tokens::width;
use tenon_kit::foundations::{StatusDot, Tone};
use tenon_kit::icons::Ph;
use tenon_kit::list::{PathRow, Place};
use tenon_kit::navigation::{NavStack, SearchResultHeader, SubpageHeader, slide};
use tenon_kit::setting::{GroupRow, LockedValue, SettingRow, SettingsGroup, SettingsPage, WideRow};

use super::{Story, specimen, stateless, variants};

pub(crate) fn stories() -> Vec<Story> {
    vec![
        Story {
            id: "setting.group",
            section: "Settings",
            title: "Settings group",
            build: |_, cx| stateless(groups, cx),
        },
        Story {
            id: "setting.row",
            section: "Settings",
            title: "Setting row",
            build: |_, cx| stateless(rows, cx),
        },
        Story {
            id: "setting.toggle-row",
            section: "Settings",
            title: "Toggle row",
            build: |_, cx| cx.new(|_| ToggleRows { on: [true, false] }).into(),
        },
        Story {
            id: "setting.wide-row",
            section: "Settings",
            title: "Wide row",
            build: |window, cx| cx.new(|cx| WideRows::new(window, cx)).into(),
        },
        Story {
            id: "setting.locked-value",
            section: "Settings",
            title: "Locked value",
            build: |_, cx| stateless(locked_values, cx),
        },
        Story {
            id: "setting.link",
            section: "Settings",
            title: "Links in settings",
            build: |_, cx| stateless(links, cx),
        },
        Story {
            id: "setting.page",
            section: "Settings",
            title: "Settings page (Git)",
            build: |window, cx| cx.new(|cx| GitPage::new(window, cx)).into(),
        },
    ]
}

/// A segmented control as the B2 pages use it.
fn segmented(id: &'static str, labels: &[&'static str], selected: usize) -> Segmented {
    Segmented::new(id, labels.iter().map(|label| Segment::new(*label))).selected(selected)
}

/// The place badge of a source folder.
fn place(logo: Ph, name: &'static str) -> Place {
    Place::new(logo, name)
}

/// A switch that only shows its state.
fn switch(id: impl Into<gpui_kit::ElementId>, checked: bool, label: &'static str) -> Switch {
    Switch::new(id).checked(checked).accessibility_label(label)
}

fn groups(_: &mut Window, _: &mut App) -> AnyElement {
    let row = |id: &'static str, title: &'static str| {
        SettingRow::new(id, title).control(switch(
            (gpui_kit::ElementId::from(id), "switch"),
            true,
            title,
        ))
    };
    v_flex()
        .child(specimen(
            "Title, trailing element, footer",
            "The heading sits above the rows; the trailing element ends its line. The footer is text \
             or a line of text and links.",
            variants()
                .columns(2)
                .variant(
                    "No title",
                    SettingsGroup::new()
                        .row(row("g-plain-1", "Syntax highlighting"))
                        .row(row("g-plain-2", "Show + and − marks")),
                )
                .variant(
                    "Title",
                    SettingsGroup::new()
                        .title("Code and diffs")
                        .row(row("g-title-1", "Syntax highlighting"))
                        .row(row("g-title-2", "Show + and − marks")),
                )
                .variant(
                    "Title with a trailing segmented switch",
                    SettingsGroup::new()
                        .title("Global identity")
                        .trailing(segmented("g-trailing-seg", &["Windows", "Ubuntu"], 0).small())
                        .row(SettingRow::new("g-trailing-1", "Name").value("Alex Doe"))
                        .row(SettingRow::new("g-trailing-2", "Email").value("alex@example.com")),
                )
                .variant(
                    "Footer with a link",
                    SettingsGroup::new()
                        .title("Identity")
                        .row(SettingRow::new("g-footer-1", "Name").value("Alex Doe"))
                        .footer(
                            h_flex()
                                .flex_wrap()
                                .gap_x_1()
                                .child(
                                    "Used for commits in repositories that do not set their own.",
                                )
                                .child(
                                    Link::new("g-footer-link", "tenon sets its own")
                                        .chevron()
                                        .on_click(|_, _, _| {}),
                                ),
                        ),
                )
                .variant(
                    "Footer with a button",
                    SettingsGroup::new()
                        .row(GroupRow::bare(
                            PathRow::new("g-footer-path", "D:\\work")
                                .place(place(Ph::WindowsLogo, "Windows"))
                                .on_remove("Remove from the list", |_, _, _| {}),
                        ))
                        .footer(
                            v_flex()
                                .items_start()
                                .gap_2()
                                .child(
                                    ActionButton::new("g-footer-add", "Add folder…")
                                        .small()
                                        .icon(Ph::Plus),
                                )
                                .child("Leave the list empty to look nowhere."),
                        ),
                )
                .variant(
                    "Search result: a SearchResultHeader as the title",
                    SettingsGroup::new()
                        .title_element(
                            SearchResultHeader::new(
                                "g-search-show",
                                Ph::TextAa,
                                ["Appearance", "Code and diffs"],
                            )
                            .on_show(|_, _, _| {}),
                        )
                        .row(
                            SettingRow::new("g-search-1", "Code font size")
                                .highlight_matches("font")
                                .value("13"),
                        ),
                ),
        ))
        .child(specimen(
            "Dimmed and empty",
            "Dimmed while the feature its settings belong to is off: faded, the mouse ignored. A \
             group without rows draws nothing (the cell on the right is empty on purpose).",
            variants()
                .columns(2)
                .variant(
                    "Dimmed",
                    SettingsGroup::new()
                        .title("What is sent")
                        .dimmed(true)
                        .row(SettingRow::new("g-dim-1", "Privacy rules").on_click(|_, _, _| {}))
                        .row(
                            SettingRow::new("g-dim-2", "Off for repositories with these remotes")
                                .value("None")
                                .on_click(|_, _, _| {}),
                        ),
                )
                .variant("No rows", SettingsGroup::new().title("Nothing here")),
        ))
        .into_any_element()
}

fn rows(_: &mut Window, cx: &mut App) -> AnyElement {
    let warning = cx.theme().warning;
    v_flex()
        .child(specimen(
            "The right side",
            "A control; a value; a value with a chevron that makes the row a link (hover it: tint and \
             pointer; Tab reaches it and Enter or Space opens it); a chevron alone; nothing.",
            SettingsGroup::new()
                .row(
                    SettingRow::new("r-control", "Syntax highlighting")
                        .control(switch("r-control-switch", true, "Syntax highlighting")),
                )
                .row(
                    SettingRow::new("r-segmented", "Commit order")
                        .description("How History lists commits.")
                        .control(segmented("r-segmented-bar", &["By date", "Branches together"], 0)),
                )
                .row(
                    SettingRow::new("r-button", "Sending changes")
                        .description("You agreed on 15 Dec to send staged changes to Claude Code.")
                        .control(ActionButton::new("r-button-revoke", "Revoke").small()),
                )
                .row(
                    SettingRow::new("r-value", "Last fetch")
                        .value("2 min ago"),
                )
                .row(
                    SettingRow::new("r-link", "Source folders")
                        .description("The command palette lists the repositories in these folders.")
                        .value("3 folders")
                        .on_click(|_, _, _| {}),
                )
                .row(
                    SettingRow::new("r-link-bare", "Privacy rules")
                        .description("Staged changes only · secrets masked · 9 file patterns never sent")
                        .on_click(|_, _, _| {}),
                )
                .row(SettingRow::new("r-nothing", "A row with nothing on the right")),
        ))
        .child(specimen(
            "Title and description",
            "With and without the icon tile; a plain or a rich description.",
            SettingsGroup::new()
                .row(SettingRow::new("r-title", "Title only").control(switch(
                    "r-title-switch",
                    false,
                    "Title only",
                )))
                .row(
                    SettingRow::new("r-desc", "Title and description")
                        .description("Shown when there is no picture for the author.")
                        .control(switch("r-desc-switch", false, "Title and description")),
                )
                .row(
                    SettingRow::new("r-rich", "Git program")
                        .rich_description(StatusDot::new(Tone::Success, "Git 2.56.0 from PATH"))
                        .value("Find automatically")
                        .on_click(|_, _, _| {}),
                )
                .row(
                    SettingRow::new("r-rich-warn", "Language")
                        .rich_description(
                            div()
                                .text_color(warning)
                                .child("Türkçe after restarting Tenon."),
                        )
                        .value("Türkçe"),
                ),
        ))
        .child(specimen(
            "States",
            "Disabled (dimmed, the mouse ignored), highlighted (the setting a search result led \
             to), matches of a search marked in the title, and long text: the title and \
             description wrap, the value is cut short.",
            SettingsGroup::new()
                .row(
                    SettingRow::new("r-disabled", "Disabled with a control")
                        .description("Nothing reacts to the mouse.")
                        .disabled(true)
                        .control(
                            switch("r-disabled-switch", true, "Disabled with a control")
                                .disabled(true),
                        ),
                )
                .row(
                    SettingRow::new("r-disabled-link", "Disabled link")
                        .value("None")
                        .disabled(true)
                        .on_click(|_, _, _| {}),
                )
                .row(
                    SettingRow::new("r-highlighted", "Highlighted")
                        .highlighted(true)
                        .control(switch("r-highlighted-switch", true, "Highlighted")),
                )
                .row(
                    SettingRow::new("r-matches", "Code font size and font of the diff")
                        .highlight_matches("FONT")
                        .value("13"),
                )
                .row(
                    SettingRow::new(
                        "r-long",
                        "Off for repositories whose remotes point at one of these hosts, even when \
                         another remote of the same repository does not",
                    )
                    .description(
                        "One per line. A remote whose URL contains the text matches; * stands for \
                         any text. The list applies to every repository Tenon opens, on Windows \
                         and in every WSL distribution.",
                    )
                    .value("git.example.com, gitlab.internal.example.com, code.example.org")
                    .on_click(|_, _, _| {}),
                ),
        ))
        .into_any_element()
}

/// The wide row story: needs text areas, so it keeps their state.
struct WideRows {
    commands: Entity<TextareaState>,
    disabled: Entity<TextareaState>,
}

impl WideRows {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let textarea = |text: &str, window: &mut Window, cx: &mut Context<Self>| {
            let text = text.to_string();
            cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(3, 8)
                    .default_value(text)
            })
        };
        Self {
            commands: textarea(
                "Last week = log --oneline --since=\"1 week ago\"\nPrune = fetch --prune",
                window,
                cx,
            ),
            disabled: textarea("secrets/**\n*.tfvars", window, cx),
        }
    }
}

impl Render for WideRows {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let border = cx.theme().border;
        v_flex()
            .child(specimen(
                "Control under the title",
                "For controls that need the width: a text area, a list.",
                SettingsGroup::new()
                    .row(
                        WideRow::new("w-commands", "Custom commands")
                            .description("One per line: a name, \"=\", then git's arguments.")
                            .control(Textarea::new(&self.commands).small()),
                    )
                    .row(
                        WideRow::new("w-folders", "Source folders").control(
                            v_flex()
                                .border_y_1()
                                .border_color(border)
                                .child(
                                    PathRow::new("w-folder-0", "C:\\Users\\dev\\code")
                                        .place(place(Ph::WindowsLogo, "Windows"))
                                        .on_remove("Remove from the list", |_, _, _| {}),
                                )
                                .child(
                                    PathRow::new(
                                        "w-folder-1",
                                        "\\\\wsl.localhost\\Ubuntu\\home\\dev\\development",
                                    )
                                    .place(place(Ph::FaLinux, "Ubuntu"))
                                    .border_top(true)
                                    .on_remove("Remove from the list", |_, _, _| {}),
                                ),
                        ),
                    ),
            ))
            .child(specimen(
                "States",
                "Disabled, highlighted, and a search match in the title.",
                SettingsGroup::new()
                    .row(
                        WideRow::new("w-disabled", "Your patterns")
                            .description("One per line, written like .gitignore lines.")
                            .disabled(true)
                            .control(Textarea::new(&self.disabled).small().disabled(true)),
                    )
                    .row(
                        WideRow::new("w-highlighted", "Highlighted")
                            .highlighted(true)
                            .control(div().text_sm().text_color(muted).child("The control.")),
                    )
                    .row(
                        WideRow::new("w-matches", "Instructions for every repository")
                            .highlight_matches("instructions")
                            .control(div().text_sm().text_color(muted).child("The control.")),
                    ),
            ))
    }
}

fn locked_values(_: &mut Window, _: &mut App) -> AnyElement {
    v_flex()
        .child(specimen(
            "Pill",
            "In place of a control for a setting that always holds. With a reason, hovering \
             shows it.",
            variants()
                .variant("Default", LockedValue::new("l-default", "Always"))
                .variant(
                    "With a reason (hover)",
                    LockedValue::new("l-reason", "Always")
                        .reason("Tenon never sends unstaged files, so this cannot be turned off."),
                )
                .variant(
                    "Another icon",
                    LockedValue::new("l-icon", "Never").icon(Ph::Prohibit),
                )
                .variant(
                    "Long label",
                    LockedValue::new("l-long", "Always, in every repository"),
                ),
        ))
        .child(specimen(
            "In rows",
            "",
            SettingsGroup::new()
                .title("Always")
                .row(
                    SettingRow::new("l-staged", "Only staged changes are sent")
                        .description(
                            "Untracked and unstaged files are never sent, not even their names.",
                        )
                        .control(LockedValue::new("l-staged-value", "Always")),
                )
                .row(
                    SettingRow::new("l-secrets", "Secrets are masked")
                        .description(
                            "Private keys, known token formats, password and secret values \
                             become [masked: …].",
                        )
                        .control(
                            LockedValue::new("l-secrets-value", "Always")
                                .reason("Masking cannot be turned off."),
                        ),
                ),
        ))
        .into_any_element()
}

fn links(_: &mut Window, cx: &mut App) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    v_flex()
        .child(specimen(
            "In a footer",
            "controls::Link after a sentence in a group's footer; it takes the footer's text_xs. \
             The Link story (Controls) shows its states.",
            SettingsGroup::new()
                .row(SettingRow::new("k-row", "Provider").value("Claude Code · haiku"))
                .footer(
                    h_flex()
                        .flex_wrap()
                        .gap_x_1()
                        .child("Not found on this computer: Codex, Gemini CLI ·")
                        .child(Link::new("k-footer", "Look again").on_click(|_, _, _| {})),
                ),
        ))
        .child(specimen(
            "With a chevron, to another page",
            "",
            SettingsGroup::new()
                .title("Global identity")
                .row(SettingRow::new("k-name", "Name").value("Alex Doe"))
                .footer(
                    h_flex()
                        .flex_wrap()
                        .gap_x_1()
                        .child("Used for commits in repositories that do not set their own.")
                        .child(
                            Link::new("k-chevron", "tenon sets its own")
                                .chevron()
                                .on_click(|_, _, _| {}),
                        ),
                ),
        ))
        .child(specimen(
            "In a description",
            "",
            SettingsGroup::new().row(
                SettingRow::new("k-desc", "Read the repository's instruction files")
                    .rich_description(
                        h_flex()
                            .flex_wrap()
                            .gap_x_1()
                            .text_color(muted)
                            .child("CLAUDE.md, AGENTS.md and more ·")
                            .child(Link::new("k-desc-link", "Which files").on_click(|_, _, _| {})),
                    ),
            ),
        ))
        .into_any_element()
}

/// The pages of the Git story: the tab's own page and the Git program subpage.
#[derive(Clone, Copy, PartialEq, Eq)]
enum GitSubpage {
    Program,
}

/// B2's Git page rebuilt from the kit: a link row with a status line to its subpage (opened
/// with a `NavStack` and the slide), segmented controls, a switch, and a group with a
/// trailing segmented control and a footer link.
struct GitPage {
    order: usize,
    pull: usize,
    autostash: bool,
    identity: usize,
    nav: NavStack<GitSubpage>,
    program: Entity<InputState>,
    name: Entity<InputState>,
    email: Entity<InputState>,
}

impl GitPage {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input =
            |placeholder: &str, value: &str, window: &mut Window, cx: &mut Context<Self>| {
                let (placeholder, value) = (placeholder.to_string(), value.to_string());
                cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder(placeholder)
                        .default_value(value)
                })
            };
        Self {
            order: 0,
            pull: 1,
            autostash: true,
            identity: 0,
            nav: NavStack::new(0),
            program: input("Find automatically", "", window, cx),
            name: input("", "Alex Doe", window, cx),
            email: input("", "alex@example.com", window, cx),
        }
    }

    /// An `on_change` handler that stores the index in the field `pick` returns.
    fn pick(
        cx: &mut Context<Self>,
        pick: fn(&mut Self) -> &mut usize,
    ) -> impl Fn(usize, &mut Window, &mut App) + 'static {
        let view = cx.entity();
        move |ix, _, cx| {
            view.update(cx, |this, cx| {
                *pick(this) = ix;
                cx.notify();
            })
        }
    }

    fn main_page(&self, cx: &mut Context<Self>) -> SettingsPage {
        let field = |state: &Entity<InputState>| {
            div()
                .w(width::SETTING_INPUT)
                .child(Input::new(state).small())
        };
        SettingsPage::new()
            .title("Git")
            .hint("The git program, pulling and your identity.")
            .child(
                SettingsGroup::new()
                    .row(
                        SettingRow::new("git-program", "Git program")
                            .rich_description(StatusDot::new(Tone::Success, "Git 2.56.0 from PATH"))
                            .value("Find automatically")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.nav.push(GitSubpage::Program);
                                cx.notify();
                            })),
                    )
                    .row(
                        SettingRow::new("git-order", "Commit order")
                            .description("How History lists commits.")
                            .control(
                                segmented(
                                    "git-order-bar",
                                    &["By date", "Branches together"],
                                    self.order,
                                )
                                .on_change(Self::pick(cx, |this| &mut this.order)),
                            ),
                    ),
            )
            .child(
                SettingsGroup::new()
                    .title("Pull")
                    .row(
                        SettingRow::new("git-pull", "Pull method")
                            .description("How Pull brings in the remote branch's commits.")
                            .control(
                                segmented("git-pull-bar", &["Merge", "Rebase"], self.pull)
                                    .on_change(Self::pick(cx, |this| &mut this.pull)),
                            ),
                    )
                    .row(
                        SettingRow::new("git-autostash", "Stash before pulling")
                            .description(
                                "Sets uncommitted changes aside and reapplies them afterwards.",
                            )
                            .on_toggle(cx.listener(|this, _, _, cx| {
                                this.autostash = !this.autostash;
                                cx.notify();
                            }))
                            .control(
                                Switch::new("git-autostash-switch")
                                    .checked(self.autostash)
                                    .accessibility_label("Stash before pulling")
                                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                        this.autostash = *checked;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(
                SettingsGroup::new()
                    .title("Global identity")
                    .trailing(
                        segmented("git-identity-bar", &["Windows", "Ubuntu"], self.identity)
                            .small()
                            .on_change(Self::pick(cx, |this| &mut this.identity)),
                    )
                    .row(SettingRow::new("git-name", "Name").control(field(&self.name)))
                    .row(SettingRow::new("git-email", "Email").control(field(&self.email)))
                    .footer(
                        h_flex()
                            .flex_wrap()
                            .gap_x_1()
                            .child(
                                "Used for commits in repositories that do not set their own. \
                                 Windows and every WSL distribution keep their own.",
                            )
                            .child(
                                Link::new("git-identity-repo", "tenon sets its own")
                                    .chevron()
                                    .on_click(|_, _, _| {}),
                            ),
                    ),
            )
    }

    fn program_page(&self, cx: &mut Context<Self>) -> SettingsPage {
        SettingsPage::new()
            .child(
                SubpageHeader::new("git-program-back", "Git", "Git program")
                    .hint(
                        "For repositories on the Windows disk. Repositories in WSL use the git \
                         inside WSL.",
                    )
                    .on_back(cx.listener(|this, _, _, cx| {
                        this.nav.pop();
                        cx.notify();
                    })),
            )
            .child(
                SettingsGroup::new()
                    .row(
                        WideRow::new("git-program-path", "Path to git").control(
                            v_flex()
                                .gap_2()
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .child(
                                            div().flex_1().child(Input::new(&self.program).small()),
                                        )
                                        .child(
                                            ActionButton::new("git-program-browse", "Browse…")
                                                .small(),
                                        ),
                                )
                                .child(
                                    div().text_xs().child(StatusDot::new(
                                        Tone::Success,
                                        "Git 2.56.0 from PATH.",
                                    )),
                                ),
                        ),
                    )
                    .footer(
                        "Leave it empty to use git from PATH, or where Git for Windows installs \
                         itself. Tenon needs 2.34 or later.",
                    ),
            )
    }
}

impl Render for GitPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = match self.nav.current() {
            Some(GitSubpage::Program) => self.program_page(cx),
            None => self.main_page(cx),
        };
        let theme = cx.theme();
        specimen(
            "Git",
            "B2's Git page from the kit's parts on the dialog's surface. Git program opens its \
             subpage (NavStack and slide); the switches and segments work.",
            div()
                .w_full()
                .px_10()
                .rounded(theme.radius_lg)
                .border_1()
                .border_color(theme.border)
                .bg(theme.sidebar)
                .child(slide(
                    "git-page",
                    self.nav.direction(),
                    self.nav.generation(),
                    page,
                )),
        )
    }
}

/// Rows whose control is a switch: a click anywhere on the row flips it (hover tints it,
/// Tab reaches it, Enter and Space flip it), and a click on the switch itself flips it once.
struct ToggleRows {
    on: [bool; 2],
}

impl Render for ToggleRows {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let row = |ix: usize,
                   id: &'static str,
                   title: &'static str,
                   description: Option<&'static str>,
                   on: bool,
                   cx: &mut Context<Self>| {
            let row = SettingRow::new(id, title)
                .control(
                    Switch::new((gpui_kit::ElementId::from(id), "switch"))
                        .checked(on)
                        .accessibility_label(title)
                        .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                            this.on[ix] = *checked;
                            cx.notify();
                        })),
                )
                .on_toggle(cx.listener(move |this, _, _, cx| {
                    this.on[ix] = !this.on[ix];
                    cx.notify();
                }));
            match description {
                Some(description) => row.description(description),
                None => row,
            }
        };
        let first = row(
            0,
            "toggle-syntax",
            "Syntax highlighting",
            None,
            self.on[0],
            cx,
        );
        let second = row(
            1,
            "toggle-signs",
            "+ and − marks",
            Some("At the start of added and removed lines, besides the colors."),
            self.on[1],
            cx,
        );
        specimen(
            "Click anywhere on the row",
            "A switch row made with `on_toggle`: the title, the description and the empty space \
             flip the switch, and so do Enter and Space on the focused row.",
            SettingsGroup::new().row(first).row(second),
        )
        .into_any_element()
    }
}

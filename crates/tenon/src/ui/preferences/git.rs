//! The Git tab: the global identity of each environment, pulling and fetching, custom
//! commands, hosting services and the git program.

use gpui_kit::component::{
    Sizable as _, h_flex,
    input::{Input, Textarea},
    select::Select,
};
use gpui_kit::{
    ClickEvent, Context, ParentElement as _, Styled as _, div, prelude::FluentBuilder as _,
};
use tenon_kit::controls::{ActionButton, Link, Segment, Segmented};
use tenon_kit::foundations::text;
use tenon_kit::foundations::tokens::width;
use tenon_kit::list::EditRow;
use tenon_kit::setting::{GroupRow, SettingRow, SettingsGroup, SettingsPage, WideRow};

use super::pages::{MEDIUM, input, place, select};
use super::{Environment, GIT, Preferences, REPO_TAB, Sub, pick_git};
use crate::i18n::{fl, fl_os};
use crate::ui::icons::Ph;

impl Preferences {
    pub(super) fn git_page(&mut self, cx: &mut Context<Self>) -> SettingsPage {
        let pull = Segmented::new(
            "pref-pull-mode",
            [
                Segment::new(fl!("preferences-pull-merge")),
                Segment::new(fl!("preferences-pull-rebase")),
            ],
        )
        .small()
        .selected(usize::from(self.rebase))
        .on_change(Self::handler(cx, |this, ix: usize, window, cx| {
            this.rebase = ix == 1;
            this.changed(window, cx);
        }));
        let commands = crate::custom::parse_lines(&self.commands.read(cx).value()).len();
        SettingsPage::new()
            .title(self.tab_title(GIT))
            .child(self.identity_group(cx))
            .child(
                SettingsGroup::new()
                    .title(fl!("preferences-sync"))
                    .row(
                        SettingRow::new("pref-pull-row", fl!("preferences-pull-mode"))
                            .control(pull),
                    )
                    .row(
                        Self::toggle_row(
                            "pref-autostash-row",
                            "pref-autostash",
                            fl!("preferences-pull-autostash"),
                            self.autostash,
                            |this, on| this.autostash = on,
                            cx,
                        )
                        .description(fl!("preferences-pull-autostash-description")),
                    )
                    .row(
                        SettingRow::new("pref-fetch", fl!("preferences-fetch")).control(select(
                            &self.fetch,
                            "pref-fetch-select",
                            MEDIUM,
                        )),
                    ),
            )
            .child(
                SettingsGroup::new()
                    .title(fl!("preferences-tools"))
                    .row(
                        SettingRow::new("pref-commands", fl!("preferences-commands"))
                            .description(fl!("preferences-commands-summary"))
                            .value(fl!("preferences-commands-count", count = commands))
                            .on_click(Self::open_sub(Sub::Commands, cx)),
                    )
                    .row(
                        SettingRow::new("pref-hosting", fl!("preferences-hosting"))
                            .description(fl!("preferences-hosting-summary"))
                            .value(fl!("preferences-hosting-count", count = self.hosting.len()))
                            .on_click(Self::open_sub(Sub::Hosting, cx)),
                    ),
            )
            .child(self.git_program_group(cx))
    }

    /// The global identity of one environment at a time; a segmented switch picks Windows
    /// or a WSL distribution when there is more than one.
    fn identity_group(&self, cx: &mut Context<Self>) -> SettingsGroup {
        let ix = self
            .environment
            .min(self.environments.len().saturating_sub(1));
        let mut group = SettingsGroup::new().title(fl!("preferences-identity"));
        if self.environments.len() > 1 {
            let places = self.environments.iter().map(|environment| {
                let (logo, name) = place(environment.distro.as_deref());
                Segment::new(name).icon(logo)
            });
            group = group.trailing(
                Segmented::new("pref-identity-place", places)
                    .small()
                    .selected(ix)
                    .on_change(Self::handler(cx, |this, ix: usize, _, cx| {
                        this.environment = ix;
                        cx.notify();
                    })),
            );
        }
        let Some(environment) = self.environments.get(ix) else {
            return group;
        };
        let description = fl_os!(
            "preferences-identity-description",
            "preferences-identity-description-macos",
            "preferences-identity-description-linux"
        );
        let footer = h_flex()
            .flex_wrap()
            .gap_x_1()
            .child(div().w_full().child(description))
            .when(self.repo.is_some(), |this| {
                this.child(
                    Link::new(
                        "pref-identity-repo",
                        fl!("preferences-identity-repo-link", name = self.repo_name()),
                    )
                    .chevron()
                    .on_click(Self::go_to(REPO_TAB, Vec::new(), cx)),
                )
            });
        group
            .row(identity_row("pref-identity-name", environment, true))
            .row(identity_row("pref-identity-email", environment, false))
            .footer(footer)
    }

    /// The git program: its path with Browse, the git found, and what an empty field means.
    fn git_program_group(&self, cx: &mut Context<Self>) -> SettingsGroup {
        let status = self
            .workspace
            .upgrade()
            .map(|workspace| workspace.read(cx).git.status_text())
            .unwrap_or_default();
        let view = cx.weak_entity();
        let browse = ActionButton::new("pref-git-browse", fl!("preferences-git-program-browse"))
            .small()
            .on_click(move |_, window, cx| pick_git(view.clone(), window, cx));
        SettingsGroup::new()
            .row(
                WideRow::new("pref-git-program", fl!("preferences-git-program"))
                    .description(status)
                    .control(
                        h_flex()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(&self.git_program).small()),
                            )
                            .child(browse),
                    ),
            )
            .footer(fl_os!(
                "preferences-git-program-description",
                "preferences-git-program-description-macos",
                "preferences-git-program-description-linux"
            ))
    }

    pub(super) fn commands_page(&mut self, cx: &mut Context<Self>) -> SettingsPage {
        SettingsPage::new()
            .child(self.subpage_header(Sub::Commands, None, cx))
            .child(
                SettingsGroup::new()
                    .row(GroupRow::custom(
                        div()
                            .flex_1()
                            .min_w_0()
                            .py_1()
                            .child(Textarea::new(&self.commands).small()),
                    ))
                    .footer(fl_os!(
                        "preferences-commands-description",
                        "preferences-commands-description-macos"
                    )),
            )
    }

    /// The hosting service rows: host, kind and web address, each with a remove button,
    /// and Add server under them.
    pub(super) fn hosting_page(&mut self, cx: &mut Context<Self>) -> SettingsPage {
        let mut rows: Vec<GroupRow> = Vec::new();
        if !self.hosting.is_empty() {
            rows.push(GroupRow::custom(
                EditRow::header("pref-host-header")
                    .field(fl!("preferences-hosting-host"))
                    .fixed_field(width::SELECT, fl!("preferences-hosting-kind"))
                    .field(fl!("preferences-hosting-web")),
            ));
        }
        for (ix, row) in self.hosting.iter().enumerate() {
            let host = row.host.read(cx).value();
            rows.push(GroupRow::custom(
                EditRow::new(("pref-host", ix), host)
                    .field(Input::new(&row.host).small())
                    .fixed_field(
                        width::SELECT,
                        Select::new(&row.kind).small().id(("pref-host-kind", ix)),
                    )
                    .field(Input::new(&row.web).small())
                    .on_remove(
                        fl!("preferences-hosting-remove"),
                        cx.listener(move |this, _: &ClickEvent, window, cx| {
                            if ix < this.hosting.len() {
                                this.hosting.remove(ix);
                            }
                            this.changed(window, cx);
                        }),
                    ),
            ));
        }
        let add = ActionButton::new("pref-host-add", fl!("preferences-hosting-add"))
            .small()
            .icon(Ph::Plus)
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.add_host(window, cx)));
        let mut group = SettingsGroup::new().rows(rows).footer(add);
        if self.hosting.is_empty() {
            // A group without rows draws nothing, Add server included.
            group = group.row(GroupRow::custom(text::muted(
                fl!("preferences-hosting-empty"),
                cx,
            )));
        }
        SettingsPage::new()
            .child(self.subpage_header(
                Sub::Hosting,
                Some(fl!("preferences-hosting-description")),
                cx,
            ))
            .child(group)
    }
}

/// The name or email of an environment's global identity.
fn identity_row(id: &'static str, environment: &Environment, name: bool) -> SettingRow {
    let (title, state) = if name {
        (fl!("repo-settings-name"), &environment.name)
    } else {
        (fl!("repo-settings-email"), &environment.email)
    };
    SettingRow::new(id, title).control(input(state))
}

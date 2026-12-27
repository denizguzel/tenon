//! The General and Appearance tabs, the source folders' subpage, and the controls the
//! tabs share.

use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, h_flex, input::Input, select::Select, switch::Switch,
    tooltip::Tooltip,
};
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Rems, Role, StatefulInteractiveElement as _, Styled as _, div, px, rems,
};
use tenon_kit::controls::{ActionButton, Segment, Segmented, Stepper};
use tenon_kit::foundations::text;
use tenon_kit::foundations::tokens::width;
use tenon_kit::list::{PathRow, Place};
use tenon_kit::setting::{GroupRow, SettingRow, SettingsGroup, SettingsPage};
use tenon_kit::theme::CODE_FONT_SIZE_RANGE;

use super::{APPEARANCE, Choice, GENERAL, Preferences, Sub, THEMES, add_folder, language_label};
use crate::i18n::{fl, fl_os};
use crate::settings::ViewSwitcher;
use crate::ui::icons::{LOCAL_LOGO, Ph};

/// The widths of a row's controls, sized to what they show.
pub(super) const SHORT: Rems = rems(9.);
pub(super) const MEDIUM: Rems = rems(11.5);
pub(super) const LONG: Rems = rems(14.);
const FIELD: Rems = rems(13.);

/// A select of `width` for the right side of a row.
pub(super) fn select(state: &Entity<Choice>, id: &'static str, width: Rems) -> impl IntoElement {
    div().w(width).child(Select::new(state).small().id(id))
}

/// A one-line input for the right side of a row.
pub(super) fn input(state: &Entity<gpui_kit::component::input::InputState>) -> impl IntoElement {
    div().w(FIELD).child(Input::new(state).small())
}

/// The name of the place a global identity or a folder belongs to: the platform, or a WSL
/// distribution, with its logo.
pub(super) fn place(distro: Option<&str>) -> (Ph, String) {
    match distro {
        None => (
            LOCAL_LOGO,
            fl_os!(
                "preferences-windows",
                "preferences-windows-macos",
                "preferences-windows-linux"
            ),
        ),
        Some(distro) => (Ph::FaLinux, fl!("location-wsl", distro = distro)),
    }
}

impl Preferences {
    /// A switch bound to one of the view's flags; it applies at once.
    pub(super) fn switch(
        id: &'static str,
        label: String,
        checked: bool,
        set: fn(&mut Self, bool),
        cx: &Context<Self>,
    ) -> Switch {
        Switch::new(id)
            .checked(checked)
            .accessibility_label(label)
            .on_click(cx.listener(move |this, checked: &bool, window, cx| {
                set(this, *checked);
                this.changed(window, cx);
            }))
    }

    /// A row with a switch bound to one of the view's flags. A click anywhere on the row
    /// flips it, and applies at once like the switch does.
    pub(super) fn toggle_row(
        row_id: &'static str,
        switch_id: &'static str,
        title: String,
        checked: bool,
        set: fn(&mut Self, bool),
        cx: &Context<Self>,
    ) -> SettingRow {
        SettingRow::new(row_id, title.clone())
            .control(Self::switch(switch_id, title, checked, set, cx))
            .on_toggle(cx.listener(move |this, _: &ClickEvent, window, cx| {
                set(this, !checked);
                this.changed(window, cx);
            }))
    }

    pub(super) fn general_page(&mut self, cx: &mut Context<Self>) -> SettingsPage {
        let warning = cx.theme().warning;
        let language = SettingRow::new("pref-language", fl!("preferences-language"));
        let language = match self.pending_language(cx) {
            Some(pending) => {
                let text = match pending.as_deref() {
                    None => fl!("preferences-language-pending-system"),
                    Some(locale) => fl!(
                        "preferences-language-pending",
                        language = language_label(Some(locale))
                    ),
                };
                language.rich_description(div().text_color(warning).child(text))
            }
            None => language.description(fl!("preferences-language-restart")),
        };
        SettingsPage::new().title(self.tab_title(GENERAL)).child(
            SettingsGroup::new()
                .row(language.control(select(&self.language, "pref-language-select", SHORT)))
                .row(
                    SettingRow::new("pref-folders", fl!("preferences-folders"))
                        .description(fl_os!(
                            "preferences-folders-description",
                            "preferences-folders-description-macos"
                        ))
                        .value(fl!("preferences-folders-count", count = self.folders.len()))
                        .on_click(Self::open_sub(Sub::Folders, cx)),
                ),
        )
    }

    /// The source folders, one per row with where it lives and a remove button, and Add
    /// folder under them.
    pub(super) fn folders_page(&mut self, cx: &mut Context<Self>) -> SettingsPage {
        let mut rows: Vec<GroupRow> = Vec::new();
        if self.folders.is_empty() {
            rows.push(GroupRow::custom(text::muted(
                fl!("preferences-folders-empty"),
                cx,
            )));
        }
        for (ix, path) in self.folders.iter().enumerate() {
            let (logo, name, shown) = match tenon_backend::locate(path) {
                tenon_backend::Location::Wsl { distro, path } => {
                    let (logo, name) = place(Some(&distro));
                    (logo, name, path)
                }
                tenon_backend::Location::Local(path) => {
                    let (logo, name) = place(None);
                    (logo, name, path)
                }
            };
            let remove = cx.listener(move |this, _: &ClickEvent, window, cx| {
                if ix < this.folders.len() {
                    this.folders.remove(ix);
                }
                this.changed(window, cx);
            });
            rows.push(GroupRow::bare(
                PathRow::new(("pref-folder", ix), shown)
                    .place(Place::new(logo, name))
                    .on_remove(fl!("preferences-folders-remove"), remove),
            ));
        }
        let view = cx.weak_entity();
        SettingsPage::new()
            .child(self.subpage_header(
                Sub::Folders,
                Some(fl_os!(
                    "preferences-folders-description",
                    "preferences-folders-description-macos"
                )),
                cx,
            ))
            .child(
                SettingsGroup::new().rows(rows).footer(
                    ActionButton::new("pref-folders-add", fl!("preferences-folders-add"))
                        .small()
                        .icon(Ph::Plus)
                        .on_click(move |_, window, cx| add_folder(view.clone(), window, cx)),
                ),
            )
    }

    pub(super) fn appearance_page(&mut self, cx: &mut Context<Self>) -> SettingsPage {
        let themes = [
            (Ph::Monitor, fl!("theme-system")),
            (Ph::Sun, fl!("theme-light")),
            (Ph::Moon, fl!("theme-dark")),
        ];
        let theme = Segmented::new(
            "pref-theme",
            themes
                .into_iter()
                .map(|(icon, label)| Segment::new(label).icon(icon)),
        )
        .small()
        .selected(self.theme)
        .on_change(Self::handler(cx, |this, ix: usize, window, cx| {
            this.theme = ix.min(THEMES.len() - 1);
            crate::ui::theme::set_preference(THEMES[this.theme], Some(window), cx);
            this.changed(window, cx);
        }));
        let font_size = Stepper::new(
            "pref-font-size",
            i32::try_from(self.code_font_size).unwrap_or(i32::MAX),
            fl!("preferences-code-font-smaller"),
            fl!("preferences-code-font-larger"),
        )
        .value_label(fl!("preferences-code-font-size"))
        .range(
            i32::try_from(CODE_FONT_SIZE_RANGE.0).unwrap_or(0),
            i32::try_from(CODE_FONT_SIZE_RANGE.1).unwrap_or(i32::MAX),
        )
        .on_change(Self::handler(cx, |this, size: i32, window, cx| {
            this.code_font_size = u32::try_from(size).unwrap_or(this.code_font_size);
            this.changed(window, cx);
        }));
        let date = h_flex()
            .gap_2()
            .child(
                div()
                    .w(width::FIELD_NARROW)
                    .child(Select::new(&self.date_style).small().id("pref-date-style")),
            )
            .child(
                div().w(width::FIELD_NARROW).child(
                    Select::new(&self.clock_style)
                        .small()
                        .id("pref-clock-style"),
                ),
            );
        let views = Segmented::new(
            "pref-views",
            [
                Segment::new(fl!("preferences-views-toolbar")),
                Segment::new(fl!("preferences-views-sidebar")),
                Segment::new(fl!("preferences-views-rail")),
            ],
        )
        .small()
        .selected(
            ViewSwitcher::ALL
                .iter()
                .position(|switcher| *switcher == self.view_switcher),
        )
        .on_change(Self::handler(cx, |this, ix: usize, window, cx| {
            if let Some(switcher) = ViewSwitcher::ALL.get(ix).copied() {
                this.view_switcher = switcher;
                this.changed(window, cx);
            }
        }));
        let order = Segmented::new(
            "pref-order",
            [
                Segment::new(fl!("preferences-order-date")),
                Segment::new(fl!("preferences-order-topological")),
            ],
        )
        .small()
        .selected(usize::from(self.topological))
        .on_change(Self::handler(cx, |this, ix: usize, window, cx| {
            this.topological = ix == 1;
            this.changed(window, cx);
        }));
        let preview = self.avatar_preview(cx);
        SettingsPage::new()
            .title(self.tab_title(APPEARANCE))
            .child(
                SettingsGroup::new().row(
                    SettingRow::new("pref-theme-row", fl!("preferences-theme")).control(theme),
                ),
            )
            .child(
                SettingsGroup::new()
                    .title(fl!("preferences-layout"))
                    .row(
                        SettingRow::new("pref-views-row", fl!("preferences-views"))
                            .description(fl!("preferences-views-hint"))
                            .control(views),
                    )
                    .row(Self::toggle_row(
                        "pref-counts-row",
                        "pref-sidebar-counts",
                        fl!("preferences-sidebar-counts"),
                        self.sidebar_counts,
                        |this, on| this.sidebar_counts = on,
                        cx,
                    )),
            )
            .child(
                SettingsGroup::new()
                    .title(fl!("preferences-diff"))
                    .row(
                        SettingRow::new("pref-font", fl!("preferences-code-font-size"))
                            .control(font_size),
                    )
                    .row(Self::toggle_row(
                        "pref-syntax-row",
                        "pref-syntax",
                        fl!("preferences-syntax-highlight"),
                        self.syntax_highlight,
                        |this, on| this.syntax_highlight = on,
                        cx,
                    ))
                    .row(
                        Self::toggle_row(
                            "pref-signs-row",
                            "pref-signs",
                            fl!("preferences-change-signs"),
                            self.change_signs,
                            |this, on| this.change_signs = on,
                            cx,
                        )
                        .description(fl!("preferences-change-signs-description")),
                    ),
            )
            .child(
                SettingsGroup::new()
                    .title(fl!("preferences-history"))
                    .row(
                        SettingRow::new("pref-order-row", fl!("preferences-commit-order"))
                            .description(fl!("preferences-commit-order-description"))
                            .control(order),
                    )
                    .row(
                        SettingRow::new("pref-date", fl!("preferences-date-format")).control(date),
                    ),
            )
            .child(
                SettingsGroup::new()
                    .title(fl!("preferences-avatars"))
                    .row(
                        Self::toggle_row(
                            "pref-gravatar-row",
                            "pref-gravatar",
                            fl!("preferences-gravatar"),
                            self.gravatar,
                            |this, on| this.gravatar = on,
                            cx,
                        )
                        .description(fl!("preferences-gravatar-description")),
                    )
                    .row(
                        SettingRow::new("pref-avatar-row", fl!("preferences-avatar-style"))
                            .description(fl!("preferences-avatar-style-description"))
                            .control(h_flex().gap_3().child(preview).child(select(
                                &self.avatar_style,
                                "pref-avatar-style",
                                LONG,
                            ))),
                    ),
            )
    }

    /// The name and email the avatar preview shows: the first environment's global identity,
    /// or a stand-in while it is empty.
    fn preview_identity(&self, cx: &App) -> (String, String) {
        let value = |state: Option<&Entity<gpui_kit::component::input::InputState>>| {
            state
                .map(|state| state.read(cx).value().trim().to_owned())
                .filter(|value| !value.is_empty())
        };
        let first = self.environments.first();
        (
            value(first.map(|e| &e.name)).unwrap_or_else(|| "Tenon".to_owned()),
            value(first.map(|e| &e.email)).unwrap_or_else(|| "tenon@example.com".to_owned()),
        )
    }

    /// The avatar the identity would get with the choices made here; a generated one gives
    /// way to another when clicked.
    fn avatar_preview(&self, cx: &mut Context<Self>) -> AnyElement {
        let (name, email) = self.preview_identity(cx);
        let style = self.selected_avatar_style(cx);
        let size = 32.;
        let (picture, generated) =
            crate::ui::avatars::preview(&name, &email, self.gravatar, style, px(size), cx);
        let preview = div().id("pref-avatar-preview").flex_none().child(picture);
        if !generated {
            return preview.into_any_element();
        }
        let tooltip = fl!("avatar-shuffle-tooltip");
        preview
            .role(Role::Button)
            .aria_label(fl!("avatar-shuffle-tooltip"))
            .cursor_pointer()
            .rounded(px(size * 0.3))
            .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
            .on_click(move |_: &ClickEvent, _, cx| crate::ui::avatars::shuffle(&email, cx))
            .into_any_element()
    }
}

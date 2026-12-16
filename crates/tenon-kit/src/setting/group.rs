//! [`SettingsGroup`]: a titled card of setting rows.

use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _,
    Window, div, prelude::FluentBuilder as _, relative,
};

use super::{SettingRow, WideRow};
use crate::feedback::Dimmed;
use crate::foundations::tokens::height;

/// One row of a [`SettingsGroup`], made from a [`SettingRow`] or a [`WideRow`] (`From`),
/// or from any other element: laid out like a setting row ([`GroupRow::custom`], the usual
/// padding and height, its children in a line; also `From<AnyElement>`) or drawn as it is
/// ([`GroupRow::bare`]).
pub struct GroupRow(Kind);

enum Kind {
    Setting(Box<SettingRow>),
    Wide(Box<WideRow>),
    Custom(AnyElement),
    Bare(AnyElement),
}

impl GroupRow {
    /// `element` with a setting row's padding and height, its children in a line.
    pub fn custom(element: impl IntoElement) -> Self {
        Self(Kind::Custom(element.into_any_element()))
    }

    /// `element` drawn edge to edge, without padding.
    pub fn bare(element: impl IntoElement) -> Self {
        Self(Kind::Bare(element.into_any_element()))
    }
}

impl From<SettingRow> for GroupRow {
    fn from(row: SettingRow) -> Self {
        Self(Kind::Setting(Box::new(row)))
    }
}

impl From<WideRow> for GroupRow {
    fn from(row: WideRow) -> Self {
        Self(Kind::Wide(Box::new(row)))
    }
}

impl From<AnyElement> for GroupRow {
    fn from(element: AnyElement) -> Self {
        Self(Kind::Custom(element))
    }
}

/// A group of settings: an optional heading above it (`text_xs`, semibold, muted, plain
/// text), an optional element at the end of the heading line (a segmented switch, a "Show"
/// link), its rows one under the other with a hairline between them, and an optional footer
/// under them (`text_xs`, muted; text, links or buttons). There is no card: the page is the
/// background. A group without rows draws nothing, so a search that filters every row out
/// leaves no empty heading.
///
/// ```ignore
/// SettingsGroup::new()
///     .title("Pull")
///     .row(SettingRow::new("pull-method", "Pull method").control(segmented))
///     .row(SettingRow::new("autostash", "Stash before pulling").control(switch))
///     .footer("Applies to every repository.")
/// ```
#[derive(IntoElement, Default)]
pub struct SettingsGroup {
    title: Option<AnyElement>,
    trailing: Option<AnyElement>,
    footer: Option<AnyElement>,
    rows: Vec<GroupRow>,
    dimmed: bool,
}

impl SettingsGroup {
    /// An empty group without a title.
    pub fn new() -> Self {
        Self::default()
    }

    /// The title above the card.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into().into_any_element());
        self
    }

    /// A title that is more than text. A group of search results takes a
    /// [`crate::navigation::SearchResultHeader`] here (and no [`Self::trailing`]): its icon,
    /// breadcrumb and Show link fill the title line in the title's text style.
    pub fn title_element(mut self, title: impl IntoElement) -> Self {
        self.title = Some(title.into_any_element());
        self
    }

    /// An element at the end of the title line.
    pub fn trailing(mut self, trailing: impl IntoElement) -> Self {
        self.trailing = Some(trailing.into_any_element());
        self
    }

    /// The note under the card: text, or a line of text and links.
    pub fn footer(mut self, footer: impl IntoElement) -> Self {
        self.footer = Some(footer.into_any_element());
        self
    }

    /// Adds a row.
    pub fn row(mut self, row: impl Into<GroupRow>) -> Self {
        self.rows.push(row.into());
        self
    }

    /// Adds rows.
    pub fn rows(mut self, rows: impl IntoIterator<Item = impl Into<GroupRow>>) -> Self {
        self.rows.extend(rows.into_iter().map(Into::into));
        self
    }

    /// Fades the whole group and ignores the mouse on it (a [`Dimmed`]), e.g. while the
    /// feature its settings belong to is off. Disable its controls as well for the keyboard.
    pub fn dimmed(mut self, dimmed: bool) -> Self {
        self.dimmed = dimmed;
        self
    }
}

impl RenderOnce for SettingsGroup {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        if self.rows.is_empty() {
            return div().into_any_element();
        }
        let theme = cx.theme();
        let (border, muted) = (theme.border, theme.muted_foreground);
        let count = self.rows.len();
        let rows = self.rows.into_iter().enumerate().map(|(ix, row)| {
            let row = match row.0 {
                Kind::Setting(row) => row.into_any_element(),
                Kind::Wide(row) => row.into_any_element(),
                Kind::Custom(element) => h_flex()
                    .w_full()
                    .min_h(height::SETTING_ROW)
                    .px_2()
                    .py_1()
                    .gap_3()
                    .text_sm()
                    .child(element)
                    .into_any_element(),
                Kind::Bare(element) => element,
            };
            div()
                .w_full()
                .when(ix + 1 < count, |this| {
                    this.border_b_1().border_color(border)
                })
                .child(row)
        });
        let header = self.title.is_some() || self.trailing.is_some();
        let group = v_flex()
            .w_full()
            .when(header, |this| {
                this.child(
                    h_flex()
                        .min_h_6()
                        .px_2()
                        .gap_2()
                        .text_xs()
                        .font_semibold()
                        .text_color(muted)
                        .children(
                            self.title
                                .map(|title| div().flex_1().min_w_0().child(title)),
                        )
                        .children(
                            self.trailing
                                .map(|trailing| div().ml_auto().flex_none().child(trailing)),
                        ),
                )
            })
            .child(v_flex().w_full().children(rows))
            .when_some(self.footer, |this, footer| {
                this.child(
                    div()
                        .px_2()
                        .mt_1p5()
                        .text_xs()
                        .line_height(relative(1.5))
                        .text_color(muted)
                        .child(footer),
                )
            });
        Dimmed::new(self.dimmed, group).into_any_element()
    }
}

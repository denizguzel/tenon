//! [`SearchResultHeader`]: the heading over a group of search results.

use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, Icon, h_flex};
use gpui_kit::{
    App, ClickEvent, ElementId, IntoElement, ParentElement as _, RenderOnce, SharedString,
    Styled as _, Window, div,
};

use super::Breadcrumb;
use crate::controls::Link;
use crate::foundations::tokens::icon;
use crate::icons::Ph;

/// The heading over a group of search results: the icon of the section, where the hits live
/// as a [`Breadcrumb`] ("AI > Privacy rules > Always") and a "Show" [`Link`] at the end that
/// takes the user there.
///
/// It is a group's title: give it to [`crate::setting::SettingsGroup::title_element`],
/// which sets its text style and spacing, so results look like the groups they come from.
///
/// ```ignore
/// SettingsGroup::new()
///     .title_element(SearchResultHeader::new("hit-ai", Ph::Sparkle, ["AI", "Privacy rules"])
///         .on_show(|_, window, cx| show_privacy(window, cx)))
///     .row(SettingRow::new("secrets", "Secrets are masked").highlight_matches(query))
/// ```
#[derive(IntoElement)]
pub struct SearchResultHeader {
    id: ElementId,
    icon: Ph,
    path: Vec<SharedString>,
    show_label: SharedString,
    on_show: Option<super::OnClick>,
}

impl SearchResultHeader {
    /// `id` names the Show link.
    pub fn new(
        id: impl Into<ElementId>,
        icon: Ph,
        path: impl IntoIterator<Item = impl Into<SharedString>>,
    ) -> Self {
        Self {
            id: id.into(),
            icon,
            path: path.into_iter().map(Into::into).collect(),
            show_label: "Show".into(),
            on_show: None,
        }
    }

    /// The link's text; "Show" by default (the caller passes the localized word).
    pub fn show_label(mut self, label: impl Into<SharedString>) -> Self {
        self.show_label = label.into();
        self
    }

    /// What Show does: usually a `NavStack::jump` to the group's page.
    pub fn on_show(
        mut self,
        on_show: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_show = Some(Rc::new(on_show));
        self
    }
}

impl RenderOnce for SearchResultHeader {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let link = Link::new(self.id, self.show_label);
        let link = match self.on_show {
            Some(on_show) => link.on_click(move |event, window, cx| on_show(event, window, cx)),
            None => link,
        };
        h_flex()
            .w_full()
            .gap_1p5()
            .items_center()
            .child(
                Icon::new(self.icon)
                    .size(icon::SMALL)
                    .flex_none()
                    .text_color(muted),
            )
            .child(div().flex_1().min_w_0().child(Breadcrumb::new(self.path)))
            .child(
                div()
                    .flex_none()
                    .font_weight(gpui_kit::FontWeight::NORMAL)
                    .child(link),
            )
    }
}

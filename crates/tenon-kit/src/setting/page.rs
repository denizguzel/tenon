//! [`SettingsPage`]: the column a settings page's groups stand in.

use gpui_kit::component::{StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, IntoElement, ParentElement, Rems, RenderOnce, SharedString, Styled as _,
    Window, div, prelude::FluentBuilder as _,
};

use crate::foundations::text;

/// A settings page's content: a small header (the page's title in `text_sm` semibold and,
/// beside it, a muted one-line hint), then its groups (or anything else, a
/// [`crate::navigation::SubpageHeader`] first on a drill-in page) one under the other. The
/// column fills the space it gets; [`Self::max_width`] limits it. It does not scroll; put it
/// in the scrolling area of its view.
#[derive(IntoElement)]
pub struct SettingsPage {
    title: Option<SharedString>,
    hint: Option<SharedString>,
    max_width: Option<Rems>,
    children: Vec<AnyElement>,
}

impl SettingsPage {
    /// An empty page.
    pub fn new() -> Self {
        Self {
            title: None,
            hint: None,
            max_width: None,
            children: Vec::new(),
        }
    }

    /// The page's title, at the top of the column.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// A line next to the title saying what the page is about (under it when there is no
    /// room).
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// A maximum width for the column.
    pub fn max_width(mut self, width: Rems) -> Self {
        self.max_width = Some(width);
        self
    }
}

impl Default for SettingsPage {
    fn default() -> Self {
        Self::new()
    }
}

impl ParentElement for SettingsPage {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for SettingsPage {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let header = (self.title.is_some() || self.hint.is_some()).then(|| {
            h_flex()
                .px_2()
                .gap_x_2p5()
                .gap_y_0p5()
                .flex_wrap()
                .items_baseline()
                .children(
                    self.title
                        .map(|title| div().text_base().font_semibold().child(title)),
                )
                .children(self.hint.map(|hint| text::caption(hint, cx)))
        });
        v_flex()
            .w_full()
            .when_some(self.max_width, |this, width| this.max_w(width).mx_auto())
            .py_3()
            .gap_4()
            .children(header)
            .children(self.children)
    }
}

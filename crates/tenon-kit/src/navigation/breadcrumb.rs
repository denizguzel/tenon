//! [`Breadcrumb`]: where something lives, as a path of names.

use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex};
use gpui_kit::{
    App, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};

use crate::foundations::tokens::icon;
use crate::icons::Ph;

/// A path of names with a chevron between them ("AI > Privacy rules > Always"); the last
/// one is the strongest. Plain text that takes its parent's text size, no links: a search
/// result's heading ([`super::SearchResultHeader`]) adds the Show link.
#[derive(IntoElement, Debug)]
pub struct Breadcrumb {
    parts: Vec<SharedString>,
}

impl Breadcrumb {
    pub fn new(parts: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        Self {
            parts: parts.into_iter().map(Into::into).collect(),
        }
    }
}

impl RenderOnce for Breadcrumb {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let last = self.parts.len().saturating_sub(1);
        let mut row = h_flex().min_w_0().gap_1().items_center();
        for (ix, part) in self.parts.into_iter().enumerate() {
            row = row
                .when(ix > 0, |this| {
                    this.child(
                        Icon::new(Ph::CaretRight)
                            .size(icon::BADGE)
                            .flex_none()
                            .text_color(theme.muted_foreground),
                    )
                })
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(if ix == last {
                            theme.foreground
                        } else {
                            theme.muted_foreground
                        })
                        .when(ix == last, |this| this.font_medium())
                        .child(part),
                );
        }
        row
    }
}

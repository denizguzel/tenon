//! `Hero`: the head of a repository's page.

use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, IntoElement, ParentElement, RenderOnce, SharedString, Styled as _, Window,
    div, prelude::FluentBuilder as _,
};

use crate::foundations::tokens::icon;
use crate::foundations::{IconTile, Tone};
use crate::icons::Ph;

/// The head of a page about one thing (a repository): a large accent [`IconTile`], the name
/// with its actions (`child`ren, small ghost [`crate::controls::IconButton`]s) beside it,
/// and a muted path line under it that starts with the logo of where it lives (Windows,
/// WSL, a remote) when [`Hero::place`] is set.
#[derive(IntoElement)]
pub struct Hero {
    title: SharedString,
    icon: Ph,
    tone: Tone,
    place: Option<(Ph, SharedString)>,
    children: Vec<AnyElement>,
}

impl Hero {
    pub fn new(icon: Ph, title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            icon,
            tone: Tone::Accent,
            place: None,
            children: Vec::new(),
        }
    }

    /// The tile's tone (accent by default).
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// The path line: the environment's logo and the path (cut short at the end).
    pub fn place(mut self, logo: Ph, path: impl Into<SharedString>) -> Self {
        self.place = Some((logo, path.into()));
        self
    }
}

impl ParentElement for Hero {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Hero {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        h_flex()
            .w_full()
            .min_w_0()
            .gap_3()
            .child(IconTile::new(self.icon).large().tone(self.tone))
            .child(
                v_flex()
                    .min_w_0()
                    .child(
                        h_flex()
                            .gap_3()
                            .min_w_0()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_lg()
                                    .font_semibold()
                                    .child(self.title),
                            )
                            .children(self.children),
                    )
                    .when_some(self.place, |this, (logo, path)| {
                        this.child(
                            h_flex()
                                .gap_1()
                                .min_w_0()
                                .text_xs()
                                .text_color(muted)
                                .child(Icon::new(logo).size(icon::BADGE).flex_none())
                                .child(div().truncate().child(path)),
                        )
                    }),
            )
    }
}

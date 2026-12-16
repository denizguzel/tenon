//! `CommitCard`: what a commit says about itself in the card that shows when the pointer
//! rests on its row.

use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    App, ElementId, ImageSource, IntoElement, ParentElement as _, RenderOnce, SharedString,
    Styled as _, Window, div, prelude::FluentBuilder as _,
};

use super::author::{AuthorLine, AuthorSize};
use super::ref_badge::{RefBadges, RefLabel};
use super::sha::ShortSha;

/// The most refs a card shows before `+N`.
pub const CARD_MAX_REFS: usize = 6;

/// A commit's card content: the author (large avatar, name, email), the short id with
/// when it was written, the refs, the subject in semibold and the body muted. The caller
/// puts it on a popover surface and clips long messages.
#[derive(IntoElement)]
pub struct CommitCard {
    id: ElementId,
    sha: SharedString,
    author: SharedString,
    email: SharedString,
    image: Option<ImageSource>,
    when: SharedString,
    refs: Vec<RefLabel>,
    more_refs: Option<Rc<dyn Fn(usize) -> SharedString>>,
    subject: SharedString,
    body: SharedString,
}

impl CommitCard {
    pub fn new(
        id: impl Into<ElementId>,
        sha: impl Into<SharedString>,
        subject: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            sha: sha.into(),
            author: SharedString::default(),
            email: SharedString::default(),
            image: None,
            when: SharedString::default(),
            refs: Vec::new(),
            more_refs: None,
            subject: subject.into(),
            body: SharedString::default(),
        }
    }

    pub fn author(
        mut self,
        name: impl Into<SharedString>,
        email: impl Into<SharedString>,
        image: Option<impl Into<ImageSource>>,
    ) -> Self {
        self.author = name.into();
        self.email = email.into();
        self.image = image.map(Into::into);
        self
    }

    /// When it was written, as the app words it ("2026-08-02 14:25 +0200, 3 days ago").
    pub fn when(mut self, when: impl Into<SharedString>) -> Self {
        self.when = when.into();
        self
    }

    pub fn refs(mut self, refs: impl IntoIterator<Item = RefLabel>) -> Self {
        self.refs = refs.into_iter().collect();
        self
    }

    /// The `+N` text for refs past [`CARD_MAX_REFS`].
    pub fn more_refs(mut self, label: impl Fn(usize) -> SharedString + 'static) -> Self {
        self.more_refs = Some(Rc::new(label));
        self
    }

    /// The message after the subject.
    pub fn body(mut self, body: impl Into<SharedString>) -> Self {
        self.body = body.into();
        self
    }
}

impl RenderOnce for CommitCard {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        v_flex()
            .gap_2()
            .child(
                AuthorLine::new(self.author)
                    .email(self.email)
                    .image(self.image)
                    .size(AuthorSize::Medium),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .text_xs()
                    .text_color(muted)
                    .child(ShortSha::new(
                        ElementId::from((self.id.clone(), "sha")),
                        self.sha,
                    ))
                    .child(div().min_w_0().truncate().child(self.when)),
            )
            .when(!self.refs.is_empty(), |this| {
                let mut badges =
                    RefBadges::new(ElementId::from((self.id.clone(), "refs")), self.refs)
                        .max(CARD_MAX_REFS)
                        .wrap(true);
                if let Some(label) = self.more_refs {
                    badges = badges.more_label(move |n| label(n));
                }
                this.child(badges)
            })
            .child(div().font_semibold().child(self.subject))
            .when(!self.body.is_empty(), |this| {
                this.child(div().text_xs().text_color(muted).child(self.body))
            })
    }
}

//! The branch field.

use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, Icon, h_flex};
use gpui_kit::{
    App, ClickEvent, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, prelude::FluentBuilder as _,
};

use super::FormSize;
use crate::foundations::tokens::icon;
use crate::foundations::{Badge, Tint, Tone};
use crate::icons::Ph;

type Click = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A field that shows a branch (or tag, or commit) as a pill, in the frame of an input: the
/// start point of a new branch, the branch to merge or push. With [`Self::on_click`] it is a
/// picker button with a caret (the caller opens a menu or a popover); without, it is a plain
/// value. Empty, it shows its placeholder.
#[derive(IntoElement)]
pub struct BranchField {
    id: ElementId,
    label: SharedString,
    name: Option<SharedString>,
    placeholder: SharedString,
    icon: Ph,
    tone: Tone,
    size: FormSize,
    disabled: bool,
    on_click: Option<Click>,
}

impl BranchField {
    /// `label` is the accessible name ("Start point").
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            name: None,
            placeholder: SharedString::default(),
            icon: Ph::GitBranch,
            tone: Tone::Accent,
            size: FormSize::default(),
            disabled: false,
            on_click: None,
        }
    }

    /// The ref's name; `None` shows the placeholder.
    pub fn name(mut self, name: impl Into<Option<SharedString>>) -> Self {
        self.name = name.into();
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// The icon in the pill: a branch by default, a tag or a commit for other refs.
    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = icon;
        self
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    pub fn size(mut self, size: FormSize) -> Self {
        self.size = size;
        self
    }

    pub fn small(self) -> Self {
        self.size(FormSize::Small)
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for BranchField {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (border, muted, background, radius) = (
            theme.border,
            theme.muted_foreground,
            theme.background,
            theme.radius,
        );
        let interactive = self.on_click.is_some() && !self.disabled;
        let hover = Tint::Hover.of(muted);
        let content = match self.name {
            Some(name) => Badge::new(name)
                .icon(self.icon)
                .tone(self.tone)
                .into_any_element(),
            None => div()
                .text_sm()
                .text_color(muted)
                .child(self.placeholder)
                .into_any_element(),
        };
        let handler = self.on_click;
        h_flex()
            .id(self.id)
            .test_support()
            .role(if handler.is_some() {
                Role::Button
            } else {
                Role::Group
            })
            .aria_label(self.label)
            .w_full()
            .h(self.size.height())
            .px_2()
            .gap_2()
            .items_center()
            .justify_between()
            .rounded(radius)
            .border_1()
            .border_color(border)
            .bg(background)
            .when(self.disabled, |this| this.opacity(Tint::Disabled.alpha()))
            .when(interactive, |this| {
                this.cursor_pointer().hover(move |this| this.bg(hover))
            })
            .child(h_flex().min_w_0().flex_1().overflow_hidden().child(content))
            .when(handler.is_some(), |this| {
                this.child(Icon::new(Ph::CaretDown).size(icon::SMALL).text_color(muted))
            })
            .when_some(handler.filter(|_| interactive), |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
    }
}

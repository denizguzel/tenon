//! The commit message box.

use std::rc::Rc;

use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{
    Anchor, AnyElement, App, ClickEvent, ElementId, Entity, IntoElement, ParentElement as _,
    RenderOnce, SharedString, Styled as _, Window, div, prelude::FluentBuilder as _,
};

use super::{CheckRow, FormSize, TextArea, TextInput};
use crate::controls::{ActionButton, ButtonKind};
use crate::foundations::Tint;
use crate::icons::Ph;
use crate::menu::{DropdownButton, Menu};

type Click = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

type Toggle = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// Git's convention: a subject within 50 characters, 72 at most.
const SUBJECT_SOFT: usize = 50;
const SUBJECT_HARD: usize = 72;

/// The commit message box: a subject line with a length counter (and a slot for buttons at
/// its end, such as the AI sparkle), the description, optional slots for assistant output
/// (an [`super::AssistLine`], [`super::AssistChips`], a [`super::CandidateList`]), the Amend
/// toggle with a hint beside it, and a bottom row with controls placed before Commit and the
/// primary Commit button, optionally split with a menu arrow. Commit takes the width that is
/// left, so the box fits a narrow column (16rem) under a file list.
///
/// While [`Self::writing`] is on, the inputs are read-only (text is arriving). While
/// [`Self::blocked`] has a reason, Commit looks faded and does nothing, but keeps its
/// tooltip, which gives the reason.
#[derive(IntoElement)]
pub struct CommitBox {
    id: ElementId,
    subject: Entity<InputState>,
    description: Entity<TextareaState>,
    subject_label: SharedString,
    description_label: SharedString,
    subject_suffix: Option<AnyElement>,
    assist: Vec<AnyElement>,
    amend: Option<(SharedString, bool, Toggle)>,
    hint: Option<SharedString>,
    commit_label: SharedString,
    commit_tooltip: Option<SharedString>,
    blocked: Option<SharedString>,
    loading: bool,
    writing: bool,
    split: Option<(SharedString, Menu)>,
    before_commit: Vec<AnyElement>,
    on_commit: Option<Click>,
}

impl CommitBox {
    /// `id` prefixes the ids of the parts; `subject_label` and `description_label` are the
    /// inputs' accessible names; `commit_label` is the button's text.
    pub fn new(
        id: impl Into<ElementId>,
        subject: &Entity<InputState>,
        description: &Entity<TextareaState>,
        subject_label: impl Into<SharedString>,
        description_label: impl Into<SharedString>,
        commit_label: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            subject: subject.clone(),
            description: description.clone(),
            subject_label: subject_label.into(),
            description_label: description_label.into(),
            subject_suffix: None,
            assist: Vec::new(),
            amend: None,
            hint: None,
            commit_label: commit_label.into(),
            commit_tooltip: None,
            blocked: None,
            loading: false,
            writing: false,
            split: None,
            before_commit: Vec::new(),
            on_commit: None,
        }
    }

    /// Buttons at the end of the subject line, after the counter.
    pub fn subject_suffix(mut self, suffix: impl IntoElement) -> Self {
        self.subject_suffix = Some(suffix.into_any_element());
        self
    }

    /// A block between the description and the bottom row (the assistant's status line or
    /// its candidates); call again for each.
    pub fn assist(mut self, element: impl IntoElement) -> Self {
        self.assist.push(element.into_any_element());
        self
    }

    /// The Amend toggle with its label.
    pub fn amend(
        mut self,
        label: impl Into<SharedString>,
        checked: bool,
        on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.amend = Some((label.into(), checked, Rc::new(on_change)));
        self
    }

    /// A muted text beside Amend.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// The Commit button's tooltip while it can commit (its shortcut).
    pub fn commit_tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.commit_tooltip = Some(tooltip.into());
        self
    }

    /// Why Commit cannot run now; it is shown as the tooltip.
    pub fn blocked(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.blocked = reason.into();
        self
    }

    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// Text is being written into the inputs: they are read-only meanwhile.
    pub fn writing(mut self, writing: bool) -> Self {
        self.writing = writing;
        self
    }

    /// A menu arrow after Commit (Commit and push, …); `label` is its tooltip.
    pub fn split(mut self, label: impl Into<SharedString>, menu: Menu) -> Self {
        self.split = Some((label.into(), menu));
        self
    }

    /// A control in the bottom row just before Commit (the assistant's Write button); call
    /// again for each.
    pub fn before_commit(mut self, element: impl IntoElement) -> Self {
        self.before_commit.push(element.into_any_element());
        self
    }

    pub fn on_commit(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_commit = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for CommitBox {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (border, background, muted) = (theme.border, theme.background, theme.muted_foreground);
        let blocked = self.blocked.is_some();
        let tooltip = self.blocked.clone().or(self.commit_tooltip);
        let on_commit = self.on_commit;
        let commit = ActionButton::primary((self.id.clone(), "commit"), self.commit_label)
            .small()
            .full_width()
            .loading(self.loading)
            .when_some(tooltip, |button, tip| button.tooltip(tip))
            .on_click(move |event, window, cx| {
                if !blocked && let Some(handler) = &on_commit {
                    handler(event, window, cx);
                }
            });
        let commit = div()
            .flex_1()
            .min_w_0()
            .when(blocked, |this| this.opacity(Tint::Disabled.alpha()))
            .child(commit);
        let split = self.split.map(|(label, menu)| {
            div().flex_none().child(
                DropdownButton::new((self.id.clone(), "more"), menu)
                    .icon(Ph::CaretDown)
                    .accessible_label(label.clone())
                    .tooltip(label)
                    .kind(ButtonKind::Primary)
                    .small()
                    .anchor(Anchor::TopRight)
                    .disabled(blocked || self.loading),
            )
        });
        let mut subject = TextInput::new(
            (self.id.clone(), "subject"),
            &self.subject,
            self.subject_label,
        )
        .size(FormSize::Small)
        .counter(SUBJECT_SOFT, SUBJECT_HARD)
        .readonly(self.writing);
        if let Some(suffix) = self.subject_suffix {
            subject = subject.suffix(suffix);
        }
        let options = (self.amend.is_some() || self.hint.is_some()).then(|| {
            h_flex()
                .gap_3()
                .items_center()
                .children(self.amend.map(|(label, checked, handler)| {
                    CheckRow::new((self.id.clone(), "amend"), label)
                        .checked(checked)
                        .on_change(move |value, window, cx| handler(value, window, cx))
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_right()
                        .text_xs()
                        .text_color(muted)
                        .children(self.hint),
                )
        });
        v_flex()
            .w_full()
            .flex_none()
            .p_2()
            .gap_2()
            .border_t_1()
            .border_color(border)
            .bg(background)
            .child(subject)
            .child(
                TextArea::new(
                    (self.id.clone(), "description"),
                    &self.description,
                    self.description_label,
                )
                .size(FormSize::Small)
                .readonly(self.writing),
            )
            .children(self.assist)
            .children(options)
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .children(self.before_commit)
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(commit)
                            .children(split),
                    ),
            )
    }
}

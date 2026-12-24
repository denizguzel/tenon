//! The commit message box.

use std::rc::Rc;

use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{
    Anchor, AnyElement, App, ClickEvent, ElementId, Entity, Focusable as _, FontWeight,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, RenderOnce,
    SharedString, Styled as _, Window, div, prelude::FluentBuilder as _, rems,
};

use super::{CheckRow, FormSize, TextArea, TextInput};
use crate::controls::{ActionButton, ButtonKind};
use crate::foundations::{Tint, focus_ring};
use crate::icons::Ph;
use crate::menu::{DropdownButton, Menu};

type Click = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

type Toggle = Rc<dyn Fn(bool, &mut Window, &mut App)>;

type Press = Box<dyn Fn(&mut Window, &mut App)>;

/// Git's convention: a subject within 50 characters, 72 at most.
const SUBJECT_SOFT: usize = 50;
const SUBJECT_HARD: usize = 72;

/// What the folded card's subject keeps, in rem, before the buttons wrap under it.
const SUBJECT_MIN: f32 = 12.;

/// The commit message box, one card over the width of the pane it closes at the bottom. The
/// message and its buttons share the card's frame and focus ring.
///
/// Folded ([`Self::open`] off) it is one row: the subject with a length counter and a slot
/// for buttons at its end, the controls placed before Commit, and the primary Commit button,
/// optionally split with a menu arrow. Open, the subject and the description stand above that
/// row, with optional slots for assistant output (an [`super::AssistLine`],
/// [`super::AssistChips`], a [`super::CandidateList`]), and the row starts with the Amend
/// toggle and a hint. The buttons stay where they were, as the card grows upwards.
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
    open: bool,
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
    on_subject_press: Option<Press>,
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
            open: true,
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
            on_subject_press: None,
            on_commit: None,
        }
    }

    /// Whether the card shows the description and Amend (the default), or only one row.
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// Buttons at the end of the subject line, after the counter.
    pub fn subject_suffix(mut self, suffix: impl IntoElement) -> Self {
        self.subject_suffix = Some(suffix.into_any_element());
        self
    }

    /// A block between the description and the last row (the assistant's status line or
    /// its candidates); call again for each.
    pub fn assist(mut self, element: impl IntoElement) -> Self {
        self.assist.push(element.into_any_element());
        self
    }

    /// The Amend toggle with its label, in the open card's last row.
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

    /// A control just before Commit (the assistant's Write button); call
    /// again for each.
    pub fn before_commit(mut self, element: impl IntoElement) -> Self {
        self.before_commit.push(element.into_any_element());
        self
    }

    /// The mouse went down on the subject line, but not on the buttons at its end: what
    /// opens a folded card. It also comes while the subject already has the focus.
    pub fn on_subject_press(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_subject_press = Some(Box::new(handler));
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
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (border, input_border) = (theme.border, theme.input);
        let (background, muted, radius) = (theme.background, theme.muted_foreground, theme.radius);
        let blocked = self.blocked.is_some();
        let tooltip = self.blocked.clone().or(self.commit_tooltip);
        let on_commit = self.on_commit;
        let commit = ActionButton::primary((self.id.clone(), "commit"), self.commit_label)
            .small()
            .loading(self.loading)
            .when_some(tooltip, |button, tip| button.tooltip(tip))
            .on_click(move |event, window, cx| {
                if !blocked && let Some(handler) = &on_commit {
                    handler(event, window, cx);
                }
            });
        let commit = div()
            .flex_none()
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
        let focused = self.subject.read(cx).focus_handle(cx).is_focused(window)
            || self
                .description
                .read(cx)
                .focus_handle(cx)
                .is_focused(window);
        let mut subject = TextInput::new(
            (self.id.clone(), "subject"),
            &self.subject,
            self.subject_label,
        )
        .size(FormSize::Small)
        .counter(SUBJECT_SOFT, SUBJECT_HARD)
        .readonly(self.writing)
        .plain();
        if let Some(suffix) = self.subject_suffix {
            // A press on these buttons is not one on the subject.
            subject = subject.suffix(
                div()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(suffix),
            );
        }
        let subject = div()
            .w_full()
            .when_some(self.on_subject_press, |this, handler| {
                this.on_mouse_down(MouseButton::Left, move |_, window, cx| handler(window, cx))
            })
            .child(subject);
        let actions = h_flex()
            .flex_none()
            .ml_auto()
            .gap_2()
            .items_center()
            .children(self.before_commit)
            .child(h_flex().gap_0p5().child(commit).children(split));
        // In a narrow pane the buttons wrap under what is beside them.
        let row = h_flex().w_full().flex_wrap().items_center().gap_x_2().p_1();
        let card = v_flex()
            .w_full()
            .rounded(radius)
            .border_1()
            .border_color(input_border)
            .bg(background);
        let card = if self.open {
            let amend = self.amend.map(|(label, checked, handler)| {
                CheckRow::new((self.id.clone(), "amend"), label)
                    .checked(checked)
                    .on_change(move |value, window, cx| handler(value, window, cx))
            });
            let description = TextArea::new(
                (self.id.clone(), "description"),
                &self.description,
                self.description_label,
            )
            .size(FormSize::Small)
            .readonly(self.writing)
            .plain();
            card.child(
                div()
                    .px_1()
                    .pt_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(subject),
            )
            .child(div().px_1().pb_1().child(description))
            .when(!self.assist.is_empty(), |card| {
                card.child(v_flex().px_3().pb_2().gap_2().children(self.assist))
            })
            .child(
                row.border_t_1()
                    .border_color(border)
                    .child(div().flex_none().pl_2().children(amend))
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
                    .child(actions),
            )
        } else {
            card.child(
                row.child(div().flex_1().min_w(rems(SUBJECT_MIN)).child(subject))
                    .child(actions),
            )
        };
        div()
            .w_full()
            .flex_none()
            .p_2()
            .border_t_1()
            .border_color(border)
            .bg(background)
            .child(focus_ring(card, focused, cx))
    }
}

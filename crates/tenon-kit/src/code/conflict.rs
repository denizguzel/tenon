//! Conflicts: the bar over one conflict's part in a file with conflict markers, and the
//! header of a conflicted file with its progress and whole-file choices.

use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex};
use gpui_kit::{
    App, ClickEvent, ElementId, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, prelude::FluentBuilder as _,
};

use super::merge::MergeColors;
use crate::controls::{ActionButton, ButtonKind, IconButton};
use crate::foundations::Tint;
use crate::foundations::tokens::height;
use crate::icons::Ph;
use crate::theme::TenonColors;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A part of a conflict between git's markers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictPart {
    /// The current branch's version (`<<<<<<<`, ours).
    Current,
    /// The common ancestor (`|||||||`, with `merge.conflictStyle=diff3`).
    Base,
    /// The version being merged in (`>>>>>>>`, theirs).
    Incoming,
}

impl ConflictPart {
    pub const ALL: [ConflictPart; 3] = [
        ConflictPart::Current,
        ConflictPart::Base,
        ConflictPart::Incoming,
    ];

    /// The part's color: ours, theirs, or muted for the base.
    pub fn color(self, cx: &App) -> Hsla {
        let colors = MergeColors::get(cx);
        match self {
            ConflictPart::Current => colors.ours,
            ConflictPart::Base => cx.theme().muted_foreground,
            ConflictPart::Incoming => colors.theirs,
        }
    }
}

/// The bar over a part of a conflict: its title ("Current change") and git's label for it
/// (`HEAD`, a branch), on a tint of the part's color; on the current part, the choices
/// (Accept current, Accept incoming, Accept both). Once resolved it says what was chosen,
/// on the neutral tint, with Undo.
#[derive(IntoElement)]
pub struct ConflictBar {
    id: ElementId,
    part: ConflictPart,
    title: SharedString,
    label: Option<SharedString>,
    choices: Vec<(&'static str, SharedString, ClickHandler)>,
    resolved: Option<SharedString>,
    undo: Option<(SharedString, ClickHandler)>,
}

impl ConflictBar {
    pub fn new(
        id: impl Into<ElementId>,
        part: ConflictPart,
        title: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            part,
            title: title.into(),
            label: None,
            choices: Vec::new(),
            resolved: None,
            undo: None,
        }
    }

    /// Git's label of the part (after the marker): `HEAD`, `feature/login`.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn on_accept_current(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.choices
            .push(("current", label.into(), Rc::new(handler)));
        self
    }

    pub fn on_accept_incoming(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.choices
            .push(("incoming", label.into(), Rc::new(handler)));
        self
    }

    pub fn on_accept_both(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.choices.push(("both", label.into(), Rc::new(handler)));
        self
    }

    /// The conflict is resolved: `outcome` says how ("Accepted current").
    pub fn resolved(mut self, outcome: impl Into<SharedString>) -> Self {
        self.resolved = Some(outcome.into());
        self
    }

    /// Undo on a resolved conflict.
    pub fn on_undo(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.undo = Some((label.into(), Rc::new(handler)));
        self
    }
}

impl RenderOnce for ConflictBar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let tint = match &self.resolved {
            Some(_) => MergeColors::get(cx).filler,
            None => Tint::Strong.of(self.part.color(cx)),
        };
        let aria = match &self.label {
            Some(label) => format!("{} {label}", self.title),
            None => self.title.to_string(),
        };
        let id = self.id.clone();
        let button = move |name: &'static str, label: SharedString, handler: ClickHandler| {
            ActionButton::new((id.clone(), name), label)
                .kind(ButtonKind::Ghost)
                .xsmall()
                .on_click(move |event, window, cx| handler(event, window, cx))
        };
        let row = h_flex()
            .id(self.id.clone())
            .test_support()
            .role(Role::Group)
            .aria_label(aria)
            .flex_none()
            .w_full()
            .h(height::ROW)
            .px_2()
            .gap_2()
            .bg(tint)
            .text_xs()
            .text_color(theme.muted_foreground);
        if let Some(outcome) = self.resolved {
            return row.child(div().font_medium().child(outcome)).children(
                self.undo
                    .map(|(label, handler)| button("undo", label, handler)),
            );
        }
        row.child(
            div()
                .flex_none()
                .font_medium()
                .text_color(theme.foreground)
                .child(self.title),
        )
        .when_some(self.label, |this, label| {
            this.child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_family(theme.mono_font_family.clone())
                    .child(label),
            )
        })
        .when(!self.choices.is_empty(), |this| {
            this.child(div().flex_1()).children(
                self.choices
                    .into_iter()
                    .map(|(name, label, handler)| button(name, label, handler)),
            )
        })
    }
}

/// The text of a conflicted file's progress ("2 of 3 conflicts resolved") is the caller's;
/// this says how it is drawn: done in the added color, otherwise the conflict color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictProgress {
    Open,
    Done,
}

/// The bar over a conflicted file: its path, the progress, previous/next conflict, then
/// the whole-file choices (Take ours, Take theirs) and Mark as resolved (primary, off until
/// every conflict is resolved, with the reason as its tooltip). `h_7`, a hairline below,
/// like the diff's file header it replaces.
#[derive(IntoElement)]
pub struct ConflictHeader {
    id: ElementId,
    path: SharedString,
    progress: Option<(SharedString, ConflictProgress)>,
    previous: Option<(SharedString, ClickHandler)>,
    next: Option<(SharedString, ClickHandler)>,
    choices: Vec<(&'static str, SharedString, SharedString, ClickHandler)>,
    resolve: Option<(SharedString, bool, SharedString, ClickHandler)>,
}

impl ConflictHeader {
    pub fn new(id: impl Into<ElementId>, path: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            path: path.into(),
            progress: None,
            previous: None,
            next: None,
            choices: Vec::new(),
            resolve: None,
        }
    }

    /// The progress in words and whether it is done.
    pub fn progress(mut self, text: impl Into<SharedString>, progress: ConflictProgress) -> Self {
        self.progress = Some((text.into(), progress));
        self
    }

    /// The previous-conflict button; `label` is its tooltip and accessible name.
    pub fn on_previous(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.previous = Some((label.into(), Rc::new(handler)));
        self
    }

    pub fn on_next(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.next = Some((label.into(), Rc::new(handler)));
        self
    }

    /// Take ours for the whole file; `tooltip` says what it does.
    pub fn on_take_ours(
        mut self,
        label: impl Into<SharedString>,
        tooltip: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.choices
            .push(("take-ours", label.into(), tooltip.into(), Rc::new(handler)));
        self
    }

    pub fn on_take_theirs(
        mut self,
        label: impl Into<SharedString>,
        tooltip: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.choices.push((
            "take-theirs",
            label.into(),
            tooltip.into(),
            Rc::new(handler),
        ));
        self
    }

    /// Mark as resolved; `ready` false disables it and `tooltip` says why (or what it does).
    pub fn on_mark_resolved(
        mut self,
        label: impl Into<SharedString>,
        ready: bool,
        tooltip: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.resolve = Some((label.into(), ready, tooltip.into(), Rc::new(handler)));
        self
    }
}

impl RenderOnce for ConflictHeader {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let colors = TenonColors::get(cx);
        let id = self.id.clone();
        let step =
            |name: &'static str, icon: Ph, (label, handler): (SharedString, ClickHandler)| {
                IconButton::new((id.clone(), name), icon, label)
                    .on_click(move |event, window, cx| handler(event, window, cx))
            };
        h_flex()
            .id(self.id.clone())
            .test_support()
            .role(Role::Group)
            .aria_label(self.path.clone())
            .flex_none()
            .w_full()
            .h(height::PANE_HEADER)
            .px_2()
            .gap_1p5()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.background)
            .child(div().min_w_0().truncate().text_sm().child(self.path))
            .when_some(self.progress, |this, (text, progress)| {
                this.child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(match progress {
                            ConflictProgress::Done => colors.added,
                            ConflictProgress::Open => colors.conflict,
                        })
                        .child(text),
                )
            })
            .children(
                self.previous
                    .map(|previous| step("previous", Ph::ArrowUp, previous)),
            )
            .children(self.next.map(|next| step("next", Ph::ArrowDown, next)))
            .child(div().flex_1())
            .children(
                self.choices
                    .into_iter()
                    .map(|(name, label, tooltip, handler)| {
                        ActionButton::new((id.clone(), name), label)
                            .kind(ButtonKind::Ghost)
                            .xsmall()
                            .tooltip(tooltip)
                            .on_click(move |event, window, cx| handler(event, window, cx))
                    }),
            )
            .children(self.resolve.map(|(label, ready, tooltip, handler)| {
                ActionButton::primary((id.clone(), "mark-resolved"), label)
                    .xsmall()
                    .disabled(!ready)
                    .tooltip(tooltip)
                    .on_click(move |event, window, cx| handler(event, window, cx))
            }))
    }
}

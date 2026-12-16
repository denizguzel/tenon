//! `PreviewFrame` and the bars of a preview.

use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, SharedString, Styled as _, Window, div, prelude::FluentBuilder as _,
};

use crate::controls::{Segment, Segmented};
use crate::foundations::tokens::space;

type ModeHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// A preview's pane: a header with the mode switch, meta chips and actions, over the body.
/// The app owns the mode and what the body shows; nothing here keeps state.
#[derive(IntoElement)]
pub struct PreviewFrame {
    id: ElementId,
    modes: Vec<Segment>,
    mode: Option<usize>,
    on_mode: Option<ModeHandler>,
    meta: Vec<AnyElement>,
    actions: Vec<AnyElement>,
    body: Option<AnyElement>,
}

impl PreviewFrame {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            modes: Vec::new(),
            mode: None,
            on_mode: None,
            meta: Vec::new(),
            actions: Vec::new(),
            body: None,
        }
    }

    /// The modes the switch offers (Changes, Preview, Before and after, the comparison
    /// modes). Fewer than two shows no switch.
    pub fn modes(mut self, modes: impl IntoIterator<Item = Segment>) -> Self {
        self.modes = modes.into_iter().collect();
        self
    }

    /// The selected mode, an index into [`Self::modes`].
    pub fn mode(mut self, mode: impl Into<Option<usize>>) -> Self {
        self.mode = mode.into();
        self
    }

    pub fn on_change(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_mode = Some(Rc::new(handler));
        self
    }

    /// Something said about the file next to the switch: a `Badge`, a `Chip`, a text. They
    /// sit in the order added.
    pub fn meta(mut self, meta: impl IntoElement) -> Self {
        self.meta.push(meta.into_any_element());
        self
    }

    /// An action at the header's end (a `ZoomBar`, a play button, a switch between all rows
    /// and the changed ones).
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// What the preview shows; it fills the rest of the pane.
    pub fn body(mut self, body: impl IntoElement) -> Self {
        self.body = Some(body.into_any_element());
        self
    }
}

impl RenderOnce for PreviewFrame {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let switch = (self.modes.len() > 1).then(|| {
            Segmented::new((self.id.clone(), "modes"), self.modes)
                .small()
                .selected(self.mode)
                .when_some(self.on_mode, |this, handler| {
                    this.on_change(move |index, window, cx| handler(index, window, cx))
                })
        });
        let has_header = switch.is_some() || !self.meta.is_empty() || !self.actions.is_empty();
        v_flex()
            .id(self.id)
            .size_full()
            .min_h_0()
            .when(has_header, |this| {
                this.child(
                    h_flex()
                        .flex_none()
                        .px_3()
                        .py_1()
                        .gap_3()
                        .border_b_1()
                        .border_color(theme.border)
                        .children(switch)
                        .when(!self.meta.is_empty(), |this| {
                            this.child(
                                h_flex()
                                    .min_w_0()
                                    .gap_2()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .children(self.meta),
                            )
                        })
                        .child(div().flex_1())
                        .when(!self.actions.is_empty(), |this| {
                            this.child(h_flex().flex_none().gap_2().children(self.actions))
                        }),
                )
            })
            .child(v_flex().flex_1().min_h_0().size_full().children(self.body))
    }
}

/// One line over a list of rows: a summary ("3 added, 1 changed"), an optional note after a
/// dot ("Only the first 500 changes are shown") and controls at the end.
#[derive(IntoElement)]
pub struct SummaryBar {
    summary: SharedString,
    note: Option<SharedString>,
    trailing: Vec<AnyElement>,
}

impl SummaryBar {
    pub fn new(summary: impl Into<SharedString>) -> Self {
        Self {
            summary: summary.into(),
            note: None,
            trailing: Vec::new(),
        }
    }

    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// A control at the bar's end (a `Segmented` between all rows and the changed ones).
    pub fn trailing(mut self, control: impl IntoElement) -> Self {
        self.trailing.push(control.into_any_element());
        self
    }
}

impl RenderOnce for SummaryBar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .flex_none()
            .px_4()
            .py_1p5()
            .gap_2()
            .text_xs()
            .text_color(theme.muted_foreground)
            .border_b_1()
            .border_color(theme.border)
            .child(self.summary)
            .when_some(self.note, |this, note| this.child("·").child(note))
            .child(div().flex_1())
            .children(self.trailing)
    }
}

/// The heading over one side of a before/after pair of previews ("Before", "After").
#[derive(IntoElement)]
pub struct PaneLabel {
    text: SharedString,
}

impl PaneLabel {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self { text: text.into() }
    }
}

impl RenderOnce for PaneLabel {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        div()
            .flex_none()
            .px_6()
            .pt_3()
            .pb(gpui_kit::rems(space::XS))
            .text_xs()
            .font_medium()
            .text_color(cx.theme().muted_foreground)
            .child(self.text)
    }
}

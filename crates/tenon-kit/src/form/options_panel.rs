//! `OptionsPanel` and `OptionRow`: the body of a popover that holds a few settings.

use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, IntoElement, ParentElement, RenderOnce, SharedString, Styled as _, Window, div,
    prelude::FluentBuilder as _, rems,
};

use super::FormSize;
use crate::foundations::Tint;
use crate::foundations::tokens::{icon, space, width};
use crate::icons::Ph;

/// A titled panel of rows: the title at the left, a muted note at the right ("Applies to
/// every diff"), then the rows ([`super::SwitchRow`]s, [`OptionRow`]s) one under another.
/// The popover around it gives the surface.
#[derive(IntoElement)]
pub struct OptionsPanel {
    title: SharedString,
    note: Option<SharedString>,
    rows: Vec<AnyElement>,
    footer: Option<(SharedString, AnyElement)>,
}

impl OptionsPanel {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            note: None,
            rows: Vec::new(),
            footer: None,
        }
    }

    /// A line under the rows, after a hairline: a muted `note` ("Saved with your
    /// preferences") at the left and an `action` (a [`crate::controls::Link`] such as Reset)
    /// at the right.
    pub fn footer(mut self, note: impl Into<SharedString>, action: impl IntoElement) -> Self {
        self.footer = Some((note.into(), action.into_any_element()));
        self
    }

    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }
}

impl ParentElement for OptionsPanel {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.rows.extend(elements);
    }
}

impl RenderOnce for OptionsPanel {
    fn render(self, _: &mut Window, cx: &mut gpui_kit::App) -> impl IntoElement {
        let (muted, border) = (cx.theme().muted_foreground, cx.theme().border);
        v_flex()
            .w(width::POPOVER)
            .max_w_full()
            .p(rems(space::S))
            .gap(rems(space::XS))
            .child(
                h_flex()
                    .justify_between()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .text_xs()
                    .text_color(muted)
                    .child(div().font_semibold().child(self.title))
                    .when_some(self.note, |this, note| this.child(div().child(note))),
            )
            .children(self.rows.into_iter().map(|row| div().child(row)))
            .when_some(self.footer, |this, (note, action)| {
                this.child(
                    h_flex()
                        .mt_1()
                        .pt_1p5()
                        .px_2()
                        .pb_0p5()
                        .border_t_1()
                        .border_color(border)
                        .justify_between()
                        .items_center()
                        .text_xs()
                        .text_color(muted)
                        .child(div().child(note))
                        .child(action),
                )
            })
    }
}

/// A row with a label, an optional description and any control at the right (a stepper, a
/// segmented switch); like [`super::SwitchRow`], which is the same with a switch.
#[derive(IntoElement)]
pub struct OptionRow {
    label: SharedString,
    description: Option<SharedString>,
    icon: Option<Ph>,
    control: Option<AnyElement>,
    disabled: bool,
}

impl OptionRow {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            description: None,
            icon: None,
            control: None,
            disabled: false,
        }
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// An icon before the label, like [`super::SwitchRow::icon`].
    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }

    /// Greys the text out; the control is disabled by the caller.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for OptionRow {
    fn render(self, _: &mut Window, cx: &mut gpui_kit::App) -> impl IntoElement {
        let theme = cx.theme();
        let (foreground, muted) = if self.disabled {
            (
                Tint::Disabled.of(theme.foreground),
                Tint::Disabled.of(theme.muted_foreground),
            )
        } else {
            (theme.foreground, theme.muted_foreground)
        };
        h_flex()
            .w_full()
            .min_h(FormSize::Medium.height())
            .gap_3()
            .px_2()
            .items_center()
            .justify_between()
            .child(
                h_flex()
                    .min_w_0()
                    .gap_2()
                    .items_center()
                    .when_some(self.icon, |this, icon| {
                        this.child(Icon::new(icon).size(icon::SMALL).text_color(muted))
                    })
                    .child(
                        v_flex()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_sm()
                                    .font_medium()
                                    .text_color(foreground)
                                    .child(self.label),
                            )
                            .when_some(self.description, |this, description| {
                                this.child(div().text_xs().text_color(muted).child(description))
                            }),
                    ),
            )
            .children(self.control.map(|control| div().flex_none().child(control)))
    }
}

//! Check rows and switch rows: a control with a label and a description.

use std::rc::Rc;

use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, h_flex, v_flex};
use gpui_kit::{
    App, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};

use super::FormSize;
use crate::foundations::tokens::{icon, width};
use crate::foundations::{Kbd, Tint};
use crate::icons::Ph;

type ToggleHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// A checkbox with its label and, under the label, a muted description lined up with it.
/// The label is part of the checkbox, so clicking it toggles.
#[derive(IntoElement)]
pub struct CheckRow {
    id: ElementId,
    label: SharedString,
    description: Option<SharedString>,
    checked: bool,
    indeterminate: bool,
    disabled: bool,
    on_change: Option<ToggleHandler>,
}

impl CheckRow {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
            checked: false,
            indeterminate: false,
            disabled: false,
            on_change: None,
        }
    }

    /// Muted text under the label.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// Neither on nor off: some of the things it stands for are on.
    pub fn indeterminate(mut self, indeterminate: bool) -> Self {
        self.indeterminate = indeterminate;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Called with the requested value; the owner stores it and redraws.
    pub fn on_change(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for CheckRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, hover) = (theme.muted_foreground, theme.list_hover);
        let (checked, disabled, indeterminate) = (self.checked, self.disabled, self.indeterminate);
        let handler = self.on_change;
        // The checkbox is the row's one control; a click on it stops here, so the row's own
        // click (on the description and the space around) does not flip it twice. An
        // indeterminate row turns on, as the checkbox does.
        let checkbox = Checkbox::new((self.id.clone(), "checkbox"))
            .label(self.label.clone())
            .accessibility_label(self.label)
            .checked(checked)
            .indeterminate(indeterminate)
            .disabled(disabled)
            .when_some(handler.clone(), |checkbox, handler| {
                checkbox.on_click(move |checked, window, cx| handler(*checked, window, cx))
            });
        v_flex()
            .id(self.id)
            .gap_0p5()
            .when(!disabled, |this| {
                this.cursor_pointer().hover(move |style| style.bg(hover))
            })
            .when_some(handler.filter(|_| !disabled), |this, handler| {
                this.on_click(move |_, window, cx| handler(indeterminate || !checked, window, cx))
            })
            .child(
                div()
                    .id("check-hold")
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(checkbox),
            )
            .when_some(self.description, |this, description| {
                this.child(
                    div()
                        .pl(width::CHECK_INDENT)
                        .text_xs()
                        .text_color(if disabled {
                            Tint::Disabled.of(muted)
                        } else {
                            muted
                        })
                        .child(description),
                )
            })
    }
}

/// A label and a description at the left, a switch at the right: a setting inside a dialog
/// or a form (in a settings card use [`crate::setting::SettingRow`]).
#[derive(IntoElement)]
pub struct SwitchRow {
    id: ElementId,
    label: SharedString,
    description: Option<SharedString>,
    icon: Option<Ph>,
    shortcut: Option<SharedString>,
    checked: bool,
    disabled: bool,
    size: FormSize,
    on_change: Option<ToggleHandler>,
}

impl SwitchRow {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
            icon: None,
            shortcut: None,
            checked: false,
            disabled: false,
            size: FormSize::default(),
            on_change: None,
        }
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// An icon before the label.
    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The shortcut that toggles the same thing elsewhere, written for the platform
    /// ("Ctrl+Alt+W"), as key caps before the switch.
    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn size(mut self, size: FormSize) -> Self {
        self.size = size;
        self
    }

    pub fn small(self) -> Self {
        self.size(FormSize::Small)
    }

    /// Called with the requested value; the owner stores it and redraws.
    pub fn on_change(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for SwitchRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (foreground, muted, hover) =
            (theme.foreground, theme.muted_foreground, theme.list_hover);
        let (foreground, muted) = if self.disabled {
            (Tint::Disabled.of(foreground), Tint::Disabled.of(muted))
        } else {
            (foreground, muted)
        };
        let (checked, disabled) = (self.checked, self.disabled);
        let handler = self.on_change;
        // The switch is the row's one control (focus, Space, its accessible name); a click
        // on it stops here, so the row's own click, which flips it from anywhere else in
        // the row, does not flip it twice.
        let switch = Switch::new((self.id.clone(), "switch"))
            .checked(checked)
            .accessibility_label(self.label.clone())
            .disabled(disabled)
            .when_some(handler.clone(), |switch, handler| {
                switch.on_change(move |checked, window, cx| handler(*checked, window, cx))
            });
        h_flex()
            .id(self.id)
            .w_full()
            .min_h(self.size.height())
            .gap_3()
            .px_2()
            .rounded(theme.radius)
            .items_center()
            .justify_between()
            .when(!disabled, |this| {
                this.cursor_pointer().hover(move |style| style.bg(hover))
            })
            .when_some(handler.filter(|_| !disabled), |this, handler| {
                this.on_click(move |_, window, cx| handler(!checked, window, cx))
            })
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
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(foreground)
                                    .child(self.label),
                            )
                            .when_some(self.description, |this, description| {
                                this.child(div().text_xs().text_color(muted).child(description))
                            }),
                    ),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap_2()
                    .items_center()
                    .when_some(self.shortcut, |this, shortcut| {
                        this.child(Kbd::new(&shortcut))
                    })
                    .child(
                        div()
                            .id("switch-hold")
                            .on_click(|_, _, cx| cx.stop_propagation())
                            .child(self.size.apply(switch)),
                    ),
            )
    }
}

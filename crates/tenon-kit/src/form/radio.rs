//! The radio group.

use std::rc::Rc;

use gpui_kit::component::radio::Radio;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{
    App, Axis, ElementId, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _,
    Window, div, prelude::FluentBuilder as _,
};

use crate::foundations::Tint;
use crate::foundations::tokens::width;

type Change = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// One option of a [`RadioGroup`].
#[derive(Debug, Clone)]
pub struct RadioOption {
    label: SharedString,
    description: Option<SharedString>,
    disabled: bool,
}

impl RadioOption {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            description: None,
            disabled: false,
        }
    }

    /// Muted text under the label, lined up with it.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// Exactly one of a few options, each a radio with a label and optionally a description.
/// Vertical by default; [`Self::horizontal`] puts short options in a row (they carry no
/// description there).
#[derive(IntoElement)]
pub struct RadioGroup {
    id: ElementId,
    options: Vec<RadioOption>,
    selected: Option<usize>,
    axis: Axis,
    disabled: bool,
    on_change: Option<Change>,
}

impl RadioGroup {
    pub fn new(id: impl Into<ElementId>, options: impl IntoIterator<Item = RadioOption>) -> Self {
        Self {
            id: id.into(),
            options: options.into_iter().collect(),
            selected: None,
            axis: Axis::Vertical,
            disabled: false,
            on_change: None,
        }
    }

    pub fn selected(mut self, selected: impl Into<Option<usize>>) -> Self {
        self.selected = selected.into();
        self
    }

    pub fn horizontal(mut self) -> Self {
        self.axis = Axis::Horizontal;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Called with the index of the option picked.
    pub fn on_change(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for RadioGroup {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let horizontal = self.axis == Axis::Horizontal;
        let items = self.options.into_iter().enumerate().map(|(index, option)| {
            let disabled = self.disabled || option.disabled;
            let handler = self.on_change.clone();
            let radio = Radio::new((self.id.clone(), SharedString::from(index.to_string())))
                .label(option.label.clone())
                .accessibility_label(option.label)
                .checked(self.selected == Some(index))
                .disabled(disabled)
                .on_click(move |_, window, cx| {
                    if let Some(handler) = &handler {
                        handler(index, window, cx);
                    }
                });
            v_flex().gap_0p5().child(radio).when(!horizontal, |this| {
                this.children(option.description.map(|description| {
                    div()
                        .pl(width::CHECK_INDENT)
                        .text_xs()
                        .text_color(if disabled {
                            Tint::Disabled.of(muted)
                        } else {
                            muted
                        })
                        .child(description)
                }))
            })
        });
        if horizontal {
            h_flex()
                .gap_4()
                .items_center()
                .children(items)
                .into_any_element()
        } else {
            v_flex().gap_2().children(items).into_any_element()
        }
    }
}

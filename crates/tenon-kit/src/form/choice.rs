//! The select.

use gpui_kit::component::searchable_list::{SearchableListDelegate, SearchableListItem};
use gpui_kit::component::select::{Select, SelectState};
use gpui_kit::{
    App, ElementId, Entity, IntoElement, ParentElement as _, Rems, RenderOnce, SharedString,
    Styled as _, Window, div, prelude::FluentBuilder as _,
};

use super::FormSize;
use crate::foundations::tokens::width;

/// How wide a [`Choice`] is.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum ChoiceWidth {
    /// [`width::FIELD_NARROW`]: a unit, a short list.
    Narrow,
    /// [`width::SELECT`]: the settings rows' select (language, interval).
    #[default]
    Standard,
    /// [`width::SETTING_INPUT`]: long names.
    Wide,
    /// The parent's width: a select in a dialog's form.
    Full,
}

impl ChoiceWidth {
    /// The width in rems, `None` for [`ChoiceWidth::Full`].
    pub fn rems(self) -> Option<Rems> {
        match self {
            ChoiceWidth::Narrow => Some(width::FIELD_NARROW),
            ChoiceWidth::Standard => Some(width::SELECT),
            ChoiceWidth::Wide => Some(width::SETTING_INPUT),
            ChoiceWidth::Full => None,
        }
    }
}

/// A select of one of the [`ChoiceWidth`]s over gpui-kit's [`SelectState`], which the caller
/// makes (its items and selected row) and listens to.
#[derive(IntoElement)]
pub struct Choice<D>
where
    D: SearchableListDelegate + 'static,
    <D::Item as SearchableListItem>::Value: PartialEq + Clone,
{
    id: ElementId,
    state: Entity<SelectState<D>>,
    label: SharedString,
    size: FormSize,
    width: ChoiceWidth,
    placeholder: Option<SharedString>,
    search_placeholder: Option<SharedString>,
    disabled: bool,
}

impl<D> Choice<D>
where
    D: SearchableListDelegate + 'static,
    <D::Item as SearchableListItem>::Value: PartialEq + Clone,
{
    /// `label` is the accessible name ("Language").
    pub fn new(
        id: impl Into<ElementId>,
        state: &Entity<SelectState<D>>,
        label: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            label: label.into(),
            size: FormSize::default(),
            width: ChoiceWidth::default(),
            placeholder: None,
            search_placeholder: None,
            disabled: false,
        }
    }

    pub fn size(mut self, size: FormSize) -> Self {
        self.size = size;
        self
    }

    pub fn small(self) -> Self {
        self.size(FormSize::Small)
    }

    pub fn width(mut self, width: ChoiceWidth) -> Self {
        self.width = width;
        self
    }

    /// What shows while nothing is selected.
    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// The hint in the search box of a searchable state.
    pub fn search_placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.search_placeholder = Some(placeholder.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl<D> RenderOnce for Choice<D>
where
    D: SearchableListDelegate + 'static,
    <D::Item as SearchableListItem>::Value: PartialEq + Clone,
{
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let select = Select::new(&self.state)
            .id(self.id)
            .accessibility_label(self.label)
            .disabled(self.disabled)
            .when_some(self.placeholder, |select, text| select.placeholder(text))
            .when_some(self.search_placeholder, |select, text| {
                select.search_placeholder(text)
            })
            .w_full();
        let frame = match self.width.rems() {
            Some(width) => div().w(width).flex_none(),
            None => div().w_full(),
        };
        frame.child(self.size.apply(select))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_rise() {
        let steps: Vec<_> = [
            ChoiceWidth::Narrow,
            ChoiceWidth::Standard,
            ChoiceWidth::Wide,
        ]
        .map(|w| w.rems().map(|r| r.0))
        .into();
        assert!(steps.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(ChoiceWidth::Full.rems().is_none());
    }
}

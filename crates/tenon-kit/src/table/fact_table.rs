//! `FactTable`: label, value and an optional note, for dialogs.

use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, SharedString, Styled as _, Window, div, prelude::FluentBuilder as _,
};

use crate::foundations::tokens::width;

/// One line of a [`FactTable`].
pub struct Fact {
    label: SharedString,
    value: AnyElement,
    note: Option<SharedString>,
}

impl Fact {
    /// `value` is text (`"3 421"`) or any element (a badge, a status dot).
    pub fn new(label: impl Into<SharedString>, value: impl IntoElement) -> Self {
        Self {
            label: label.into(),
            value: value.into_any_element(),
            note: None,
        }
    }

    /// A muted explanation in a third column.
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }
}

/// A small, non-virtualized table in a bordered box: the label in the muted color on the
/// left, the value in medium weight, and a muted note on the right when any line has one.
/// Lines are separated by a hairline. For long or sortable data use [`super::DataTable`].
#[derive(IntoElement)]
pub struct FactTable {
    id: ElementId,
    facts: Vec<Fact>,
}

impl FactTable {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            facts: Vec::new(),
        }
    }

    pub fn fact(mut self, fact: Fact) -> Self {
        self.facts.push(fact);
        self
    }

    pub fn facts(mut self, facts: impl IntoIterator<Item = Fact>) -> Self {
        self.facts.extend(facts);
        self
    }
}

impl RenderOnce for FactTable {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (border, muted) = (theme.border, theme.muted_foreground);
        let has_notes = self.facts.iter().any(|fact| fact.note.is_some());
        v_flex()
            .id(self.id)
            .w_full()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(border)
            .children(self.facts.into_iter().enumerate().map(|(ix, fact)| {
                h_flex()
                    .w_full()
                    .px_3()
                    .py_1p5()
                    .gap_3()
                    .text_sm()
                    .when(ix > 0, |this| this.border_t_1().border_color(border))
                    .child(
                        div()
                            .w(width::KEY_COLUMN)
                            .flex_none()
                            .truncate()
                            .text_color(muted)
                            .child(fact.label),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_medium()
                            .child(h_flex().min_w_0().overflow_hidden().child(fact.value)),
                    )
                    .when(has_notes, |this| {
                        this.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .text_color(muted)
                                .children(fact.note),
                        )
                    })
            }))
    }
}

//! The multi-line text area.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::{
    App, ElementId, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Rems,
    RenderOnce, SharedString, Styled as _, Window, div, prelude::FluentBuilder as _,
};

use super::{FormSize, LengthCounter};

/// A multi-line input in Tenon's sizes. The caller makes the [`TextareaState`]; its
/// `auto_grow(min_rows, max_rows)` is what makes the area grow with its text, and
/// [`Self::height`] fixes the height instead. [`Self::counter`] shows the length under the
/// area, at its right, in the warning and danger colors past the limits.
#[derive(IntoElement)]
pub struct TextArea {
    id: ElementId,
    state: Entity<TextareaState>,
    label: SharedString,
    size: FormSize,
    mono: bool,
    counter: Option<(usize, usize)>,
    error: bool,
    disabled: bool,
    readonly: bool,
    plain: bool,
    height: Option<Rems>,
    width: Option<Rems>,
}

impl TextArea {
    pub fn new(
        id: impl Into<ElementId>,
        state: &Entity<TextareaState>,
        label: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            label: label.into(),
            size: FormSize::default(),
            mono: false,
            counter: None,
            error: false,
            disabled: false,
            readonly: false,
            plain: false,
            height: None,
            width: None,
        }
    }

    /// Without a border, background or focus ring of its own, for a frame that has them.
    pub(crate) fn plain(mut self) -> Self {
        self.plain = true;
        self
    }

    pub fn size(mut self, size: FormSize) -> Self {
        self.size = size;
        self
    }

    pub fn small(self) -> Self {
        self.size(FormSize::Small)
    }

    /// The code font: patterns, commands, instructions.
    pub fn mono(mut self, mono: bool) -> Self {
        self.mono = mono;
        self
    }

    /// A character count under the area, warning past `soft` and danger past `hard`.
    pub fn counter(mut self, soft: usize, hard: usize) -> Self {
        self.counter = Some((soft, hard));
        self
    }

    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn readonly(mut self, readonly: bool) -> Self {
        self.readonly = readonly;
        self
    }

    /// A fixed height instead of the state's own rows.
    pub fn height(mut self, height: Rems) -> Self {
        self.height = Some(height);
        self
    }

    /// A fixed width; without one the area fills its parent.
    pub fn width(mut self, width: Rems) -> Self {
        self.width = Some(width);
        self
    }
}

impl RenderOnce for TextArea {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (danger, radius, mono_font) =
            (theme.danger, theme.radius, theme.mono_font_family.clone());
        let count = self.counter.map(|(soft, hard)| {
            let length = self.state.read(cx).value().chars().count();
            LengthCounter::new(length, soft, hard)
        });
        let mut area = Textarea::new(&self.state)
            .aria_label(self.label)
            .disabled(self.disabled)
            .readonly(self.readonly)
            .appearance(!self.plain);
        area = self.size.apply(area);
        if let Some(height) = self.height {
            area = area.h(height);
        }
        let frame = div().id(self.id);
        let frame = match self.width {
            Some(width) => frame.w(width).flex_none(),
            None => frame.w_full(),
        };
        frame
            .when(self.mono, |frame| frame.font_family(mono_font))
            .child(
                // The danger border is drawn over the control's own, so an error does not
                // make the field taller than its neighbours.
                div()
                    .w_full()
                    .relative()
                    .child(area)
                    .when(self.error, |wrap| {
                        wrap.child(
                            div()
                                .absolute()
                                .inset_0()
                                .border_1()
                                .border_color(danger)
                                .rounded(radius),
                        )
                    }),
            )
            .when_some(count, |frame, count| {
                frame.child(div().w_full().flex().justify_end().pt_1().child(count))
            })
    }
}

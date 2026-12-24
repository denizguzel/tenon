//! The text input.

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::{
    AnyElement, App, ElementId, Entity, Focusable as _, IntoElement, ParentElement as _, Rems,
    RenderOnce, SharedString, Styled as _, Window, div, prelude::FluentBuilder as _,
};

use super::{FormSize, LengthCounter};

/// A single-line input in Tenon's sizes. The caller makes the [`InputState`] (placeholder,
/// initial value, `masked(true)` for a secret) and listens to its events; `id` and `label`
/// (the accessible name) identify the field.
///
/// - Slots: [`Self::prefix`] and [`Self::suffix`] take any element (an icon, a
///   [`crate::foundations::Kbd`], a button); [`Self::counter`] puts a [`LengthCounter`] in
///   the suffix.
/// - [`Self::clearable`] adds a clear button while there is text; [`Self::reveal`] a show or
///   hide toggle for a masked state.
/// - [`Self::error`] draws the field in the danger color; the message under it is a
///   [`super::ValidationMessage`] (or a [`crate::dialog::Field`]'s `error`).
/// - Without [`Self::width`] it fills its parent.
#[derive(IntoElement)]
pub struct TextInput {
    id: ElementId,
    state: Entity<InputState>,
    label: SharedString,
    size: FormSize,
    mono: bool,
    prefix: Option<AnyElement>,
    suffix: Option<AnyElement>,
    counter: Option<(usize, usize)>,
    clearable: bool,
    reveal: bool,
    error: bool,
    disabled: bool,
    readonly: bool,
    plain: bool,
    width: Option<Rems>,
}

impl TextInput {
    pub fn new(
        id: impl Into<ElementId>,
        state: &Entity<InputState>,
        label: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            label: label.into(),
            size: FormSize::default(),
            mono: false,
            prefix: None,
            suffix: None,
            counter: None,
            clearable: false,
            reveal: false,
            error: false,
            disabled: false,
            readonly: false,
            plain: false,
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

    /// The code font: paths, URLs, patterns, commands.
    pub fn mono(mut self, mono: bool) -> Self {
        self.mono = mono;
        self
    }

    /// An element before the text (an icon).
    pub fn prefix(mut self, prefix: impl IntoElement) -> Self {
        self.prefix = Some(prefix.into_any_element());
        self
    }

    /// An element after the text (a button, a hint).
    pub fn suffix(mut self, suffix: impl IntoElement) -> Self {
        self.suffix = Some(suffix.into_any_element());
        self
    }

    /// A character count in the suffix, warning past `soft` and danger past `hard`.
    pub fn counter(mut self, soft: usize, hard: usize) -> Self {
        self.counter = Some((soft, hard));
        self
    }

    /// A clear button while there is text.
    pub fn clearable(mut self, clearable: bool) -> Self {
        self.clearable = clearable;
        self
    }

    /// A show and hide toggle; the state must be masked.
    pub fn reveal(mut self, reveal: bool) -> Self {
        self.reveal = reveal;
        self
    }

    /// A danger border: the value is wrong (say why in a [`super::ValidationMessage`] under
    /// it). While the field has focus, the focus ring shows instead, as on any field.
    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Selectable and copyable, but the user cannot change it.
    pub fn readonly(mut self, readonly: bool) -> Self {
        self.readonly = readonly;
        self
    }

    /// A fixed width; without one the field fills its parent.
    pub fn width(mut self, width: Rems) -> Self {
        self.width = Some(width);
        self
    }
}

impl RenderOnce for TextInput {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focused = self.state.read(cx).focus_handle(cx).is_focused(window);
        let error = self.error && !focused;
        let theme = cx.theme();
        let (danger, radius, mono_font) =
            (theme.danger, theme.radius, theme.mono_font_family.clone());
        let count = self.counter.map(|(soft, hard)| {
            let length = self.state.read(cx).value().chars().count();
            LengthCounter::new(length, soft, hard)
        });
        let suffix = match (count, self.suffix) {
            (None, None) => None,
            (count, suffix) => Some(
                h_flex()
                    .gap_1()
                    .items_center()
                    .children(count)
                    .children(suffix)
                    .into_any_element(),
            ),
        };
        let mut input = Input::new(&self.state)
            .id(self.id)
            .aria_label(self.label)
            .cleanable(self.clearable)
            .disabled(self.disabled)
            .readonly(self.readonly)
            .appearance(!self.plain)
            .when(self.reveal, |input| input.mask_toggle());
        input = self.size.apply(input);
        if let Some(prefix) = self.prefix {
            input = input.prefix(prefix);
        }
        if let Some(suffix) = suffix {
            input = input.suffix(suffix);
        }
        let frame = match self.width {
            Some(width) => div().w(width).flex_none(),
            None => div().w_full(),
        };
        frame
            .when(self.mono, |frame| frame.font_family(mono_font))
            .child(
                // The danger border is drawn over the control's own, so an error does not
                // make the field taller than its neighbours.
                div().w_full().relative().child(input).when(error, |wrap| {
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
    }
}

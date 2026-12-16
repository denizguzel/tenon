//! The path field: an input with a Browse button.

use std::rc::Rc;

use gpui_kit::component::h_flex;
use gpui_kit::component::input::InputState;
use gpui_kit::{
    App, ClickEvent, ElementId, Entity, IntoElement, ParentElement as _, RenderOnce, SharedString,
    Styled as _, Window, div,
};

use super::{FormSize, TextInput};
use crate::controls::{ActionButton, ButtonSize, IconButton};
use crate::icons::Ph;

type Browse = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A path input in the code font with a Browse button beside it. The kit does not open the
/// picker: `on_browse` does (a folder dialog that then sets the state's value). Browse is a
/// labeled button ("Browse…") by default, or an icon button with [`Self::icon_only`].
#[derive(IntoElement)]
pub struct PathField {
    id: ElementId,
    state: Entity<InputState>,
    label: SharedString,
    browse_label: SharedString,
    size: FormSize,
    icon_only: bool,
    error: bool,
    disabled: bool,
    on_browse: Option<Browse>,
}

impl PathField {
    /// `label` is the input's accessible name; `browse_label` the button's text or tooltip.
    pub fn new(
        id: impl Into<ElementId>,
        state: &Entity<InputState>,
        label: impl Into<SharedString>,
        browse_label: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            label: label.into(),
            browse_label: browse_label.into(),
            size: FormSize::default(),
            icon_only: false,
            error: false,
            disabled: false,
            on_browse: None,
        }
    }

    pub fn size(mut self, size: FormSize) -> Self {
        self.size = size;
        self
    }

    pub fn small(self) -> Self {
        self.size(FormSize::Small)
    }

    /// Browse as a folder icon with the label as its tooltip.
    pub fn icon_only(mut self, icon_only: bool) -> Self {
        self.icon_only = icon_only;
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

    pub fn on_browse(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_browse = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for PathField {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let button_size = match self.size {
            FormSize::Small => ButtonSize::Small,
            FormSize::Medium => ButtonSize::Medium,
        };
        let browse_id = (self.id.clone(), "browse");
        let handler = self.on_browse;
        let browse = if self.icon_only {
            let mut button = IconButton::new(browse_id, Ph::FolderOpen, self.browse_label)
                .kind(crate::controls::ButtonKind::Outline)
                .size(button_size)
                .disabled(self.disabled);
            if let Some(handler) = handler {
                button = button.on_click(move |event, window, cx| handler(event, window, cx));
            }
            div().flex_none().child(button).into_any_element()
        } else {
            let mut button = ActionButton::outline(browse_id, self.browse_label)
                .size(button_size)
                .disabled(self.disabled);
            if let Some(handler) = handler {
                button = button.on_click(move |event, window, cx| handler(event, window, cx));
            }
            div().flex_none().child(button).into_any_element()
        };
        h_flex()
            .w_full()
            .gap_2()
            .items_center()
            .child(
                div().flex_1().min_w_0().child(
                    TextInput::new(self.id, &self.state, self.label)
                        .size(self.size)
                        .mono(true)
                        .error(self.error)
                        .disabled(self.disabled),
                ),
            )
            .child(browse)
    }
}

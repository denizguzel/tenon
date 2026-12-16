//! `DataTreeRow`: a key, its type and its value in a data file's tree.

use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, Icon, h_flex};
use gpui_kit::{
    App, ClickEvent, ElementId, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, prelude::FluentBuilder as _,
};

use super::metrics;
use crate::foundations::tokens::{Tint, height, icon};
use crate::foundations::{Badge, Tone};
use crate::icons::Ph;

/// What kind of value a row holds, which picks its color and its default type badge tone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueKind {
    Object,
    Array,
    String,
    Number,
    Bool,
    Null,
}

impl ValueKind {
    /// Whether the value has children.
    pub fn is_container(self) -> bool {
        matches!(self, ValueKind::Object | ValueKind::Array)
    }

    fn color(self, theme: &gpui_kit::component::Theme) -> Hsla {
        match self {
            ValueKind::Object | ValueKind::Array => theme.muted_foreground,
            ValueKind::String => theme.success,
            ValueKind::Number => theme.warning,
            ValueKind::Bool => theme.ring,
            ValueKind::Null => theme.muted_foreground,
        }
    }

    fn tone(self) -> Tone {
        match self {
            ValueKind::Object | ValueKind::Array | ValueKind::Null => Tone::Muted,
            ValueKind::String => Tone::Success,
            ValueKind::Number => Tone::Warning,
            ValueKind::Bool => Tone::Accent,
        }
    }
}

type ToggleHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A row of a JSON, YAML or TOML tree: indentation by depth, a disclosure for containers,
/// the key in the code font, a type badge and the value (a summary such as `{3}` for a
/// container). The app owns which rows are open and passes the visible ones to a list.
#[derive(IntoElement)]
pub struct DataTreeRow {
    id: ElementId,
    depth: usize,
    key: Option<SharedString>,
    kind: ValueKind,
    type_label: Option<SharedString>,
    value: Option<SharedString>,
    expanded: bool,
    selected: bool,
    on_toggle: Option<ToggleHandler>,
}

impl DataTreeRow {
    pub fn new(id: impl Into<ElementId>, kind: ValueKind) -> Self {
        Self {
            id: id.into(),
            depth: 0,
            key: None,
            kind,
            type_label: None,
            value: None,
            expanded: false,
            selected: false,
            on_toggle: None,
        }
    }

    pub fn depth(mut self, depth: usize) -> Self {
        self.depth = depth;
        self
    }

    /// The key or array index; none for the document's root.
    pub fn key(mut self, key: impl Into<SharedString>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// The type badge's text ("string", "number"); no badge when not set.
    pub fn type_label(mut self, label: impl Into<SharedString>) -> Self {
        self.type_label = Some(label.into());
        self
    }

    /// The value as text, or a container's summary.
    pub fn value(mut self, value: impl Into<SharedString>) -> Self {
        self.value = Some(value.into());
        self
    }

    /// Whether a container is open (its disclosure points down).
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Called when the disclosure or the row of a container is clicked.
    pub fn on_toggle(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for DataTreeRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let container = self.kind.is_container();
        let disclosure = if container {
            let ph = if self.expanded {
                Ph::CaretDown
            } else {
                Ph::CaretRight
            };
            Some(
                Icon::new(ph)
                    .size(icon::SMALL)
                    .text_color(theme.muted_foreground),
            )
        } else {
            None
        };
        let row = h_flex()
            .id(self.id)
            .test_support()
            .role(Role::TreeItem)
            .h(height::ROW)
            .w_full()
            .pl_2()
            .pr_3()
            .gap_2()
            .font_family(theme.mono_font_family.clone())
            .text_xs()
            .when(self.selected, |this| {
                this.bg(Tint::Selected.of(theme.primary))
            })
            .when(!self.selected, |this| {
                let hover = Tint::Hover.of(theme.foreground);
                this.hover(move |style| style.bg(hover))
            })
            .child(
                h_flex()
                    .flex_none()
                    .justify_end()
                    .w(metrics::INDENT * (self.depth as f32) + metrics::DISCLOSURE)
                    .child(
                        div()
                            .flex_none()
                            .w(metrics::DISCLOSURE)
                            .children(disclosure),
                    ),
            )
            .children(self.key.map(|key| {
                div()
                    .flex_none()
                    .max_w(metrics::CHANGE_LABEL)
                    .truncate()
                    .child(key)
            }))
            .children(
                self.type_label
                    .map(|label| Badge::new(label).tone(self.kind.tone()).small()),
            )
            .children(self.value.map(|value| {
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(self.kind.color(theme))
                    .child(value)
            }));
        match (container, self.on_toggle) {
            (true, Some(handler)) => row
                .cursor_pointer()
                .aria_expanded(self.expanded)
                .on_click(move |event, window, cx| handler(event, window, cx))
                .into_any_element(),
            _ => row.into_any_element(),
        }
    }
}

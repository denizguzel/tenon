//! [`LockedValue`]: a setting's value that cannot be changed.

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div,
    prelude::FluentBuilder as _,
};

use crate::foundations::{Badge, Tone};
use crate::icons::Ph;

/// A muted [`Badge`] with a lock in place of a control, for settings that always hold
/// ("Always"). [`Self::reason`] says why, in a tooltip and to screen readers.
#[derive(IntoElement)]
pub struct LockedValue {
    id: ElementId,
    label: SharedString,
    icon: Ph,
    reason: Option<SharedString>,
}

impl LockedValue {
    /// A badge reading `label`; `id` must be unique on the page (it carries the tooltip).
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            // assets/icons has no lock yet; Phosphor's `lock-simple` would replace this.
            icon: Ph::ShieldCheck,
            reason: None,
        }
    }

    /// Another icon instead of the lock.
    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = icon;
        self
    }

    /// Why the setting cannot be changed.
    pub fn reason(mut self, reason: impl Into<SharedString>) -> Self {
        self.reason = Some(reason.into());
        self
    }
}

impl RenderOnce for LockedValue {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .id(self.id)
            .test_support()
            .role(Role::Label)
            .aria_label(self.label.clone())
            .flex_none()
            .when_some(self.reason, |this, reason| {
                this.aria_description(reason.clone())
                    .tooltip(move |window, cx| Tooltip::new(reason.clone()).build(window, cx))
            })
            .child(Badge::new(self.label).tone(Tone::Muted).icon(self.icon))
    }
}

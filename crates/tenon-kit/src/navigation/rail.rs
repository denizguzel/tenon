use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, v_flex};
use gpui_kit::{
    App, ClickEvent, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, prelude::FluentBuilder as _,
};

use crate::foundations::Tint;
use crate::foundations::tokens::icon;
use crate::icons::Ph;

/// A vertical list of sections, each an icon and a label, the selected one on a tint of the
/// accent. The caller sets the width (it fills its parent by default) and any divider.
#[derive(IntoElement)]
pub struct SectionRail {
    id: ElementId,
    items: Vec<(Ph, SharedString)>,
    selected: Option<usize>,
    on_change: Option<super::OnSelect>,
}

impl SectionRail {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            items: Vec::new(),
            selected: None,
            on_change: None,
        }
    }

    /// A row with `icon` and `label`.
    pub fn item(mut self, icon: Ph, label: impl Into<SharedString>) -> Self {
        self.items.push((icon, label.into()));
        self
    }

    /// The selected row, or `None`.
    pub fn selected(mut self, selected: impl Into<Option<usize>>) -> Self {
        self.selected = selected.into();
        self
    }

    /// Called with the index of the row clicked.
    pub fn on_change(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for SectionRail {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (primary, muted, foreground) =
            (theme.primary, theme.muted_foreground, theme.foreground);
        let (hover, ring, radius) = (theme.list_hover, theme.ring, theme.radius);
        let mut rail = v_flex().w_full().gap_0p5();
        for (ix, (icon, label)) in self.items.into_iter().enumerate() {
            let on = self.selected == Some(ix);
            let on_select = self.on_change.clone();
            rail = rail.child(
                gpui_kit::component::h_flex()
                    .id((self.id.clone(), format!("item-{ix}")))
                    .test_support()
                    .role(Role::Tab)
                    .aria_label(label.clone())
                    .aria_selected(on)
                    .h_8()
                    .px_2()
                    .gap_2()
                    .items_center()
                    .rounded(radius)
                    .text_sm()
                    .cursor_pointer()
                    .w_full()
                    .focus_visible(move |this| this.border_1().border_color(ring))
                    .when(on, |this| {
                        this.bg(Tint::Selected.of(primary))
                            .font_medium()
                            .text_color(foreground)
                    })
                    .when(!on, |this| {
                        this.text_color(muted)
                            .hover(move |this| this.bg(hover).text_color(foreground))
                    })
                    .child(Icon::new(icon).size(icon::DEFAULT).text_color(if on {
                        primary
                    } else {
                        muted
                    }))
                    .child(label)
                    .on_click(move |_: &ClickEvent, window, cx| {
                        if let Some(on_select) = &on_select {
                            on_select(ix, window, cx);
                        }
                    }),
            );
        }
        rail
    }
}

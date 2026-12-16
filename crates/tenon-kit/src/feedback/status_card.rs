//! [`StatusCard`]: one feature's state at a glance.

use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement, RenderOnce,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    div, prelude::FluentBuilder as _,
};

use super::Dimmed;
use crate::foundations::{IconTile, Tone};
use crate::icons::Ph;
use crate::layout::{StatTile, TileStrip};

/// A card for one feature's state: a hero row (a large accent [`IconTile`], title,
/// description and a trailing control such as a switch) and an optional strip of stats
/// under it, a compact [`TileStrip`] of [`StatTile`]s. It sits among settings groups and looks like them (`background`, hairline,
/// `radius_lg`).
#[derive(IntoElement)]
pub struct StatusCard {
    id: ElementId,
    icon: Ph,
    title: SharedString,
    description: SharedString,
    control: Option<AnyElement>,
    stats: Vec<StatTile>,
    stats_dimmed: bool,
}

impl StatusCard {
    pub fn new(
        id: impl Into<ElementId>,
        icon: Ph,
        title: impl Into<SharedString>,
        description: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            icon,
            title: title.into(),
            description: description.into(),
            control: None,
            stats: Vec::new(),
            stats_dimmed: false,
        }
    }

    /// The trailing control of the hero row, usually a switch.
    pub fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }

    /// The stats strip: one equal-width tile per stat ([`StatTile::dot`], [`StatTile::note`]
    /// and [`StatTile::on_click`] for a tile that opens something).
    pub fn stats(mut self, stats: impl IntoIterator<Item = StatTile>) -> Self {
        self.stats = stats.into_iter().collect();
        self
    }

    /// Fades the stats and stops their clicks (the feature is off), with [`Dimmed`].
    pub fn stats_dimmed(mut self, dimmed: bool) -> Self {
        self.stats_dimmed = dimmed;
        self
    }
}

impl RenderOnce for StatusCard {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (border, muted, radius) = (theme.border, theme.muted_foreground, theme.radius_lg);
        let count = self.stats.len();
        v_flex()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .aria_label(self.title.clone())
            .w_full()
            .overflow_hidden()
            .rounded(radius)
            .border_1()
            .border_color(border)
            .bg(theme.background)
            .child(
                h_flex()
                    .items_center()
                    .gap_3()
                    .px_4()
                    .py_3()
                    .child(IconTile::new(self.icon).large().tone(Tone::Accent))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(div().text_sm().font_semibold().child(self.title))
                            .child(div().text_xs().text_color(muted).child(self.description)),
                    )
                    .children(self.control.map(|control| div().flex_none().child(control))),
            )
            .when(count > 0, |this| {
                this.child(
                    div()
                        .w_full()
                        .border_t_1()
                        .border_color(border)
                        .child(Dimmed::new(
                            self.stats_dimmed,
                            TileStrip::new().compact(true).tiles(self.stats),
                        )),
                )
            })
    }
}

//! `StatTile` and `TileStrip`: figures side by side.

use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement as _, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, prelude::FluentBuilder as _, rems,
};

use crate::foundations::tokens::{Tint, icon, space};
use crate::foundations::{StatusDot, Tone};
use crate::icons::Ph;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// One figure: a muted label over a value, with an optional status dot before the value,
/// a muted note and chips after it ([`crate::git::SyncChip`], [`crate::git::AheadBehind`]),
/// a tooltip and a click. A value that is "none" is shown muted ([`StatTile::muted`]).
/// Tiles live in a [`TileStrip`], which sets their density.
#[derive(IntoElement)]
pub struct StatTile {
    id: ElementId,
    label: SharedString,
    value: SharedString,
    muted: bool,
    dot: Option<Tone>,
    note: Option<SharedString>,
    chips: Vec<AnyElement>,
    tooltip: Option<SharedString>,
    on_click: Option<ClickHandler>,
    compact: bool,
    divider: bool,
}

impl StatTile {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        value: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            value: value.into(),
            muted: false,
            dot: None,
            note: None,
            chips: Vec::new(),
            tooltip: None,
            on_click: None,
            compact: false,
            divider: false,
        }
    }

    /// Shows the value in the muted color (nothing to report).
    pub fn muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }

    /// A [`StatusDot`] in `tone` before the value ("● On").
    pub fn dot(mut self, tone: Tone) -> Self {
        self.dot = Some(tone);
        self
    }

    /// Small muted text after the value ("$0.00 subscription").
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// A small element after the value (a [`crate::git::SyncChip`]); call again for more.
    pub fn chip(mut self, chip: impl IntoElement) -> Self {
        self.chips.push(chip.into_any_element());
        self
    }

    /// Shown over the tile (an exact date behind "3 days ago").
    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    /// Makes the tile a button: a hover fill, the button role, and in a compact strip a
    /// trailing chevron.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for StatTile {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, border) = (theme.muted_foreground, theme.border);
        let hover = if self.compact {
            theme.list_hover
        } else {
            Tint::Hover.of(theme.primary)
        };
        let clickable = self.on_click.is_some();
        let compact = self.compact;
        let tooltip = self.tooltip;
        let label = SharedString::from(format!("{}: {}", self.label, self.value));
        let value = h_flex()
            .min_w_0()
            .map(|this| {
                if compact {
                    this.gap_1().items_baseline().text_sm().font_semibold()
                } else {
                    this.gap_1p5().text_base().font_medium()
                }
            })
            .when(self.muted, |this| this.text_color(muted))
            .map(|this| match self.dot {
                Some(tone) => this.child(StatusDot::new(tone, self.value.clone())),
                None => this.child(div().min_w_0().truncate().child(self.value.clone())),
            })
            .when_some(self.note, |this, note| {
                this.child(
                    div()
                        .flex_none()
                        .text_xs()
                        .font_normal()
                        .text_color(muted)
                        .child(note),
                )
            })
            .children(self.chips);
        let text = v_flex()
            .flex_1()
            .min_w_0()
            .gap_0p5()
            .child(
                div()
                    .truncate()
                    .text_xs()
                    .text_color(muted)
                    .child(self.label),
            )
            .child(value);
        h_flex()
            .id(self.id)
            .role(if clickable {
                Role::Button
            } else {
                Role::GenericContainer
            })
            .aria_label(label)
            .flex_1()
            .min_w_0()
            .items_center()
            .gap_2()
            .px_4()
            .map(|this| if compact { this.py_2p5() } else { this.py_3() })
            .when(self.divider, |this| this.border_r_1().border_color(border))
            .child(text)
            .when(clickable && compact, |this| {
                this.child(
                    Icon::new(Ph::CaretRight)
                        .size(icon::SMALL)
                        .text_color(muted),
                )
            })
            .when(clickable, |this| {
                this.cursor_pointer().hover(move |this| this.bg(hover))
            })
            .when_some(tooltip, |this, tooltip| {
                this.tooltip(move |window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(tooltip.clone()).build(window, cx)
                })
            })
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
            // Last, since the driver feature changes the element's type.
            .test_support()
    }
}

/// A row of [`StatTile`]s, a hairline between tiles. On its own it is a bordered box with
/// roomy tiles and inset dividers (a repository's figures); [`Self::compact`] is the strip
/// at a card's foot ([`crate::feedback::StatusCard`]): no frame, smaller values,
/// full-height dividers and a chevron on tiles that open something.
#[derive(IntoElement)]
pub struct TileStrip {
    tiles: Vec<StatTile>,
    compact: bool,
}

impl TileStrip {
    pub fn new() -> Self {
        Self {
            tiles: Vec::new(),
            compact: false,
        }
    }

    pub fn tile(mut self, tile: StatTile) -> Self {
        self.tiles.push(tile);
        self
    }

    pub fn tiles(mut self, tiles: impl IntoIterator<Item = StatTile>) -> Self {
        self.tiles.extend(tiles);
        self
    }

    /// The strip at a card's foot: the card draws the frame.
    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }
}

impl Default for TileStrip {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for TileStrip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let border = theme.border;
        let compact = self.compact;
        let count = self.tiles.len();
        let mut strip = h_flex().w_full().when(!compact, |this| {
            this.items_stretch()
                .rounded(theme.radius_lg)
                .border_1()
                .border_color(border)
        });
        for (ix, mut tile) in self.tiles.into_iter().enumerate() {
            tile.compact = compact;
            if compact {
                tile.divider = ix + 1 < count;
            } else if ix > 0 {
                strip = strip.child(div().flex_none().w_px().my(rems(space::M)).bg(border));
            }
            strip = strip.child(tile);
        }
        strip
    }
}

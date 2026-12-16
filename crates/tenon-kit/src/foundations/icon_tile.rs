//! `IconTile`: an icon on a tinted rounded square.

use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::{App, IntoElement, ParentElement as _, RenderOnce, Styled as _, Window, div};

use super::Tone;
use super::tokens::{height, icon, radius};
use crate::icons::Ph;

/// The two tile sizes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TileSize {
    /// 28px with a 15px icon: a setting row's lead, a list's lead.
    #[default]
    Small,
    /// 40px with an 18.75px icon: a dialog's heading, a status card's hero.
    Large,
}

/// An icon on a rounded square, the one tile of the kit: setting rows use
/// [`Tone::Neutral`] (the icon on the neutral well), dialog headings and status cards
/// [`Tone::Accent`] at [`TileSize::Large`]. The colors are [`Tone::color`] on
/// [`Tone::fill`], as for badges.
#[derive(Debug, IntoElement)]
pub struct IconTile {
    icon: Ph,
    size: TileSize,
    tone: Tone,
}

impl IconTile {
    /// A small, neutral tile.
    pub fn new(icon: Ph) -> Self {
        Self {
            icon,
            size: TileSize::default(),
            tone: Tone::default(),
        }
    }

    pub fn size(mut self, size: TileSize) -> Self {
        self.size = size;
        self
    }

    /// Shorthand for [`TileSize::Large`].
    pub fn large(self) -> Self {
        self.size(TileSize::Large)
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }
}

impl RenderOnce for IconTile {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (side, glyph, corner) = match self.size {
            TileSize::Small => (height::TILE_SMALL, icon::DEFAULT, radius::TILE_SMALL),
            TileSize::Large => (height::TILE_LARGE, icon::LARGE, radius::TILE_LARGE),
        };
        div()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(side)
            .rounded(corner)
            .bg(self.tone.fill(theme))
            .text_color(self.tone.color(theme))
            .child(Icon::new(self.icon).size(glyph))
    }
}

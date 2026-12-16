//! Sizes of chrome's own parts: tab widths, where counts sit on toolbar and rail icons, the
//! live dot's glow. They stay here because only these components draw them; the window's
//! frame (title bar, toolbar, tab bar, status bar, rail) and the strokes are in
//! [`crate::foundations::tokens`]. Rems follow the zoom; the pixel values are hairline-scale
//! offsets and glows.

use gpui_kit::{Pixels, Rems, px, rems};

use crate::foundations::tokens::px_rems;

/// The least width of a tab that is not pinned.
pub const TAB_MIN_WIDTH: Rems = rems(4.5);
/// The widest a group chip's name grows.
pub const GROUP_CHIP_MAX_WIDTH: Rems = rems(10.);
/// The widest a dropdown trigger's label grows (the branch picker).
pub const TRIGGER_LABEL_MAX_WIDTH: Rems = px_rems(260.);
/// A window caption glyph's cell in a title bar preview.
pub const CAPTION_WIDTH: Rems = px_rems(35.);

/// The strip between a group chip's left edge and the next tab, where a drop lands before it.
pub const GROUP_EDGE: Pixels = px(10.);
/// Where a changes dot sits over a pinned tab's badge.
pub const BADGE_DOT_OFFSET: Pixels = px(-2.);
/// Where a count sits on a rail entry: its top edge.
pub const RAIL_COUNT_TOP: Pixels = px(2.);
/// The count's left edge as a fraction of the entry's width (just over the icon's right
/// edge); a wide count grows to the right, away from the icon.
pub const RAIL_COUNT_LEFT: f32 = 0.6;
/// The status bar's live dot.
pub const LIVE_DOT: Rems = rems(0.5);
/// How far the live dot's glow reaches at its peak.
pub const LIVE_GLOW_BLUR: Pixels = px(6.);
/// How wide the live dot's glow spreads at its peak.
pub const LIVE_GLOW_SPREAD: Pixels = px(3.);
/// How long the live dot's glow takes to fade.
pub const LIVE_GLOW_MS: u64 = 700;
/// The dot of the development badge.
pub const DEV_DOT: Pixels = px(6.);

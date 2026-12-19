//! Foundations: the design tokens every other area builds on, and the smallest pieces.
//!
//! - [`tokens`]: spacing, radii, standard heights and widths, strokes, icon sizes and the
//!   [`Tint`] levels that replace literal `.opacity()` values (`zoomed` sizes for pixel APIs
//!   live in [`crate::theme`]).
//! - [`text`]: text roles (title, body, label, caption, muted, mono) as styled `Div`s.
//! - Small marks: [`Badge`] (every word on a pill), [`Chip`] (a pattern in the code font),
//!   [`CountPill`] (a number), [`Kbd`] (key caps), [`StatusLetter`] (A/M/D/R/C/!/?),
//!   [`StatusDot`] (a dot before a status text), [`BulletList`] (short points), [`Meter`] (a share of a whole) and
//!   [`IconTile`] (an icon on a tinted square).
//! - [`Tone`]: the meaning that picks a badge's, tile's or dot's color.
//! - [`focus_ring`]: the ring drawn on a keyboard-focused element.
//!
//! Colors come from the theme and [`crate::theme::TenonColors`], never literals. This area
//! depends on no other area of the kit.

mod badge;
mod bullets;
mod chip;
mod count_pill;
mod focus;
mod icon_tile;
mod kbd;
mod meter;
mod status_dot;
mod status_letter;
pub mod text;
pub mod tokens;

pub use badge::{Badge, BadgeSize, Tone};
pub use bullets::BulletList;
pub use chip::Chip;
pub use count_pill::{CountKind, CountPill, DEFAULT_CAP, count_text, with_count};
pub use focus::focus_ring;
pub use icon_tile::{IconTile, TileSize};
pub use kbd::{Kbd, parse_shortcut};
pub use meter::{Meter, clamp_share};
pub use status_dot::StatusDot;
pub use status_letter::{FileStatus, StatusLetter};
pub use tokens::{Tint, px_rems};

//! Settings building blocks, for Preferences and repository settings pages.
//!
//! - [`SettingsPage`]: the centered column of a page, a hint line over its groups.
//! - [`SettingsGroup`]: a card of rows with an optional title (and an element at the end of
//!   the title line) and a footer; can be dimmed while its feature is off. A search result's
//!   group takes a [`crate::navigation::SearchResultHeader`] as its title.
//! - [`SettingRow`]: icon tile, title and description on the left; a control, a value, or a
//!   value with a chevron that makes the row a link to a subpage.
//! - [`WideRow`]: a row whose control spans the full width under its title.
//! - [`LockedValue`]: a badge in place of a control for a setting that cannot be changed.
//! - [`match_ranges`]: where a search query occurs in a title (rows mark it with
//!   `highlight_matches`).
//!
//! Links in footers and descriptions are [`crate::controls::Link`]; status lines in
//! descriptions are [`crate::foundations::StatusDot`].

mod group;
mod highlight;
mod locked;
mod page;
mod row;
mod wide_row;

pub use group::{GroupRow, SettingsGroup};
pub use highlight::match_ranges;
pub use locked::LockedValue;
pub use page::SettingsPage;
pub use row::SettingRow;
pub use wide_row::WideRow;

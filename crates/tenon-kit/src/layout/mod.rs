//! Layout: how a view is divided and how its content is laid out.
//!
//! - [`Split`]: two panes with a draggable divider (hover and drag states, minimums,
//!   a size the caller keeps, double click to reset); [`SplitSize`] is the first pane's size.
//! - [`Pane`]: an optional header (a [`crate::list::PaneBar`]), a body and a footer.
//! - [`ScrollArea`] and [`with_scrollbar`]: the app's scrollbar on a container or a list.
//! - [`Page`], [`Section`] and [`SectionHeader`]: a centered, scrolling page of sections.
//! - [`Hero`]: the icon tile, name, actions and path of one repository.
//! - [`StatTile`] and [`TileStrip`]: a row of figures (with ahead/behind chips from
//!   [`crate::git::SyncChip`]), framed on a page or compact at a status card's foot.
//! - [`Card`] and [`ActionCard`]: a titled box, and a clickable card with a lead and a hint.
//! - [`ActionRow`] and [`KeyValueGrid`]: buttons aligned right, and keys over values.
//! - [`Welcome`] and [`WelcomeStep`]: the first start's two halves and one step's column.
//!
//! Text, icons and callbacks come from the caller; colors from the theme; sizes from
//! [`crate::foundations::tokens`]. Keyboard focus is [`crate::foundations::focus_ring`].

mod card;
mod grid;
mod hero;
mod page;
mod pane;
mod scroll;
mod split;
mod stat;
mod welcome;

pub use card::{ActionCard, Card};
pub use grid::{ActionAlign, ActionRow, KeyValueGrid};
pub use hero::Hero;
pub use page::{Page, Section, SectionHeader};
pub use pane::Pane;
pub use scroll::{ScrollArea, ScrollAxis, with_scrollbar};
pub use split::{Split, SplitSize};
pub use stat::{StatTile, TileStrip};
pub use welcome::{Welcome, WelcomeStep};

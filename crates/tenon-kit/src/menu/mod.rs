//! Menus and overlays you pick from: context and popup menu presets (icons, shortcuts,
//! checks, submenus, danger items), dropdown buttons, tooltips with shortcuts, popover
//! cards and the command palette's layout.
//!
//! - [`Menu`] and [`MenuItem`]: a builder layer over gpui-kit's `PopupMenu`; one `Menu` value
//!   serves `dropdown_menu`, `context_menu` and [`DropdownButton`]. Submenus are `Menu`s too
//!   (`submenu`, `submenu_with_icon`), shared parts join with `append`, and a long menu takes
//!   `max_height` and `scrollable`.
//! - [`DropdownButton`]: a button with a caret that opens a [`Menu`].
//! - [`ShortcutTooltip`] (also [`Tip`]): the kit's one tooltip, a label with an optional
//!   shortcut.
//! - [`PopoverCard`] and [`popover`]: title, body and actions in a popover, with the
//!   [`PopoverCard::commit`] hover card.
//! - [`PaletteFrame`], [`PaletteSection`] and [`PaletteRow`]: the command palette's layout.
//!
//! Text comes from the caller. Depends on `foundations` and `controls` only.

mod context;
mod dropdown;
mod item;
mod palette;
mod placement;
mod popover;
mod popover_card;
mod tooltip;

pub use context::{ContextMenu, ContextMenuExt};
pub use dropdown::DropdownButton;
pub use item::{Menu, MenuItem};
pub use palette::{PaletteFrame, PaletteRow, PaletteSection, subsequence_ranges};
pub use placement::{Floating, TRIGGER_GAP, WINDOW_MARGIN, resolve as resolve_placement};
pub use popover::{DropdownMenu, DropdownMenuPopover, Popover};
pub use popover_card::{PopoverCard, popover};
pub use tooltip::{ShortcutTooltip, Tip};

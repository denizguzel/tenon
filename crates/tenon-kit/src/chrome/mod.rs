//! Window chrome: the title bar and in-window menu bar, toolbars (button groups, split and
//! dropdown buttons), the workspace's tab strip, the status bar and its items, the running-
//! tasks pill, the update badge and the repository's icon rail.
//!
//! - [`TitleBar`], [`MenuBar`]: the first row, a drag area with the app name, the menu bar
//!   at its start and badges and buttons at its end (`no_drag` keeps those clickable).
//! - [`Toolbar`], [`ToolbarGroup`], [`ToolbarSeparator`], [`ToolbarButton`], [`SplitButton`],
//!   [`DropdownTrigger`]: the header under the tabs.
//! - [`TabStrip`], [`Tab`], [`TabGroupChip`]: repository tabs with a trailing slot (changes
//!   dot or close button), group chips, scrolling and an "all tabs" menu.
//! - [`StatusBar`], [`StatusItem`]: the bottom line, with warning and retry states and a live
//!   indicator.
//! - [`TaskPill`], [`TaskList`], [`TaskRow`]: running tasks in the title bar.
//! - [`UpdateBadge`]: the title bar's offer to update.
//! - [`IconRail`], [`RailItem`]: the repository's view switcher.
//!
//! Menus themselves belong to the `menu` area: a trigger here takes a [`crate::menu::Menu`].
//! Text comes from the caller.

mod color;
mod icon_rail;
pub mod metrics;
mod status_bar;
mod tab;
mod tab_strip;
mod task_pill;
mod title_bar;
mod toolbar;
mod update_badge;

use std::rc::Rc;

use gpui_kit::{App, ClickEvent, Window};

pub use color::{contrast_ratio, readable_on};
pub use icon_rail::{IconRail, RailItem, RailLayout};
pub use status_bar::{StatusBar, StatusItem};
pub use tab::{Tab, TabMarker, TabStatus};
pub use tab_strip::{TabGroupChip, TabStrip};
pub use task_pill::{TaskList, TaskPill, TaskRow};
pub use title_bar::{MenuBar, TitleBar, no_drag};
pub use toolbar::{
    DropdownTrigger, SplitButton, Toolbar, ToolbarButton, ToolbarGroup, ToolbarSeparator,
};
pub use update_badge::{DevBadge, DevStripe, DropOverlay, UpdateBadge, UpdateStage, ZoomIndicator};

/// A click handler shared by clones of a component.
pub(crate) type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

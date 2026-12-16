//! Navigation: moving between views and pages.
//!
//! - [`IconTabs`]: a row of tabs with an icon above a label, with optional trailing tabs
//!   set apart from the others.
//! - [`UnderlineTabs`]: text tabs over a hairline with an accent line under the selected one.
//! - [`SubpageHeader`]: back button, title and a hint line.
//! - [`NavStack`]: the pages opened inside a view, with back, and [`slide`], the animation
//!   a page comes in with.
//! - [`SearchResultHeader`]: the breadcrumb of where a result lives, with a Show link; the
//!   title of a [`crate::setting::SettingsGroup`] of results.
//! - [`Breadcrumb`]: a path of names with separators.
//! - [`SettingsNav`]: the left navigation of a settings dialog (search, rows, a labelled
//!   divider, an icon-rail mode).
//! - [`SectionRail`]: a vertical list of icon and label rows with a selected state.
//!
//! Selection follows the kit's pattern: `.selected(index or None)` and
//! `.on_change(|index, window, cx| ..)`.

mod breadcrumb;
mod icon_tabs;
mod rail;
mod search_result;
mod settings_nav;
mod stack;
mod subpage;
mod underline_tabs;

pub use breadcrumb::Breadcrumb;
pub use icon_tabs::IconTabs;
pub use rail::SectionRail;
pub use search_result::SearchResultHeader;
pub use settings_nav::{SETTINGS_NAV_RAIL_WIDTH, SETTINGS_NAV_WIDTH, SettingsNav};
pub use stack::{Direction, NavStack, slide};
pub use subpage::SubpageHeader;
pub use underline_tabs::UnderlineTabs;

use std::rc::Rc;

use gpui_kit::{App, ClickEvent, Window};

/// A handler of the tab or row picked, by index (`on_change`).
type OnSelect = Rc<dyn Fn(usize, &mut Window, &mut App)>;
/// A handler of a click.
type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

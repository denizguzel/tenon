//! Trees and sidebars: tree rows with disclosure and indentation guides, sidebar sections
//! with headers, counts and collapse, drag-over states and long virtualized lists.
//!
//! - [`TreeRow`]: a [`crate::list::ListRow`] for trees and sidebars: indentation guides, a
//!   disclosure chevron or a folder icon, a rename slot, a trailing count, picked (several
//!   rows selected) and drop-target states, drag source and drop target.
//! - [`Disclosure`] and [`IndentGuides`]: the chevron and the guide columns on their own.
//! - [`SidebarSection`]: a header with title, count, collapse and an action, an empty hint,
//!   and the rows below.
//! - [`DragGhost`], [`drop_tint`], [`insertion_edge`] and [`DropStyleExt`]: how a drag looks,
//!   whatever the payload: the ghost under the pointer, the tint of a drop target and the
//!   bar where a dragged item lands.
//! - [`ReorderRow`]: a row of an orderable list (the interactive rebase) with a drag handle,
//!   its index and move up and down buttons.
//!
//! Long lists are the `table` area's `VirtualList`, not repeated here.
//! - [`model`]: GPUI-free logic: folders from paths, visible lines, keyboard moves,
//!   several picked rows.

mod disclosure;
mod drag;
mod guides;
pub mod model;
mod reorder;
mod row;
mod section;

pub use disclosure::Disclosure;
pub use drag::{DragGhost, DropStyleExt, Edge, GhostShape, drop_tint, insertion_edge};
pub use guides::IndentGuides;
pub use model::{
    Expansion, NavMove, NavRow, PathLine, RowSelection, ancestors, nav_left, nav_parent, nav_right,
    nav_step, path_tree, shows_count, subtree, visible_lines,
};
pub use reorder::{ReorderDrag, ReorderRow};
pub use row::TreeRow;
pub use section::SidebarSection;

/// A toggle callback: gets whether the row is open after the click.
type ToggleHandler = std::rc::Rc<dyn Fn(bool, &mut gpui_kit::Window, &mut gpui_kit::App)>;
/// A handler for a right mouse press on a row or header.
type RightMouseHandler =
    std::rc::Rc<dyn Fn(&gpui_kit::MouseDownEvent, &mut gpui_kit::Window, &mut gpui_kit::App)>;

/// A click callback kept by a row.
type ClickHandler =
    std::rc::Rc<dyn Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App)>;

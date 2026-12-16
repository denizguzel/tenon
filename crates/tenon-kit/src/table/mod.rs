//! Tables: data tables with column headers, sorting and resizable columns, virtualized rows,
//! and the timing and fact tables of the app's dialogs.
//!
//! - [`DataTable`]: columns ([`Column`]) with a sticky header, sort arrows
//!   ([`SortState`], [`SortDirection`]), optional resizing ([`ColumnWidths`]) and
//!   virtualized rows ([`TableRow`]) with selection, hover, optional striping, and empty and
//!   loading states, per-cell old values and row tints for comparisons, optional sideways
//!   scrolling. Used by References and the table preview.
//! - [`VirtualList`]: a long single-column list over `uniform_list` with a fixed row height.
//! - [`FactTable`]: a small, non-virtualized label / value / note table for dialogs.
//! - [`TimingTable`]: measured steps with a median, slowest and a bar (Measure performance).

mod column;
mod data_table;
mod fact_table;
mod sort;
mod timing;
mod virtual_list;

pub use column::{Align, Column, ColumnWidth, MIN_COLUMN_WIDTH};
pub use data_table::{DataTable, RowTint, TableRow};
pub use fact_table::{Fact, FactTable};
pub use sort::{ColumnWidths, SortDirection, SortState};
pub use timing::{TimingRow, TimingState, TimingTable, timing_share};
pub use virtual_list::VirtualList;

use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::{App, Styled};

/// The one look of a table's column headings, [`DataTable`]'s and [`TimingTable`]'s:
/// `text_xs`, `font_medium`, muted (a sorted column turns it to the foreground).
pub(crate) fn header_text<E: Styled>(element: E, cx: &App) -> E {
    element
        .text_xs()
        .font_medium()
        .text_color(cx.theme().muted_foreground)
}

//! Lists and rows.
//!
//! - [`ListRow`]: a selectable row (selected, focused, hovered) with indentation, leading
//!   icon and trailing slot; [`PaneBar`] and [`HoverSlot`] go with it.
//! - [`ChoiceRow`], [`ChoiceList`] and [`RadioCards`]: pick one of a few options.
//! - [`PathRow`]: a path with the place it lives (a badge such as WSL or Windows) and a
//!   remove button.
//! - [`KeyValueRow`]: a key and an editable value, with remove.
//! - [`EditRow`]: fields side by side (host, kind, address) with a remove button, and its
//!   header row.
//! - [`FileLine`]: a file's status, path and the reason it is listed.
//! - [`FoldSection`]: a section that folds, with a count, a size note and a copy button; a
//!   stack of them ([`FoldEdge`]) reads as one bordered box.
//!
//! Marks come from [`crate::foundations`] ([`crate::foundations::StatusLetter`],
//! [`crate::foundations::Badge`]); buttons in rows are [`crate::controls::IconButton`]s.

mod choice;
mod edit_row;
mod file_line;
mod fold_section;
mod key_value;
mod path;
mod row;

pub use choice::{ChoiceList, ChoiceRow, RadioCards};
pub use edit_row::EditRow;
pub use file_line::{FileLine, FileMark};
pub use fold_section::{FoldEdge, FoldSection};
pub use key_value::KeyValueRow;
pub use path::{PathRow, PathTruncation, Place, split_path};
pub use row::{HoverSlot, ListRow, PaneBar, RowSize};

/// A click callback kept by a row.
type ClickHandler =
    std::rc::Rc<dyn Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App)>;

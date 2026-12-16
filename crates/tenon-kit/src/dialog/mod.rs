//! Dialogs.
//!
//! - Tenon's dialog frame: [`DialogHeading`] (title and hint, optionally on an icon tile),
//!   the content, a [`DialogFooter`] band with the actions, and labeled [`Field`]s, at one of
//!   the named [`DialogWidth`]s. [`FormDialog`] opens a dialog made of these pieces.
//! - [`ModalShell`], the large modal layout of Preferences-like dialogs: a header with
//!   title, a [`crate::controls::SearchField`] and close; centered
//!   [`crate::navigation::IconTabs`]; scrolling content (a [`crate::setting::SettingsPage`]);
//!   and a bottom strip (a [`crate::feedback::Banner`]).
//! - [`CodeBlock`]: lines of code on a tinted block, optionally with a Copy button.
//!
//! Buttons are [`crate::controls::ActionButton`]s and [`crate::controls::IconButton`]s; the
//! heading's tile is a [`crate::foundations::IconTile`]. The pieces take their texts from
//! the caller (no i18n here) and sit inside gpui-kit's
//! `Dialog` (`window.open_dialog`), which pads its content by 16px; the footer band and the
//! shell undo that padding to reach the dialog's edges.

mod code_block;
mod field;
mod footer;
mod heading;
mod modal;
mod open;
mod width;

pub use code_block::CodeBlock;
pub use field::Field;
pub use footer::DialogFooter;
pub use heading::DialogHeading;
pub use modal::ModalShell;
pub use open::FormDialog;
pub use width::DialogWidth;

/// gpui-kit's padding inside a dialog, on every side, in pixels.
pub(crate) const DIALOG_PADDING: f32 = 16.;

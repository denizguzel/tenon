//! Previews: the frames and parts around file previews (images and their comparisons, Markdown,
//! data trees, notebooks, binary files). The readers stay in the app.
//!
//! Everything here is presentation. The app owns the state a preview must keep across
//! reloads (zoom, mode, handle position, scroll) and passes it in; changes come back through
//! `on_change`/`on_split`-style handlers.
//!
//! - Frame: [`PreviewFrame`] (mode switch, meta, actions, body), [`SummaryBar`] (one summary
//!   line over a list), [`PaneLabel`] (the heading over one side of a before/after pair).
//! - Pictures: [`CheckerBoard`], [`ImageCompare`] with [`CompareMode`], [`CompareState`] and
//!   [`ComparePicture`] (side by side, swipe, onion skin, changed pixels), [`CompareHandle`],
//!   [`OpacitySlider`], [`ZoomBar`], [`PictureLabel`].
//! - Facts: [`PreviewCard`] with [`FactRow`] and [`Transition`] (binary, media and git facts).
//! - Rows: [`HexRow`] with the helpers in [`hex`], [`DataTreeRow`] (a key, its type and value),
//!   [`ChangeRow`] (a change in a data file, a lockfile or an archive), [`NotebookCell`] and
//!   its flat parts, [`MarkdownBody`].

mod change;
mod checker;
mod compare;
mod drag;
mod facts;
mod frame;
pub mod hex;
mod markdown;
mod notebook;
mod tree;
mod zoom;

pub use change::{ChangeKind, ChangeRow};
pub use checker::{Backdrop, CheckerBoard, MIN_PIXEL_GRID_SCALE, PixelGrid};
pub use compare::{
    CompareHandle, CompareMode, ComparePicture, CompareState, ImageCompare, OpacitySlider,
    PictureLabel,
};
pub use facts::{Delta, FactRow, PreviewCard, Transition};
pub use frame::{PaneLabel, PreviewFrame, SummaryBar};
pub use hex::HexRow;
pub use markdown::MarkdownBody;
pub use notebook::{
    CollapsedRow, DiffLine, LineTag, NotebookCell, NotebookCellHeader, OutputLabel,
};
pub use tree::{DataTreeRow, ValueKind};
pub use zoom::{ZoomBar, ZoomLabels, ZoomStep, percent_text};

/// Sizes only previews use, in rems so they follow the zoom. A second area that needs one
/// moves it to `foundations::tokens`.
pub mod metrics {
    use gpui_kit::{Pixels, Rems, px};

    use crate::foundations::tokens::px_rems;

    /// A checkerboard square, in picture pixels (a picture is not zoomed with the window).
    pub const CHECKER_CELL: Pixels = px(8.);
    /// The swipe handle's line.
    pub const HANDLE_LINE: Rems = px_rems(2.);
    /// The swipe handle's knob.
    pub const HANDLE_KNOB: Rems = px_rems(22.);
    /// Half of [`HANDLE_KNOB`].
    pub const HANDLE_KNOB_HALF: Rems = px_rems(11.);
    /// The opacity slider's width.
    pub const SLIDER_WIDTH: Rems = px_rems(128.);
    /// The slider's rail.
    pub const SLIDER_RAIL: Rems = px_rems(4.);
    /// The slider's thumb.
    pub const SLIDER_THUMB: Rems = px_rems(14.);
    /// Half of [`SLIDER_THUMB`].
    pub const SLIDER_THUMB_HALF: Rems = px_rems(7.);
    /// The row of text over a picture.
    pub const PICTURE_LABEL: Rems = px_rems(22.);
    /// Space between side-by-side pictures and around them.
    pub const PICTURE_GAP: Rems = px_rems(16.);
    /// A hex row's byte cell.
    pub const HEX_BYTE: Rems = px_rems(23.2);
    /// A hex row's ASCII cell.
    pub const HEX_ASCII: Rems = px_rems(9.6);
    /// The gap in the middle of the hex bytes (after the eighth).
    pub const HEX_GROUP_GAP: Rems = px_rems(8.);
    /// A hex row's offset column.
    pub const HEX_OFFSET: Rems = px_rems(80.);
    /// The sign column of a notebook line.
    pub const SIGN: Rems = px_rems(40.);
    /// One level of a tree's indentation.
    pub const INDENT: Rems = px_rems(16.);
    /// The disclosure slot of a tree row.
    pub const DISCLOSURE: Rems = px_rems(16.);
    /// A facts card's label column.
    pub const FACT_LABEL: Rems = px_rems(120.);
    /// The widest a change's value grows before it is cut short.
    pub const CHANGE_VALUE: Rems = px_rems(640.);
    /// The widest a change's label grows before it is cut short.
    pub const CHANGE_LABEL: Rems = px_rems(448.);
}

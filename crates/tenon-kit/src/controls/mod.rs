//! Controls: Tenon's presets over gpui-kit's inputs.
//!
//! - [`ActionButton`] and [`IconButton`]: primary, outline, ghost and danger presets with
//!   Tenon's sizes; icon buttons always carry a tooltip and an accessible label. An action
//!   button with a caret reads as a picker; both are `Selectable`, so a popover can open from
//!   them.
//! - [`Link`]: text in the link color that acts (a footer's "Look again", a search
//!   result's "Show"), the kit's only text link; a chevron for another page, a disclosure
//!   chevron for something shown in place.
//! - [`Segmented`]: a track of mutually exclusive segments (Light/Dark/System), with counts
//!   where a segment names a list (References).
//! - [`Stepper`]: a number with − and + and a range.
//! - [`SearchField`]: an input with a magnifier, a clear button and a shortcut hint.
//!
//! Text comes from the caller; colors from the theme. Controls depend only on
//! [`crate::foundations`].

mod button;
mod link;
mod search;
mod segmented;
mod stepper;

pub use button::{ActionButton, ButtonKind, ButtonSize, IconButton};
pub use link::Link;
pub use search::{SearchField, SearchSize};
pub use segmented::{Segment, Segmented, SegmentedSize};
pub use stepper::{Stepper, step_value};

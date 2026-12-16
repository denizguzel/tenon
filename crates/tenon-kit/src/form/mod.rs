//! Form controls in Tenon's sizes: inputs, text areas, selects, checkboxes, radios and
//! switches with labels, form rows, a path field with Browse, inline validation.
//!
//! - Text: [`TextInput`] (prefix and suffix slots, clear, password reveal, error state, a
//!   length counter) and [`TextArea`] (auto-grow comes from its state, mono, a counter);
//!   both wrap gpui-kit's `Input`/`Textarea` and take the caller's state entity, like
//!   [`crate::controls::SearchField`]. [`LengthCounter`] is the counter on its own.
//! - Choosing: [`Choice`] (a select at one of the standard [`ChoiceWidth`]s), [`CheckRow`] and
//!   [`SwitchRow`] (a label with a description), [`RadioGroup`] (options with descriptions,
//!   vertical or horizontal).
//! - Composed fields: [`PathField`] (an input with Browse), [`BranchField`] (a branch picker's
//!   look with the branch pill).
//! - Layout: [`FormRow`] (label above or beside), [`FormGrid`] (rows in one or more
//!   columns), [`FormSection`] (a titled group), [`ValidationMessage`] (an inline hint,
//!   warning, error or "valid" under a control).
//! - [`CommitBox`]: the commit message box (subject with a counter, description, amend,
//!   and a primary Commit with an optional split), with the assistant's [`AssistLine`] and
//!   [`CandidatePager`] for AI-written messages.
//! - [`ActionSelect`]: a compact select for a list row's action (interactive rebase).
//!
//! Every control takes an id first, a [`FormSize`], `.disabled(bool)`, and carries an
//! accessible label. Text comes from the caller; colors from the theme. Widths are the
//! named steps in [`crate::foundations::tokens::width`] (`FIELD_NARROW`, `SELECT`,
//! `SETTING_INPUT`, `LABEL_COLUMN`, `CHECK_INDENT`).

mod action_select;
mod assist;
mod branch_field;
mod choice;
mod commit_box;
mod counter;
mod layout;
mod options_panel;
mod path_field;
mod radio;
mod text_area;
mod text_input;
mod toggle;
mod validation;

pub use action_select::ActionSelect;
pub use assist::{
    AssistChips, AssistLine, AssistState, CandidateList, CandidatePager, step_candidate,
};
pub use branch_field::BranchField;
pub use choice::{Choice, ChoiceWidth};
pub use commit_box::CommitBox;
pub use counter::{LengthCounter, LengthLevel, length_level};
pub use layout::{FormGrid, FormRow, FormSection, LabelPlacement, Span, plan_rows};
pub use options_panel::{OptionRow, OptionsPanel};
pub use path_field::PathField;
pub use radio::{RadioGroup, RadioOption};
pub use text_area::TextArea;
pub use text_input::TextInput;
pub use toggle::{CheckRow, SwitchRow};
pub use validation::{Validation, ValidationMessage};

use gpui_kit::Rems;
use gpui_kit::component::{Sizable, Size};

use crate::foundations::tokens::height;

/// A control's height: `Medium` is the dialogs' (`h_8`), `Small` the panes' and
/// preferences' (`h_6`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FormSize {
    Small,
    #[default]
    Medium,
}

impl FormSize {
    /// The control's height.
    pub fn height(self) -> Rems {
        match self {
            FormSize::Small => height::CONTROL_SMALL,
            FormSize::Medium => height::CONTROL,
        }
    }

    /// Applies the size to a gpui-kit component (`Medium` is its default).
    pub(crate) fn apply<T: Sizable>(self, component: T) -> T {
        match self {
            FormSize::Small => component.with_size(Size::Small),
            FormSize::Medium => component,
        }
    }
}

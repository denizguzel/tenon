//! Tenon's UI kit on top of gpui-kit: the icons, the theme, and the components Tenon's
//! window is built from. Components take text and icons from the caller (no i18n here),
//! use theme tokens only, and each has a story in the `tenon-kit-gallery` binary. See
//! `README.md`.

// The components are builders that hold closures and elements, neither of which can print,
// so `Debug` on them would say nothing. Plain data types still derive it.
#![allow(
    missing_debug_implementations,
    reason = "builders hold closures and elements, which have no Debug"
)]

pub mod icons;
pub mod theme;

pub mod chrome;
pub mod code;
pub mod controls;
pub mod dialog;
pub mod feedback;
pub mod form;
pub mod foundations;
pub mod git;
pub mod layout;
pub mod list;
pub mod menu;
pub mod navigation;
pub mod preview;
pub mod setting;
pub mod table;
pub mod tree;

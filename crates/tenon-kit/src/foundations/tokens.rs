//! Design tokens as named values: spacing, radii, heights, widths, strokes, icon and text
//! sizes, and tint levels.
//!
//! Sizes are in rems (the window's zoom scales them); where an API wants pixels, use
//! [`crate::theme::zoomed`]. The numbers come from `docs/DESIGN.md` sections 1 and 3. Every
//! area of the kit takes its sizes and alphas from here; a size a component needs that is
//! not here is added here, not written inline.

use gpui_kit::{Hsla, Rems, rems};

use crate::theme::UI_FONT_SIZE;

/// `px` pixels at 100% zoom as rems, for sizes the design gives in pixels.
pub const fn px_rems(px: f32) -> Rems {
    rems(px / UI_FONT_SIZE)
}

/// The spacing steps, in rems; the grid unit is 0.25rem (`p_1`). Use them for lengths the
/// styling helpers (`gap_2`, `px_3`) do not reach.
pub mod space {
    /// 0.125rem, hairline gaps (`gap_0p5`).
    pub const XXS: f32 = 0.125;
    /// 0.25rem (`p_1`).
    pub const XS: f32 = 0.25;
    /// 0.5rem (`p_2`): the usual gap between related things.
    pub const S: f32 = 0.5;
    /// 0.75rem (`p_3`): padding inside cards and cells.
    pub const M: f32 = 0.75;
    /// 1rem (`p_4`): padding of dialogs and pages.
    pub const L: f32 = 1.;
    /// 1.5rem (`p_6`): between page sections.
    pub const XL: f32 = 1.5;
}

/// Corner radii. The theme's own `radius` (4) is the control radius; these name the rest.
pub mod radius {
    use gpui_kit::{Pixels, px};

    /// Controls, status letters, chips: `theme.radius`, 4px. Use this constant only
    /// where no `App` is at hand.
    pub const CONTROL: Pixels = px(4.);
    /// Dialogs, popovers and cards: `theme.radius_lg`, 10px.
    pub const DIALOG: Pixels = px(10.);
    /// Icon tiles of the 28px size.
    pub const TILE_SMALL: Pixels = px(6.);
    /// Icon tiles of the 40px size.
    pub const TILE_LARGE: Pixels = px(8.);

    /// The radius of a fill that sits inside a 1px border with radius `outer`: a card's
    /// first or last row, a dialog's footer band.
    pub fn inner(outer: Pixels) -> Pixels {
        outer - px(1.)
    }
}

/// Standard heights, in rems.
pub mod height {
    use gpui_kit::{Rems, rems};

    /// File, tree, sidebar and menu rows (`h_6`).
    pub const ROW: Rems = rems(1.5);
    /// Commit rows (`h_7`).
    pub const COMMIT_ROW: Rems = rems(1.75);
    /// Pane headers (`h_7`).
    pub const PANE_HEADER: Rems = rems(1.75);
    /// A settings row's least height: one line of label plus its description.
    pub const SETTING_ROW: Rems = rems(2.375);
    /// Icon buttons in a pane (`h_5`).
    pub const ICON_BUTTON_SMALL: Rems = rems(1.25);
    /// Header buttons and small inputs (`h_6`).
    pub const CONTROL_SMALL: Rems = rems(1.5);
    /// Dialog buttons and inputs (`h_8`).
    pub const CONTROL: Rems = rems(2.);
    /// A badge or a count pill.
    pub const BADGE: Rems = rems(1.125);
    /// A small badge or a toolbar count.
    pub const BADGE_SMALL: Rems = rems(1.);
    /// A count on a toolbar button (Pull, Push).
    pub const COUNT_TOOLBAR: Rems = rems(0.9375);
    /// A segmented control's track (28px at 100%): the settings rows' control height.
    pub const SEGMENTED: Rems = rems(1.875);
    /// A small segmented control, in bars inside a pane.
    pub const SEGMENTED_SMALL: Rems = rems(1.5);
    /// A stepper's buttons and value; with its border it is as tall as [`SEGMENTED`].
    pub const STEPPER: Rems = rems(1.75);
    /// A meter's bar.
    pub const METER: Rems = rems(0.4);
    /// The tallest a code block grows before it scrolls.
    pub const CODE_BLOCK_MAX: Rems = rems(12.);
    /// The tallest a scrollable menu gets (the branch picker's list).
    pub const MENU_MAX: Rems = rems(20.);
    /// The small icon tile (28px): setting rows, list leads.
    pub const TILE_SMALL: Rems = super::px_rems(28.);
    /// The large icon tile (40px): dialog headings, status cards.
    pub const TILE_LARGE: Rems = super::px_rems(40.);
    /// The title bar (2.25rem).
    pub const TITLE_BAR: Rems = rems(2.25);
    /// The toolbar under the tabs (2.25rem).
    pub const TOOLBAR: Rems = rems(2.25);
    /// The tab strip's row (`h_8`).
    pub const TAB_BAR: Rems = CONTROL;
    /// The status bar (`h_6`).
    pub const STATUS_BAR: Rems = ROW;
    /// A section card's header (2.25rem).
    pub const CARD_HEADER: Rems = rems(2.25);
}

/// Standard widths, in rems.
pub mod width {
    use gpui_kit::{Rems, rems};

    /// One tab of an icon tab strip (84px at 100%).
    pub const ICON_TAB: Rems = super::px_rems(84.);
    /// The widest a settings page's column grows.
    pub const SETTINGS_PAGE: Rems = rems(50.);
    /// A search or filter field of fixed width (a header's, a modal's).
    pub const SEARCH_FIELD: Rems = rems(16.);
    /// The widest a setting row's value grows before it is cut short.
    pub const SETTING_VALUE: Rems = rems(16.);
    /// A text input in a setting row (name, email, model).
    pub const SETTING_INPUT: Rems = rems(17.);
    /// A select in a setting row (language, fetch interval).
    pub const SELECT: Rems = rems(14.);
    /// The least width of a menu (a context menu, a dropdown's list).
    pub const MENU: Rems = rems(14.5);
    /// The key column of key/value rows.
    pub const KEY_COLUMN: Rems = rems(12.);
    /// The text column of an empty state.
    pub const EMPTY_STATE: Rems = rems(24.);
    /// A stepper's value cell.
    pub const STEPPER_VALUE: Rems = rems(2.25);
    /// The "2 / 5" between a diff's change arrows.
    pub const CHANGE_POSITION: Rems = rems(2.75);
    /// The widest a page's column grows (1100px at 100%).
    pub const PAGE: Rems = super::px_rems(1100.);
    /// A welcome step's column.
    pub const WELCOME_COLUMN: Rems = rems(27.);
    /// The repository's icon rail (80px at 100%).
    pub const RAIL: Rems = super::px_rems(80.);
    /// One rail entry: the rail minus its margins (70px at 100%).
    pub const RAIL_ITEM: Rems = super::px_rems(70.);
    /// The compact, icon-only rail (44px at 100%).
    pub const RAIL_COMPACT: Rems = super::px_rems(44.);
    /// One compact rail entry, a square (34px at 100%).
    pub const RAIL_COMPACT_ITEM: Rems = super::px_rems(34.);
    /// A toast.
    pub const TOAST: Rems = rems(23.);
    /// A popover card.
    pub const POPOVER: Rems = rems(20.);
    /// A popover that holds a list or a longer text: running tasks, a commit card.
    pub const POPOVER_WIDE: Rems = rems(24.);
    /// A narrow field or select: a number, a short key, a unit.
    pub const FIELD_NARROW: Rems = rems(8.);
    /// The label column of a form row whose label stands beside its control.
    pub const LABEL_COLUMN: Rems = rems(9.);
    /// A checkbox or radio mark and its gap: where a description lines up under its label.
    pub const CHECK_INDENT: Rems = rems(1.5);
    /// A count at a tree or list row's end.
    pub const COUNT_COLUMN: Rems = rems(1.25);
    /// The widest a ref badge's name grows before it is cut short.
    pub const REF_NAME_MAX: Rems = rems(14.);
    /// History's graph column at its widest.
    pub const GRAPH_MAX: Rems = rems(12.);
    /// History's author column.
    pub const AUTHOR_COLUMN: Rems = rems(10.);
    /// History's commit id column.
    pub const SHA_COLUMN: Rems = rems(4.5);
    /// History's date column.
    pub const DATE_COLUMN: Rems = rems(8.5);
}

/// Line widths in pixels: strokes stay sharp at every zoom, so they do not scale.
pub mod stroke {
    use gpui_kit::{Pixels, px};

    /// A hairline: borders, dividers, indentation guides.
    pub const HAIRLINE: Pixels = px(1.);
    /// A marker: a changed line's gutter bar, a drop marker, a group's underline, a key
    /// cap's lower edge.
    pub const MARKER: Pixels = px(2.);
    /// An accent line: the active tab's top edge, blame's age bar.
    pub const ACCENT: Pixels = px(3.);
}

/// Text sizes the `text_*` helpers do not have, in rems.
pub mod font {
    use gpui_kit::{Rems, rems};

    /// Counts on pills over icons and buttons (10px at 100%).
    pub const COUNT: Rems = rems(0.625);
}

/// Icon sizes, in rems (the `size_*` helpers).
pub mod icon {
    use gpui_kit::{Rems, rems};

    /// A status dot before a status text (`size_1p5`).
    pub const DOT: Rems = rems(0.375);
    /// Inside a badge (`size_3`).
    pub const BADGE: Rems = rems(0.75);
    /// In-pane icon buttons (`size_3p5`).
    pub const SMALL: Rems = rems(0.875);
    /// The default, in a fixed row slot (`size_4`).
    pub const DEFAULT: Rems = rems(1.);
    /// Icon tabs and large tiles (`size_5`).
    pub const LARGE: Rems = rems(1.25);
    /// An empty state's icon (`size_8`).
    pub const EMPTY_STATE: Rems = rems(2.);
}

/// The alpha levels a color is faded to, replacing the literal `.opacity(0.14)` and its
/// kin. A [`Tint`] applies to any color ([`Tint::of`]): a tint of `primary` is a selected
/// fill, of `warning` a warning band, of `muted` a quiet surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tint {
    /// The pointer over a row or a ghost control (0.06).
    Hover,
    /// A quiet fill: bands and banners, a card's tint, the chip under a filter (0.10).
    Subtle,
    /// A selected row or item, a label's background (0.16); status letters, badges.
    Selected,
    /// An emphasized tint: a count on a tab, an untracked file's letter (0.24).
    Strong,
    /// A border of a tinted shape (0.38; ref badges), and the mark behind a search match
    /// (of `warning`).
    Border,
    /// A muted surface that must still read as a surface: group headers, code blocks (0.4).
    Surface,
    /// Content that is switched off: the settings of a feature that is off, a graph row
    /// outside the branch filter (0.45).
    Dimmed,
    /// A disabled control's content (0.5).
    Disabled,
    /// Faded but still legible: a branch or tag no remote has (next to its crossed-out
    /// cloud), an empty state's icon (0.6).
    Faded,
    /// Toned down but whole: avatars in a list (0.8).
    Quiet,
}

impl Tint {
    /// Every level, weakest first.
    pub const ALL: [Tint; 10] = [
        Tint::Hover,
        Tint::Subtle,
        Tint::Selected,
        Tint::Strong,
        Tint::Border,
        Tint::Surface,
        Tint::Dimmed,
        Tint::Disabled,
        Tint::Faded,
        Tint::Quiet,
    ];

    /// The alpha factor.
    pub const fn alpha(self) -> f32 {
        match self {
            Tint::Hover => 0.06,
            Tint::Subtle => 0.10,
            Tint::Selected => 0.16,
            Tint::Strong => 0.24,
            Tint::Border => 0.38,
            Tint::Surface => 0.4,
            Tint::Dimmed => 0.45,
            Tint::Disabled => 0.5,
            Tint::Faded => 0.6,
            Tint::Quiet => 0.8,
        }
    }

    /// `color` at this level.
    pub fn of(self, color: impl Into<Hsla>) -> Hsla {
        color.into().opacity(self.alpha())
    }

    /// What the level is used for, for the gallery and the docs.
    pub const fn used_for(self) -> &'static str {
        match self {
            Tint::Hover => "Pointer over a row or ghost control",
            Tint::Subtle => "Bands, banners, filter chips, cards",
            Tint::Selected => "Selected items, badges, status letters",
            Tint::Strong => "Counts on tabs, emphasized letters",
            Tint::Border => "Border of a tinted shape, search marks",
            Tint::Surface => "Muted surfaces: group headers, code blocks",
            Tint::Dimmed => "Switched-off content, graph rows outside the filter",
            Tint::Disabled => "Disabled content",
            Tint::Faded => "Local-only refs, empty-state icons",
            Tint::Quiet => "Avatars in a list",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tints_rise() {
        let alphas: Vec<f32> = Tint::ALL.iter().map(|tint| tint.alpha()).collect();
        assert!(alphas.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(alphas.iter().all(|alpha| (0. ..=1.).contains(alpha)));
    }

    #[test]
    fn pixel_rems() {
        assert_eq!(px_rems(15.), rems(1.));
    }
}

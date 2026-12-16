//! The colors of diffs and code: line and word tints for added, removed, modified and
//! conflicting lines, the gutter's bars, hunk headers and line numbers. The line and word
//! tints are [`TenonColors`]' diff tokens (`docs/DESIGN.md` section 5, Diff); the rest comes
//! from the theme, with [`Tint`] levels.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{App, Hsla};

use crate::foundations::Tint;
use crate::theme::TenonColors;

/// Every color a diff or code view draws with, for the active theme.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DiffColors {
    /// An added line's background ([`TenonColors::diff_added_line`]).
    pub added_line: Hsla,
    /// The changed words of an added line ([`TenonColors::diff_added_word`]).
    pub added_word: Hsla,
    /// An added line's gutter bar and sign.
    pub added_gutter: Hsla,
    pub removed_line: Hsla,
    pub removed_word: Hsla,
    pub removed_gutter: Hsla,
    /// A line changed in place (side by side, or a file's lines against the index).
    pub modified_line: Hsla,
    pub modified_word: Hsla,
    pub modified_gutter: Hsla,
    /// A line inside a conflict.
    pub conflict_line: Hsla,
    pub conflict_gutter: Hsla,
    /// A hunk header's background and text.
    pub hunk_header_background: Hsla,
    pub hunk_header_foreground: Hsla,
    /// The empty side of a row in a side-by-side or merge view, and folds.
    pub filler: Hsla,
    /// Line numbers.
    pub line_number: Hsla,
    /// Lines picked for staging, and the line cursor.
    pub selected_line: Hsla,
}

impl DiffColors {
    pub fn get(cx: &App) -> Self {
        let theme = cx.theme();
        let colors = TenonColors::get(cx);
        Self {
            added_line: colors.diff_added_line,
            added_word: colors.diff_added_word,
            added_gutter: colors.added,
            removed_line: colors.diff_removed_line,
            removed_word: colors.diff_removed_word,
            removed_gutter: colors.deleted,
            modified_line: colors.diff_modified_line,
            modified_word: colors.diff_modified_word,
            modified_gutter: colors.modified,
            conflict_line: colors.diff_conflict_line,
            conflict_gutter: colors.conflict,
            hunk_header_background: theme.muted,
            hunk_header_foreground: theme.muted_foreground,
            filler: Tint::Surface.of(theme.muted),
            line_number: theme
                .highlight_theme
                .style
                .editor_line_number
                .unwrap_or(theme.muted_foreground),
            selected_line: theme.list_active,
        }
    }
}

/// What a line of a diff or a code view is, which picks its tint, gutter bar and sign.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineTint {
    /// Unchanged: no tint.
    #[default]
    Context,
    Added,
    Removed,
    /// Changed in place.
    Modified,
    /// Inside a conflict.
    Conflict,
    /// The empty side of a row (side by side, merge).
    Filler,
}

impl LineTint {
    /// Every tint, for the gallery.
    pub const ALL: [LineTint; 6] = [
        LineTint::Context,
        LineTint::Added,
        LineTint::Removed,
        LineTint::Modified,
        LineTint::Conflict,
        LineTint::Filler,
    ];

    /// The line's background, `None` for context.
    pub fn background(self, colors: &DiffColors) -> Option<Hsla> {
        match self {
            LineTint::Context => None,
            LineTint::Added => Some(colors.added_line),
            LineTint::Removed => Some(colors.removed_line),
            LineTint::Modified => Some(colors.modified_line),
            LineTint::Conflict => Some(colors.conflict_line),
            LineTint::Filler => Some(colors.filler),
        }
    }

    /// The background of the line's changed words.
    pub fn word(self, colors: &DiffColors) -> Option<Hsla> {
        match self {
            LineTint::Added => Some(colors.added_word),
            LineTint::Removed => Some(colors.removed_word),
            LineTint::Modified => Some(colors.modified_word),
            LineTint::Conflict => Some(Tint::Strong.of(colors.conflict_gutter)),
            LineTint::Context | LineTint::Filler => None,
        }
    }

    /// The bar at the gutter's left edge and the sign's color.
    pub fn bar(self, colors: &DiffColors) -> Option<Hsla> {
        match self {
            LineTint::Added => Some(colors.added_gutter),
            LineTint::Removed => Some(colors.removed_gutter),
            LineTint::Modified => Some(colors.modified_gutter),
            LineTint::Conflict => Some(colors.conflict_gutter),
            LineTint::Context | LineTint::Filler => None,
        }
    }

    /// The sign in the gutter: `+`, `-`, `~` for a line changed in place, `!` in a conflict.
    pub const fn sign(self) -> Option<char> {
        match self {
            LineTint::Added => Some('+'),
            LineTint::Removed => Some('-'),
            LineTint::Modified => Some('~'),
            LineTint::Conflict => Some('!'),
            LineTint::Context | LineTint::Filler => None,
        }
    }

    /// The tint of a patch line by its first character (`+`, `-`, space), as git writes it.
    pub fn from_patch(line: &str) -> Self {
        match line.as_bytes().first() {
            Some(b'+') => LineTint::Added,
            Some(b'-') => LineTint::Removed,
            _ => LineTint::Context,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::LineTint;

    #[test]
    fn signs_and_patch_lines() {
        assert_eq!(LineTint::from_patch("+fn main() {}"), LineTint::Added);
        assert_eq!(LineTint::from_patch("-old"), LineTint::Removed);
        assert_eq!(LineTint::from_patch(" same"), LineTint::Context);
        assert_eq!(LineTint::from_patch(""), LineTint::Context);
        assert_eq!(LineTint::Added.sign(), Some('+'));
        assert_eq!(LineTint::Context.sign(), None);
        assert_eq!(LineTint::Filler.sign(), None);
    }
}

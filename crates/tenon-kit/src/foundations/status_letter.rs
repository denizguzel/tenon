//! `StatusLetter`: a file's status as one letter on a tint, and the one mapping of
//! statuses to letters and colors.

use gpui_kit::{
    App, ElementId, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};

use gpui_kit::component::{ActiveTheme as _, StyledExt as _};

use super::tokens::Tint;
use crate::menu::Tip;
use crate::theme::TenonColors;

/// A file's state in the worktree or a commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileStatus {
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    Conflicted,
    Untracked,
}

impl FileStatus {
    pub const ALL: [FileStatus; 7] = [
        FileStatus::Added,
        FileStatus::Modified,
        FileStatus::Deleted,
        FileStatus::Renamed,
        FileStatus::Copied,
        FileStatus::Conflicted,
        FileStatus::Untracked,
    ];

    /// The letter: A, M, D, R, C, `!` for a conflict and `?` for an untracked file.
    pub const fn letter(self) -> char {
        match self {
            FileStatus::Added => 'A',
            FileStatus::Modified => 'M',
            FileStatus::Deleted => 'D',
            FileStatus::Renamed => 'R',
            FileStatus::Copied => 'C',
            FileStatus::Conflicted => '!',
            FileStatus::Untracked => '?',
        }
    }

    /// The status a git status code stands for: `A`, `M`, `D`, `R`, `C`, `T` (type
    /// change, shown as modified), `U` and `!` (unmerged), `?`. Case matters not.
    pub fn from_code(code: &str) -> Option<Self> {
        Some(match code.trim().to_ascii_uppercase().as_str() {
            "A" => FileStatus::Added,
            "M" | "T" => FileStatus::Modified,
            "D" => FileStatus::Deleted,
            "R" => FileStatus::Renamed,
            "C" => FileStatus::Copied,
            "U" | "!" => FileStatus::Conflicted,
            "?" => FileStatus::Untracked,
            _ => return None,
        })
    }

    /// The color: renamed and copied share one.
    pub fn color(self, colors: &TenonColors) -> Hsla {
        match self {
            FileStatus::Added => colors.added,
            FileStatus::Modified => colors.modified,
            FileStatus::Deleted => colors.deleted,
            FileStatus::Renamed | FileStatus::Copied => colors.renamed,
            FileStatus::Conflicted => colors.conflict,
            FileStatus::Untracked => colors.untracked,
        }
    }
}

/// The letter at the end of a file row: semibold `text_xs` in the status color on a
/// [`Tint::Selected`] of it. The color is never the only signal: the letter is.
///
/// [`Self::tooltip`] explains the status on hover ("Renamed (was old.rs)"); [`Self::id`]
/// names the element for a driver or script (a tooltip without one gets
/// `status-letter-<letter>`).
#[derive(Debug, IntoElement)]
pub struct StatusLetter {
    status: FileStatus,
    id: Option<ElementId>,
    tooltip: Option<SharedString>,
}

impl StatusLetter {
    pub fn new(status: FileStatus) -> Self {
        Self {
            status,
            id: None,
            tooltip: None,
        }
    }

    /// The element id; must be unique among siblings.
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// A tooltip saying what the status means.
    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }
}

impl RenderOnce for StatusLetter {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = self.status.color(&TenonColors::get(cx));
        let letter = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .min_w_5()
            .h_4()
            .px_1()
            .rounded(cx.theme().radius)
            .bg(Tint::Selected.of(color))
            .text_color(color)
            .text_xs()
            .font_semibold()
            .child(self.status.letter().to_string());
        if self.id.is_none() && self.tooltip.is_none() {
            return letter.into_any_element();
        }
        let id = self.id.unwrap_or_else(|| {
            ElementId::Name(format!("status-letter-{}", self.status.letter()).into())
        });
        letter
            .id(id)
            .when_some(self.tooltip, |this, text| {
                this.tooltip(move |_, cx| Tip::new(text.clone()).view(cx))
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::FileStatus;

    #[test]
    fn letters_round_trip() {
        for status in FileStatus::ALL {
            let letter = status.letter().to_string();
            assert_eq!(FileStatus::from_code(&letter), Some(status), "{status:?}");
        }
    }

    #[test]
    fn codes() {
        assert_eq!(FileStatus::from_code("U"), Some(FileStatus::Conflicted));
        assert_eq!(FileStatus::from_code("t"), Some(FileStatus::Modified));
        assert_eq!(FileStatus::from_code("X"), None);
        assert_eq!(FileStatus::from_code(""), None);
    }
}

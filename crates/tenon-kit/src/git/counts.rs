//! `SyncChip`, `AheadBehind` and `DiffStat`: how far a branch is from its upstream, and
//! how much a change adds and removes.

use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex};
use gpui_kit::{
    App, Hsla, IntoElement, ParentElement as _, Rems, RenderOnce, SharedString, Styled as _,
    Window, div, prelude::FluentBuilder as _,
};

use crate::foundations::Tint;
use crate::foundations::px_rems;
use crate::foundations::tokens::icon;
use crate::icons::Ph;
use crate::theme::TenonColors;

/// One block of a [`DiffStat`]'s bar.
pub const DIFF_BLOCK: Rems = px_rems(7.);
/// The blocks a [`DiffStat`]'s bar has.
pub const DIFF_BLOCKS: usize = 5;

/// Which way a count goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncDirection {
    /// Commits to push (`success`, arrow up).
    Ahead,
    /// Commits to pull (`warning`, arrow down).
    Behind,
}

/// How sync counts are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SyncStyle {
    /// The colored count on the neutral well ([`TenonColors::well`]): sidebar rows,
    /// References, Worktrees, a stat tile.
    #[default]
    Quiet,
    /// The count on a tint of its color: the Start page's chips.
    Tinted,
}

fn sync_color(direction: SyncDirection, cx: &App) -> (Ph, Hsla) {
    let theme = cx.theme();
    match direction {
        SyncDirection::Ahead => (Ph::ArrowUp, theme.success),
        SyncDirection::Behind => (Ph::ArrowDown, theme.warning),
    }
}

/// One direction of [`AheadBehind`]: an arrow and a count on a chip. The kit's one
/// ahead/behind chip (stat tiles take it too); a count of 0 draws nothing.
#[derive(Debug, IntoElement)]
pub struct SyncChip {
    direction: SyncDirection,
    count: u32,
    style: SyncStyle,
}

impl SyncChip {
    pub fn ahead(count: u32) -> Self {
        Self::new(SyncDirection::Ahead, count)
    }

    pub fn behind(count: u32) -> Self {
        Self::new(SyncDirection::Behind, count)
    }

    pub fn new(direction: SyncDirection, count: u32) -> Self {
        Self {
            direction,
            count,
            style: SyncStyle::default(),
        }
    }

    pub fn style(mut self, style: SyncStyle) -> Self {
        self.style = style;
        self
    }
}

impl RenderOnce for SyncChip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        if self.count == 0 {
            return div().into_any_element();
        }
        let (arrow, color) = sync_color(self.direction, cx);
        let well = TenonColors::get(cx).well;
        let theme = cx.theme();
        h_flex()
            .flex_none()
            .items_center()
            .rounded(theme.radius)
            .text_xs()
            .text_color(color)
            .map(|this| match self.style {
                SyncStyle::Quiet => this.gap_0p5().px_1().bg(well),
                SyncStyle::Tinted => this
                    .gap_1()
                    .px_1p5()
                    .py_0p5()
                    .font_medium()
                    .bg(Tint::Selected.of(color)),
            })
            .child(Icon::new(arrow).size(icon::BADGE))
            .child(self.count.to_string())
            .into_any_element()
    }
}

/// How far a branch is from its upstream: an ahead chip and a behind chip, each only when
/// its count is above zero. With [`AheadBehind::in_sync`] a label shows when both are zero;
/// with [`AheadBehind::gone`] a warning shows instead of counts when the upstream is gone.
#[derive(Debug, IntoElement)]
pub struct AheadBehind {
    ahead: u32,
    behind: u32,
    style: SyncStyle,
    in_sync: Option<SharedString>,
    gone: Option<SharedString>,
}

impl AheadBehind {
    pub fn new(ahead: u32, behind: u32) -> Self {
        Self {
            ahead,
            behind,
            style: SyncStyle::default(),
            in_sync: None,
            gone: None,
        }
    }

    pub fn style(mut self, style: SyncStyle) -> Self {
        self.style = style;
        self
    }

    /// Shorthand for [`SyncStyle::Tinted`].
    pub fn tinted(self) -> Self {
        self.style(SyncStyle::Tinted)
    }

    /// What shows when the branch is level with its upstream ("In sync"), on a `success`
    /// tint; nothing by default.
    pub fn in_sync(mut self, label: impl Into<SharedString>) -> Self {
        self.in_sync = Some(label.into());
        self
    }

    /// The upstream is gone: `label` in `warning` instead of the counts.
    pub fn gone(mut self, label: impl Into<SharedString>) -> Self {
        self.gone = Some(label.into());
        self
    }
}

impl RenderOnce for AheadBehind {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (warning, success, radius) = (theme.warning, theme.success, theme.radius);
        let row = h_flex().flex_none().items_center().gap_1();
        if let Some(gone) = self.gone {
            return row
                .child(div().text_xs().text_color(warning).child(gone))
                .into_any_element();
        }
        if self.ahead == 0 && self.behind == 0 {
            return row
                .when_some(self.in_sync, |this, label| {
                    this.child(
                        div()
                            .px_1p5()
                            .py_0p5()
                            .rounded(radius)
                            .bg(Tint::Selected.of(success))
                            .text_color(success)
                            .text_xs()
                            .font_medium()
                            .child(label),
                    )
                })
                .into_any_element();
        }
        row.when(self.ahead > 0, |this| {
            this.child(SyncChip::ahead(self.ahead).style(self.style))
        })
        .when(self.behind > 0, |this| {
            this.child(SyncChip::behind(self.behind).style(self.style))
        })
        .into_any_element()
    }
}

/// How many of `blocks` blocks show additions and how many deletions, the rest neutral.
/// Any change gets at least one block of its kind; a whole bar always has `blocks` blocks.
pub fn diff_blocks(additions: usize, deletions: usize, blocks: usize) -> (usize, usize) {
    let total = additions + deletions;
    if total == 0 || blocks == 0 {
        return (0, 0);
    }
    let scale = |count: usize| {
        if count == 0 {
            0
        } else {
            ((count * blocks + total / 2) / total).max(1)
        }
    };
    let (mut added, mut deleted) = (scale(additions), scale(deletions));
    while added + deleted > blocks {
        if deleted >= added {
            deleted -= 1;
        } else {
            added -= 1;
        }
    }
    (added, deleted)
}

/// `+n −m`, in the file status colors (or muted) and optionally with a small bar of
/// [`DIFF_BLOCKS`] blocks showing the share of each.
#[derive(Debug, IntoElement)]
pub struct DiffStat {
    additions: usize,
    deletions: usize,
    bar: bool,
    muted: bool,
}

impl DiffStat {
    pub fn new(additions: usize, deletions: usize) -> Self {
        Self {
            additions,
            deletions,
            bar: false,
            muted: false,
        }
    }

    /// Adds the bar after the counts.
    pub fn bar(mut self, bar: bool) -> Self {
        self.bar = bar;
        self
    }

    /// The counts in the muted color, as in a diff's file header.
    pub fn muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }
}

impl RenderOnce for DiffStat {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = TenonColors::get(cx);
        let theme = cx.theme();
        let (added_color, deleted_color) = if self.muted {
            (theme.muted_foreground, theme.muted_foreground)
        } else {
            (colors.added, colors.deleted)
        };
        let (added, deleted) = diff_blocks(self.additions, self.deletions, DIFF_BLOCKS);
        let neutral = theme.border;
        let block = |color: Hsla| div().flex_none().size(DIFF_BLOCK).rounded_xs().bg(color);
        h_flex()
            .flex_none()
            .items_center()
            .gap_1()
            .text_xs()
            .child(
                div()
                    .text_color(added_color)
                    .child(format!("+{}", self.additions)),
            )
            .child(
                div()
                    .text_color(deleted_color)
                    .child(format!("\u{2212}{}", self.deletions)),
            )
            .when(self.bar, |this| {
                this.child(
                    h_flex()
                        .flex_none()
                        .gap_0p5()
                        .children((0..DIFF_BLOCKS).map(|ix| {
                            block(if ix < added {
                                colors.added
                            } else if ix < added + deleted {
                                colors.deleted
                            } else {
                                neutral
                            })
                        })),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::diff_blocks;

    #[test]
    fn blocks_share_the_bar() {
        assert_eq!(diff_blocks(0, 0, 5), (0, 0));
        assert_eq!(diff_blocks(10, 0, 5), (5, 0));
        assert_eq!(diff_blocks(0, 3, 5), (0, 5));
        assert_eq!(diff_blocks(5, 5, 5), (3, 2));
        // A small side still gets a block.
        assert_eq!(diff_blocks(1000, 1, 5), (4, 1));
        assert_eq!(diff_blocks(3, 1, 5), (4, 1));
        for (a, d) in [(7, 2), (1, 1), (40, 60), (0, 1)] {
            let (x, y) = diff_blocks(a, d, 5);
            assert!(x + y <= 5);
        }
    }
}

//! Code and diff presentation: the pieces around and inside the editor gpui-kit draws.
//!
//! - Diffs: [`FileHeader`] (path, rename, status, [`DiffStats`], actions, pinned with
//!   [`sticky_header`]), [`HunkHeader`] ([`HunkRange`], stage/unstage/discard),
//!   [`LineGutter`] (numbers, staging checkbox, sign), [`CodeLine`] (a line with syntax
//!   colors and changed words), [`NoNewlineMarker`], [`FoldRow`].
//! - Colors: [`DiffColors`] and [`LineTint`] for added, removed, modified and conflicting
//!   lines and their words; [`changed_span`] and [`line_highlights`] for word highlights.
//! - Conflicts: [`ConflictBar`] (one part of a conflict with markers), [`ConflictHeader`]
//!   (a conflicted file's bar); the merge editor's [`MergeColumns`], [`MergeRow`],
//!   [`HunkActions`], [`MergeColors`] and [`MergeTint`].
//! - Blame: [`BlameCell`], [`blame_runs`], [`BlameAge`].
//! - In place of a diff: [`BinaryFilePlaceholder`], [`LargeFileNotice`]; around previews:
//!   [`CodeFrame`], [`BeforeAfter`].
//!
//! Sizes and the code font's metrics are in [`tokens`] ([`tokens::CodeMetrics`]).

mod blame;
mod change_nav;
mod colors;
mod conflict;
mod file_header;
mod frame;
mod highlight;
mod hunk_header;
mod line;
mod merge;
mod notice;
mod stage_group;
pub mod tokens;

pub use blame::{BlameAge, BlameCell, BlameLine, blame_line_background, blame_runs};
pub use change_nav::ChangeNav;
pub use colors::{DiffColors, LineTint};
pub use conflict::{ConflictBar, ConflictHeader, ConflictPart, ConflictProgress};
pub use file_header::{
    DiffStats, FileHeader, StickyHeader, header_label, path_parts, stat_texts, sticky_header,
};
pub use frame::{BeforeAfter, CodeFrame};
pub use highlight::{changed_span, line_highlights};
pub use hunk_header::{HunkHeader, HunkRange};
pub use line::{CodeLine, FoldRow, GutterNumbers, LineGutter, NoNewlineMarker};
pub use merge::{
    HunkActions, MergeColors, MergeColumns, MergeRow, MergeSide, MergeTint, hunk_action_order,
};
pub use notice::{BinaryFilePlaceholder, LargeFileNotice};
pub use stage_group::StageGroup;
pub use tokens::{CodeMetrics, digits};

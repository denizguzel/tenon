//! Git's own visuals: ref badges (HEAD, branches, remotes, tags, stashes, local-only),
//! avatars, commit rows, ahead/behind counts, diff stats, short hashes, branch pills,
//! dates and the commit graph's cell.
//!
//! - [`RefBadge`], [`RefBadges`] (at most N, then [`MoreRefs`]) and [`BranchPill`] (a ref
//!   in a form), from plain [`RefLabel`]s.
//! - [`Avatar`]: a resolved picture or initials on a color picked from the email, with
//!   [`Avatar::on_shuffle`] for generated pictures. Downloading stays in the app.
//! - [`GraphCell`]: one row of the commit graph painted from [`GraphLanes`]; the layout is
//!   the app's. [`GraphMetrics`] gives the column's width for headers.
//! - [`CommitRow`], [`UncommittedRow`] and [`CommitRowSkeleton`]: History's rows;
//!   [`CommitLine`]: a commit without a graph, in one or two lines (file history);
//!   [`CommitCard`]: the hover card's content.
//! - [`AuthorLine`] (list, card and details sizes), [`AuthorChip`] and [`AuthorStrip`]
//!   (the most active authors, as many as fit).
//! - [`SyncChip`] and [`AheadBehind`], [`DiffStat`], [`ShortSha`].
//! - [`DateText`]: dates worded by the app's [`DateFormatter`]; the calendar is here.
//! - [`FilterBar`] and [`FilterChip`]: History's filters.
//!
//! Colors come from [`crate::theme::TenonColors`] (badges, lanes, file status) and the
//! theme. Text comes from the caller.

mod author;
mod avatar;
mod card;
mod commit_row;
mod counts;
mod date;
mod filter_bar;
mod graph;
mod ref_badge;
mod sha;

pub use author::{
    AuthorChip, AuthorLine, AuthorSize, AuthorStrip, CHIP_NAME_MAX_WIDTH, STRIP_MAX, StripAuthor,
    fitting, settle,
};
pub use avatar::{Avatar, AvatarSize, avatar_color_index, initials};
pub use card::{CARD_MAX_REFS, CommitCard};
pub use commit_row::{
    CommitLine, CommitRow, CommitRowSize, CommitRowSkeleton, RowAuthor, RowMatches, UncommittedRow,
    row_fill,
};
pub use counts::{
    AheadBehind, DIFF_BLOCK, DIFF_BLOCKS, DiffStat, SyncChip, SyncDirection, SyncStyle, diff_blocks,
};
pub use date::{
    Age, ClockStyle, DateForm, DateFormatter, DateMode, DateStyle, DateText, Moment, ShortForm,
    age, civil_from_days, english_formatter,
};
pub use filter_bar::{FilterBar, FilterChip};
pub use graph::{
    GRAPH_PADDING, GraphAnchor, GraphCell, GraphLanes, GraphMetrics, GraphNode, GraphSegment,
    LANE_PITCH,
};
pub use ref_badge::{
    BranchPill, MoreRefs, ROW_MAX_REFS, RefBadge, RefBadgeSize, RefBadges, RefKind, RefLabel,
    split_refs,
};
pub use sha::{LONG_SHA, SHORT_SHA, ShortSha, marked, short_sha};

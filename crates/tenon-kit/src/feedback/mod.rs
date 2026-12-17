//! Feedback: telling the user what is going on.
//!
//! - [`Banner`]: a full-width strip (info, success, warning, error) with actions; in a
//!   pane, or as a dialog's bottom strip (a pending restart).
//! - [`StatusCard`]: a hero line (icon tile, title, summary, switch) over a strip of stats.
//! - [`EmptyState`]: icon, title, description and an optional action, for views with
//!   nothing to show.
//! - [`Callout`]: an inline note inside content.
//! - [`StatusSentence`]: what happened as one plain sentence with a round mark, an optional
//!   link and a muted line (the "What was sent" outcome).
//! - [`Dimmed`]: content that is switched off.
//! - [`Notice`]: a boxed note with a title, a body and actions.
//! - [`Toast`], [`ToastBody`] and [`ToastStack`]: what a notification draws (the card, its inside
//!   without a card for a frame that has its own, and the layered deck).
//! - [`FailureView`]: a readable git failure with its command, output and retry.
//! - [`Spinner`], [`ProgressBar`], [`ProgressRing`], [`SkeletonRows`], [`InlineLoading`]:
//!   loading and progress; [`TaskProgress`] is a running task's row.
//! - [`StepList`]: steps with state, timing and rating (Measure performance).
//!
//! Actions are [`crate::controls::ActionButton`]s (small); links are
//! [`crate::controls::Link`]s.

mod banner;
mod callout;
mod dimmed;
mod empty_state;
mod failure;
mod loading;
mod notice;
mod sentence;
mod status_card;
mod steps;
mod task;
mod toast;

pub use banner::{Banner, BannerPlacement};
pub use callout::Callout;
pub use dimmed::Dimmed;
pub use empty_state::EmptyState;
pub use failure::FailureView;
pub use loading::{
    InlineLoading, LoadingSize, ProgressBar, ProgressRing, SkeletonRows, Spinner, clamp_fraction,
    percent, skeleton_width,
};
pub use notice::Notice;
pub use sentence::StatusSentence;
pub use status_card::StatusCard;
pub use steps::{Step, StepList, StepState};
pub use task::TaskProgress;
pub use toast::{
    ENTER_DURATION, EXIT_DURATION, FRONT_MESSAGE_LINES, MAX_PEEKING, Toast, ToastBody, ToastStack,
    layers,
};

use gpui_kit::Hsla;
use gpui_kit::component::Theme;

use crate::foundations::{Tint, Tone};
use crate::icons::Ph;

/// What a message is about; picks its [`Tone`] (and so its color) and its default icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Neutral news, in the accent ([`Tone::Accent`]).
    Info,
    Success,
    Warning,
    Danger,
}

impl Kind {
    /// The tone the kind is drawn in.
    pub fn tone(self) -> Tone {
        match self {
            Kind::Info => Tone::Accent,
            Kind::Success => Tone::Success,
            Kind::Warning => Tone::Warning,
            Kind::Danger => Tone::Danger,
        }
    }

    /// The kind's solid color (icon, outline).
    pub fn color(self, theme: &Theme) -> Hsla {
        self.tone().color(theme)
    }

    /// The fill of banners and callouts: [`Tint::Subtle`] of the color.
    pub fn tint(self, theme: &Theme) -> Hsla {
        Tint::Subtle.of(self.color(theme))
    }

    /// The hairline of boxed notes: [`Tint::Border`] of the color.
    pub fn outline(self, theme: &Theme) -> Hsla {
        Tint::Border.of(self.color(theme))
    }

    /// The icon shown when the caller names none.
    pub fn icon(self) -> Ph {
        match self {
            Kind::Info => Ph::Info,
            Kind::Success => Ph::CheckCircle,
            Kind::Warning => Ph::Warning,
            Kind::Danger => Ph::XCircle,
        }
    }
}

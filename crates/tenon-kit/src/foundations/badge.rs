//! `Badge`: a short label on a tint, optionally with an icon.

use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, Theme, h_flex};
use gpui_kit::{
    App, Hsla, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};

use super::tokens::{Tint, height, icon};
use crate::icons::Ph;
use crate::theme::TenonColors;

/// The meaning a badge or tile carries, which picks its color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tone {
    /// Plain text on the neutral well ([`crate::theme::TenonColors::well`]).
    #[default]
    Neutral,
    /// The accent (`ring`) on its tint: the current, the chosen.
    Accent,
    Success,
    Warning,
    Danger,
    /// Muted text on the neutral well: quiet metadata.
    Muted,
}

impl Tone {
    /// Every tone, for the gallery.
    pub const ALL: [Tone; 6] = [
        Tone::Neutral,
        Tone::Accent,
        Tone::Success,
        Tone::Warning,
        Tone::Danger,
        Tone::Muted,
    ];

    /// The color of the text and icon.
    pub fn color(self, theme: &Theme) -> Hsla {
        match self {
            Tone::Neutral => theme.foreground,
            Tone::Accent => theme.ring,
            Tone::Success => theme.success,
            Tone::Warning => theme.warning,
            Tone::Danger => theme.danger,
            Tone::Muted => theme.muted_foreground,
        }
    }

    /// The fill behind it: a tint of the color, or the neutral well for the quiet tones
    /// ([`TenonColors::well`], which shows in popovers too).
    pub fn fill(self, theme: &Theme) -> Hsla {
        match self {
            Tone::Neutral | Tone::Muted => TenonColors::of(theme).well,
            tone => Tint::Selected.of(tone.color(theme)),
        }
    }
}

/// A badge's size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BadgeSize {
    /// Shorter and tighter, for dense rows.
    Small,
    /// The standard badge ([`height::BADGE`]).
    #[default]
    Medium,
}

/// A pill with a short label: a state ("Found"), a kind, a place ("Windows"), a value that
/// cannot change ("Always"). The one badge of the kit; [`super::CountPill`] is for numbers.
#[derive(Debug, IntoElement)]
pub struct Badge {
    label: SharedString,
    tone: Tone,
    icon: Option<Ph>,
    size: BadgeSize,
    truncate: bool,
}

impl Badge {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            tone: Tone::default(),
            icon: None,
            size: BadgeSize::default(),
            truncate: false,
        }
    }

    /// The color: [`Tone::Neutral`] by default.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// An icon before the label.
    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn size(mut self, size: BadgeSize) -> Self {
        self.size = size;
        self
    }

    /// Shrinks inside a bounded width and cuts the label with an ellipsis (a long branch
    /// name), instead of keeping its natural width and clipping.
    pub fn truncate(mut self, truncate: bool) -> Self {
        self.truncate = truncate;
        self
    }

    /// Shorthand for [`BadgeSize::Small`].
    pub fn small(self) -> Self {
        self.size(BadgeSize::Small)
    }
}

impl RenderOnce for Badge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let truncate = self.truncate;
        h_flex()
            .when(!truncate, |this| this.flex_none())
            .when(truncate, |this| this.min_w_0().overflow_hidden())
            .items_center()
            .gap_1()
            .map(|this| match self.size {
                BadgeSize::Small => this.h(height::BADGE_SMALL).px_1p5(),
                BadgeSize::Medium => this.h(height::BADGE).px_2(),
            })
            .rounded_full()
            .bg(self.tone.fill(theme))
            .text_color(self.tone.color(theme))
            .text_xs()
            .font_semibold()
            .when_some(self.icon, |this, ph| {
                this.child(Icon::new(ph).size(icon::BADGE).flex_none())
            })
            .child(if truncate {
                div().min_w_0().truncate().child(self.label)
            } else {
                div().child(self.label)
            })
    }
}

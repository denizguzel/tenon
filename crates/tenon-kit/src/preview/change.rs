//! `ChangeRow`: one change in a data file, a lockfile or an archive.

use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex};
use gpui_kit::{
    AnyElement, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    SharedString, Styled as _, Window, div,
};

use super::{Transition, metrics};
use crate::foundations::tokens::{Tint, height};
use crate::theme::TenonColors;

/// What happened to the thing a row names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Removed,
    Changed,
    /// A newer version of a package.
    Upgraded,
    /// An older version of a package.
    Downgraded,
}

impl ChangeKind {
    /// The mark at the row's start; the mark, not the color, says what happened.
    pub fn mark(self) -> &'static str {
        match self {
            ChangeKind::Added => "+",
            ChangeKind::Removed => "−",
            ChangeKind::Changed => "~",
            ChangeKind::Upgraded => "↑",
            ChangeKind::Downgraded => "↓",
        }
    }

    fn color(self, colors: &TenonColors) -> gpui_kit::Hsla {
        match self {
            ChangeKind::Added | ChangeKind::Upgraded => colors.added,
            ChangeKind::Removed => colors.deleted,
            ChangeKind::Changed | ChangeKind::Downgraded => colors.modified,
        }
    }
}

/// A change: a mark, the path or package name in the code font, the old value struck out and
/// the new one after an arrow, and badges (a direct dependency, a major upgrade). Rows are
/// `height::COMMIT_ROW` high for a virtualized list, so long values are cut short.
#[derive(IntoElement)]
pub struct ChangeRow {
    id: ElementId,
    kind: ChangeKind,
    label: Option<SharedString>,
    old: Option<SharedString>,
    new: Option<SharedString>,
    badges: Vec<AnyElement>,
}

impl ChangeRow {
    pub fn new(id: impl Into<ElementId>, kind: ChangeKind) -> Self {
        Self {
            id: id.into(),
            kind,
            label: None,
            old: None,
            new: None,
            badges: Vec::new(),
        }
    }

    /// The path or package; leave it out for the whole document (give the app's own name
    /// for it instead, such as "(root)").
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn old(mut self, old: impl Into<SharedString>) -> Self {
        self.old = Some(old.into());
        self
    }

    pub fn new_value(mut self, new: impl Into<SharedString>) -> Self {
        self.new = Some(new.into());
        self
    }

    /// A `Badge` after the values.
    pub fn badge(mut self, badge: impl IntoElement) -> Self {
        self.badges.push(badge.into_any_element());
        self
    }
}

impl RenderOnce for ChangeRow {
    fn render(self, _: &mut Window, cx: &mut gpui_kit::App) -> impl IntoElement {
        let theme = cx.theme();
        let color = self.kind.color(&TenonColors::get(cx));
        h_flex()
            .id(self.id)
            .w_full()
            .h(height::COMMIT_ROW)
            .px_4()
            .gap_3()
            .border_b_1()
            .border_color(Tint::Surface.of(theme.border))
            .font_family(theme.mono_font_family.clone())
            .text_xs()
            .child(
                div()
                    .flex_none()
                    .min_w_5()
                    .h_4()
                    .px_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(theme.radius)
                    .bg(Tint::Selected.of(color))
                    .text_color(color)
                    .font_semibold()
                    .child(self.kind.mark()),
            )
            .children(self.label.map(|label| {
                div()
                    .flex_none()
                    .max_w(metrics::CHANGE_LABEL)
                    .truncate()
                    .text_color(theme.foreground)
                    .child(label)
            }))
            .child(
                div().min_w_0().child(
                    Transition::new(self.old, self.new)
                        .colored(true)
                        .single_line(true),
                ),
            )
            .children(self.badges)
    }
}

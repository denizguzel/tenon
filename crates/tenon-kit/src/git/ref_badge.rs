//! `RefBadge`, `RefBadges` and `BranchPill`: refs as pills (`docs/DESIGN.md`, section 5).

use std::rc::Rc;

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, Div, ElementId, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, Rems, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, Window, div, prelude::FluentBuilder as _,
};

use crate::foundations::Tint;
use crate::foundations::tokens::{height, icon, width};
use crate::icons::Ph;
use crate::theme::TenonColors;

/// How many badges a commit row shows before a `+N` badge.
pub const ROW_MAX_REFS: usize = 3;

/// What a ref is, which picks its icon and color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RefKind {
    /// The checked-out branch, or `HEAD` itself when detached: the one filled badge.
    Head,
    Branch,
    /// A remote-tracking branch without a local branch on the same commit.
    Remote,
    Tag,
    Stash,
    /// A commit by its id, in a form (merge this commit).
    Commit,
}

impl RefKind {
    /// Every kind, in display order.
    pub const ALL: [RefKind; 6] = [
        RefKind::Head,
        RefKind::Branch,
        RefKind::Remote,
        RefKind::Tag,
        RefKind::Stash,
        RefKind::Commit,
    ];

    /// The icon before the name.
    pub fn icon(self) -> Ph {
        match self {
            RefKind::Head => Ph::Check,
            RefKind::Branch => Ph::GitBranch,
            RefKind::Remote => Ph::Cloud,
            RefKind::Tag => Ph::Tag,
            RefKind::Stash => Ph::Archive,
            RefKind::Commit => Ph::GitCommit,
        }
    }

    /// Whether a double click can check it out (HEAD is checked out already, a stash is
    /// not something to check out).
    pub fn can_check_out(self) -> bool {
        matches!(self, RefKind::Branch | RefKind::Remote | RefKind::Tag)
    }
}

/// One ref as plain data: what a commit row and the details show for each of its refs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefLabel {
    pub kind: RefKind,
    /// Short name: `main`, `origin/main`, `v1.0`, `stash@{0}`; `HEAD` when detached.
    pub name: SharedString,
    /// The remote-tracking branch on the same commit as this local branch, merged into its
    /// badge (a second, cloud icon).
    pub in_sync_remote: Option<SharedString>,
    /// A branch or tag no remote has: faded, with a crossed-out cloud.
    pub local_only: bool,
}

impl RefLabel {
    pub fn new(kind: RefKind, name: impl Into<SharedString>) -> Self {
        Self {
            kind,
            name: name.into(),
            in_sync_remote: None,
            local_only: false,
        }
    }

    pub fn in_sync_remote(mut self, remote: impl Into<SharedString>) -> Self {
        self.in_sync_remote = Some(remote.into());
        self
    }

    pub fn local_only(mut self, local_only: bool) -> Self {
        self.local_only = local_only;
        self
    }
}

/// A ref badge's size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RefBadgeSize {
    /// In rows, cards and the details ([`height::BADGE`], `text_xs`).
    #[default]
    Small,
    /// In forms ([`height::CONTROL_SMALL`], `text_sm`): see [`BranchPill`].
    Medium,
}

/// The label, fill and border of a badge of `kind`.
fn badge_colors(kind: RefKind, colors: &TenonColors, cx: &App) -> (Hsla, Hsla, Hsla) {
    let theme = cx.theme();
    match kind {
        RefKind::Head => (
            theme.primary_foreground,
            colors.head_badge,
            colors.head_badge,
        ),
        RefKind::Branch | RefKind::Remote => colors.badge(colors.branch_badge),
        RefKind::Tag => colors.badge(colors.tag_badge),
        RefKind::Stash => colors.badge(colors.stash_badge),
        RefKind::Commit => (theme.foreground, TenonColors::of(theme).well, theme.border),
    }
}

/// The pill every badge is drawn on.
fn frame(size: RefBadgeSize, (text, fill, border): (Hsla, Hsla, Hsla)) -> Div {
    h_flex()
        .flex_none()
        .items_center()
        .gap_1()
        .rounded_full()
        .border_1()
        .border_color(border)
        .bg(fill)
        .text_color(text)
        .font_semibold()
        .map(|this| match size {
            RefBadgeSize::Small => this.h(height::BADGE).px_2().text_xs(),
            RefBadgeSize::Medium => this.h(height::CONTROL_SMALL).px_2p5().text_sm(),
        })
}

type RefClick = Rc<dyn Fn(&RefLabel, &mut Window, &mut App)>;

/// One ref as a pill: HEAD filled (`head_badge`), branches and remote branches in
/// `branch_badge`, tags in `tag_badge`, stashes in `stash_badge`, each on a tint of its
/// color ([`TenonColors::badge`]). A local branch merged with its in-sync remote gets a
/// second, cloud icon; a ref no remote has is faded with a crossed-out cloud. The name is
/// cut with an ellipsis past [`width::REF_NAME_MAX`].
#[derive(IntoElement)]
pub struct RefBadge {
    id: ElementId,
    label: RefLabel,
    size: RefBadgeSize,
    max_width: Rems,
    tooltip: Option<SharedString>,
    on_double_click: Option<RefClick>,
}

impl RefBadge {
    pub fn new(id: impl Into<ElementId>, label: RefLabel) -> Self {
        Self {
            id: id.into(),
            label,
            size: RefBadgeSize::default(),
            max_width: width::REF_NAME_MAX,
            tooltip: None,
            on_double_click: None,
        }
    }

    pub fn size(mut self, size: RefBadgeSize) -> Self {
        self.size = size;
        self
    }

    /// Shorthand for [`RefBadgeSize::Medium`].
    pub fn medium(self) -> Self {
        self.size(RefBadgeSize::Medium)
    }

    /// The widest the name grows before it is cut.
    pub fn max_width(mut self, max_width: Rems) -> Self {
        self.max_width = max_width;
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    /// What a double click does (check the ref out); only for kinds that
    /// [`RefKind::can_check_out`]. The first click still reaches the row under it.
    pub fn on_double_click(
        mut self,
        handler: impl Fn(&RefLabel, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_double_click = Some(Rc::new(handler));
        self
    }

    fn handler(mut self, handler: Option<RefClick>) -> Self {
        self.on_double_click = handler;
        self
    }
}

impl RenderOnce for RefBadge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = TenonColors::get(cx);
        let label = self.label;
        let icon_size = match self.size {
            RefBadgeSize::Small => icon::BADGE,
            RefBadgeSize::Medium => icon::SMALL,
        };
        let handler = self.on_double_click.filter(|_| label.kind.can_check_out());
        let name = label.name.clone();
        frame(self.size, badge_colors(label.kind, &colors, cx))
            .id(self.id)
            .child(Icon::new(label.kind.icon()).size(icon_size))
            .when(label.in_sync_remote.is_some(), |this| {
                this.child(Icon::new(Ph::Cloud).size(icon_size))
            })
            .when(label.local_only, |this| {
                this.opacity(Tint::Faded.alpha())
                    .child(Icon::new(Ph::CloudSlash).size(icon_size))
            })
            .child(
                div()
                    .min_w_0()
                    .max_w(self.max_width)
                    .truncate()
                    .child(name.clone()),
            )
            .when_some(self.tooltip, |this, tooltip| {
                this.tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
            })
            .when_some(handler, |this, handler| {
                this.role(Role::Button).aria_label(name).on_click(
                    move |event: &ClickEvent, window, cx| {
                        if event.click_count() == 2 {
                            cx.stop_propagation();
                            handler(&label, window, cx);
                        }
                    },
                )
            })
            // Last, since the driver feature changes the element's type.
            .test_support()
    }
}

/// A neutral `+N` pill after the badges that did not fit.
#[derive(IntoElement)]
pub struct MoreRefs {
    label: SharedString,
}

impl MoreRefs {
    /// `label` is the whole text, such as `+2`.
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
        }
    }
}

impl RenderOnce for MoreRefs {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        frame(
            RefBadgeSize::Small,
            (
                theme.muted_foreground,
                gpui_kit::transparent_black(),
                theme.border,
            ),
        )
        .child(self.label)
    }
}

/// How many of `count` badges to show with at most `max`, and how many go into `+N`.
pub fn split_refs(count: usize, max: usize) -> (usize, usize) {
    let shown = count.min(max);
    (shown, count - shown)
}

/// A commit's refs in a line: at most [`RefBadges::max`] (all by default), then a `+N`
/// pill. Wrapped onto more lines in the details and cards, kept on one in rows.
#[derive(IntoElement)]
pub struct RefBadges {
    id: ElementId,
    labels: Vec<RefLabel>,
    max: usize,
    wrap: bool,
    more_label: Option<Rc<dyn Fn(usize) -> SharedString>>,
    on_double_click: Option<RefClick>,
}

impl RefBadges {
    /// `id` keeps the badges' ids apart (the commit, plus where they are).
    pub fn new(id: impl Into<ElementId>, labels: impl IntoIterator<Item = RefLabel>) -> Self {
        Self {
            id: id.into(),
            labels: labels.into_iter().collect(),
            max: usize::MAX,
            wrap: false,
            more_label: None,
            on_double_click: None,
        }
    }

    /// The most badges shown; the rest become `+N` ([`ROW_MAX_REFS`] in rows).
    pub fn max(mut self, max: usize) -> Self {
        self.max = max;
        self
    }

    /// Wraps onto more lines instead of running past the end.
    pub fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }

    /// The `+N` text for `N` hidden refs; `+N` by default.
    pub fn more_label(mut self, label: impl Fn(usize) -> SharedString + 'static) -> Self {
        self.more_label = Some(Rc::new(label));
        self
    }

    /// What a double click on a branch, remote branch or tag does.
    pub fn on_double_click(
        mut self,
        handler: impl Fn(&RefLabel, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_double_click = Some(Rc::new(handler));
        self
    }

    pub fn is_empty(&self) -> bool {
        self.labels.is_empty()
    }
}

impl RenderOnce for RefBadges {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (shown, more) = split_refs(self.labels.len(), self.max);
        let id = self.id;
        let handler = self.on_double_click;
        let badges: Vec<AnyElement> = self
            .labels
            .into_iter()
            .take(shown)
            .enumerate()
            .map(|(ix, label)| {
                RefBadge::new(ElementId::from((id.clone(), ix.to_string())), label)
                    .handler(handler.clone())
                    .into_any_element()
            })
            .collect();
        let more = (more > 0).then(|| {
            let text = match &self.more_label {
                Some(label) => label(more),
                None => format!("+{more}").into(),
            };
            MoreRefs::new(text)
        });
        h_flex()
            .gap_1()
            .min_w_0()
            .when(self.wrap, |this| this.flex_wrap())
            .when(!self.wrap, |this| this.flex_none().overflow_hidden())
            .children(badges)
            .children(more)
    }
}

/// A branch (or remote branch, tag, commit) named in a form: a ref badge of the form's
/// size. Not interactive.
#[derive(IntoElement)]
pub struct BranchPill {
    label: RefLabel,
    size: RefBadgeSize,
}

impl BranchPill {
    /// A local branch.
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self::of(RefLabel::new(RefKind::Branch, name))
    }

    /// Any ref.
    pub fn of(label: RefLabel) -> Self {
        Self {
            label,
            size: RefBadgeSize::Medium,
        }
    }

    pub fn kind(mut self, kind: RefKind) -> Self {
        self.label.kind = kind;
        self
    }

    pub fn size(mut self, size: RefBadgeSize) -> Self {
        self.size = size;
        self
    }

    /// Shorthand for [`RefBadgeSize::Small`], to sit in a line of text.
    pub fn small(self) -> Self {
        self.size(RefBadgeSize::Small)
    }
}

impl RenderOnce for BranchPill {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let id = SharedString::from(format!("branch-pill-{}", self.label.name));
        RefBadge::new(id, self.label).size(self.size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refs_past_the_most_go_into_more() {
        assert_eq!(split_refs(2, 3), (2, 0));
        assert_eq!(split_refs(3, 3), (3, 0));
        assert_eq!(split_refs(5, 3), (3, 2));
        assert_eq!(split_refs(5, usize::MAX), (5, 0));
        assert_eq!(split_refs(0, 0), (0, 0));
    }

    #[test]
    fn only_branches_remotes_and_tags_check_out() {
        let checkable: Vec<RefKind> = RefKind::ALL
            .into_iter()
            .filter(|kind| kind.can_check_out())
            .collect();
        assert_eq!(checkable, [RefKind::Branch, RefKind::Remote, RefKind::Tag]);
    }
}

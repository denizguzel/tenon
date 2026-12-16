//! The `@@` line above a hunk, with its function context and the hunk's actions.

use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, Window, div, prelude::FluentBuilder as _,
};

use super::colors::DiffColors;
use crate::controls::{ActionButton, ButtonKind};
use crate::foundations::tokens::{height, stroke};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A hunk header's numbers and the function context git wrote after them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HunkRange {
    pub old_start: usize,
    pub old_len: usize,
    pub new_start: usize,
    pub new_len: usize,
    /// The text after the closing `@@` (the enclosing function), trimmed; may be empty.
    pub context: String,
}

impl HunkRange {
    /// Reads `@@ -12,7 +12,9 @@ fn main()`; a missing length is 1, as git leaves it out.
    pub fn parse(line: &str) -> Option<Self> {
        let rest = line.strip_prefix("@@ -")?;
        let (ranges, context) = rest.split_once(" @@")?;
        let (old, new) = ranges.split_once(" +")?;
        let range = |text: &str| -> Option<(usize, usize)> {
            match text.split_once(',') {
                Some((start, len)) => Some((start.parse().ok()?, len.parse().ok()?)),
                None => Some((text.parse().ok()?, 1)),
            }
        };
        let (old_start, old_len) = range(old)?;
        let (new_start, new_len) = range(new)?;
        Some(Self {
            old_start,
            old_len,
            new_start,
            new_len,
            context: context.trim().to_owned(),
        })
    }

    /// The `@@ -a,b +c,d @@` part alone.
    pub fn label(&self) -> String {
        format!(
            "@@ -{},{} +{},{} @@",
            self.old_start, self.old_len, self.new_start, self.new_len
        )
    }
}

/// The bar above a hunk: the `@@ -a,b +c,d @@` range in mono, the function context after
/// it, and the hunk's actions at the end (Stage, Discard; Unstage when staged).
///
/// `h_6`, `text_xs`, on the hunk header tint ([`DiffColors::hunk_header_background`]). A
/// hunk the cursor is in is `selected`: an accent bar along its left edge. The actions can
/// wait for the pointer ([`HunkHeader::actions_on_hover`]).
#[derive(IntoElement)]
pub struct HunkHeader {
    id: ElementId,
    range: SharedString,
    context: Option<SharedString>,
    selected: bool,
    on_hover_only: bool,
    disabled: bool,
    buttons: Vec<(&'static str, SharedString, ButtonKind, ClickHandler)>,
    actions: Vec<AnyElement>,
}

impl HunkHeader {
    /// `header` is git's whole `@@` line; the function context after it is split off.
    pub fn new(id: impl Into<ElementId>, header: impl Into<SharedString>) -> Self {
        let header: SharedString = header.into();
        let (range, context) = match HunkRange::parse(&header) {
            Some(parsed) => {
                let context = (!parsed.context.is_empty()).then(|| parsed.context.clone().into());
                (parsed.label().into(), context)
            }
            None => (header, None),
        };
        Self {
            id: id.into(),
            range,
            context,
            selected: false,
            on_hover_only: false,
            disabled: false,
            buttons: Vec::new(),
            actions: Vec::new(),
        }
    }

    /// Replaces the function context.
    pub fn context(mut self, context: impl Into<SharedString>) -> Self {
        self.context = Some(context.into());
        self
    }

    /// The line cursor is in this hunk.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Shows the actions only while the pointer is over the header (or it is selected).
    pub fn actions_on_hover(mut self, on_hover_only: bool) -> Self {
        self.on_hover_only = on_hover_only;
        self
    }

    /// The actions are shown but cannot be used (a patch being applied).
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// A Stage button; `label` is its text ("Stage hunk").
    pub fn on_stage(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.buttons
            .push(("stage", label.into(), ButtonKind::Outline, Rc::new(handler)));
        self
    }

    /// An Unstage button, for a hunk of a staged diff.
    pub fn on_unstage(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.buttons.push((
            "unstage",
            label.into(),
            ButtonKind::Outline,
            Rc::new(handler),
        ));
        self
    }

    /// A Discard button; the caller confirms before throwing the hunk away.
    pub fn on_discard(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.buttons
            .push(("discard", label.into(), ButtonKind::Ghost, Rc::new(handler)));
        self
    }

    /// Any other element at the end, after the buttons.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }
}

impl RenderOnce for HunkHeader {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let colors = DiffColors::get(cx);
        let group = SharedString::from(format!("kit-hunk-{}", self.id));
        let label = match &self.context {
            Some(context) => format!("{} {context}", self.range),
            None => self.range.to_string(),
        };
        let id = self.id.clone();
        let disabled = self.disabled;
        let buttons = self
            .buttons
            .into_iter()
            .map(|(name, label, kind, handler)| {
                ActionButton::new((id.clone(), name), label)
                    .kind(kind)
                    .xsmall()
                    .disabled(disabled)
                    .on_click(move |event, window, cx| handler(event, window, cx))
            });
        let actions = h_flex()
            .flex_none()
            .gap_1()
            .children(buttons)
            .children(self.actions)
            .when(self.on_hover_only && !self.selected, |this| {
                this.invisible()
                    .group_hover(group.clone(), |style| style.visible())
            });
        h_flex()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .aria_label(label)
            .group(group.clone())
            .relative()
            .flex_none()
            .w_full()
            .h(height::ROW)
            .px_2()
            .gap_2()
            .bg(colors.hunk_header_background)
            .text_xs()
            .text_color(colors.hunk_header_foreground)
            .when(self.selected, |this| {
                this.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .h_full()
                        .w(stroke::MARKER)
                        .bg(theme.ring),
                )
            })
            .child(
                div()
                    .flex_none()
                    .font_family(theme.mono_font_family.clone())
                    .child(self.range),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_family(theme.mono_font_family.clone())
                    .children(self.context),
            )
            .child(actions)
    }
}

#[cfg(test)]
mod tests {
    use super::HunkRange;

    #[test]
    fn reads_hunk_headers() {
        let range = HunkRange::parse("@@ -12,7 +12,9 @@ fn render(&self)").expect("parses");
        assert_eq!(
            (
                range.old_start,
                range.old_len,
                range.new_start,
                range.new_len
            ),
            (12, 7, 12, 9)
        );
        assert_eq!(range.context, "fn render(&self)");
        assert_eq!(range.label(), "@@ -12,7 +12,9 @@");
    }

    #[test]
    fn single_lines_and_garbage() {
        let range = HunkRange::parse("@@ -1 +0,0 @@").expect("parses");
        assert_eq!((range.old_len, range.new_start, range.new_len), (1, 0, 0));
        assert!(range.context.is_empty());
        assert_eq!(HunkRange::parse("diff --git a/x b/x"), None);
        assert_eq!(HunkRange::parse("@@ -a,1 +1 @@"), None);
    }
}

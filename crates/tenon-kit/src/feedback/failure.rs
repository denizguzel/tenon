use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, Window, div, prelude::FluentBuilder as _,
};

use super::Kind;
use crate::controls::ActionButton;
use crate::dialog::CodeBlock;
use crate::foundations::tokens::icon;

type Handler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A readable git failure: what went wrong, why and what to try, then the command and its
/// output on code blocks, and a retry. Conflicts are a step to take rather than an error:
/// draw them as [`Kind::Warning`].
#[derive(IntoElement)]
pub struct FailureView {
    id: ElementId,
    kind: Kind,
    title: SharedString,
    summary: Option<SharedString>,
    hint: Option<SharedString>,
    command: Option<(SharedString, SharedString)>,
    output: Option<(SharedString, Vec<SharedString>)>,
    copy: Option<SharedString>,
    actions: Vec<AnyElement>,
    retry: Option<(SharedString, Handler)>,
}

impl FailureView {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            kind: Kind::Danger,
            title: title.into(),
            summary: None,
            hint: None,
            command: None,
            output: None,
            copy: None,
            actions: Vec::new(),
            retry: None,
        }
    }

    /// [`Kind::Danger`] by default.
    pub fn kind(mut self, kind: Kind) -> Self {
        self.kind = kind;
        self
    }

    /// Why it failed, in the user's words.
    pub fn summary(mut self, summary: impl Into<SharedString>) -> Self {
        self.summary = Some(summary.into());
        self
    }

    /// What to try, quieter than the summary.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// The command that ran, under a small `label`.
    pub fn command(
        mut self,
        label: impl Into<SharedString>,
        command: impl Into<SharedString>,
    ) -> Self {
        self.command = Some((label.into(), command.into()));
        self
    }

    /// What the command printed, one line each, under a small `label`.
    pub fn output<S: Into<SharedString>>(
        mut self,
        label: impl Into<SharedString>,
        lines: impl IntoIterator<Item = S>,
    ) -> Self {
        self.output = Some((label.into(), lines.into_iter().map(Into::into).collect()));
        self
    }

    /// Adds a Copy button to the code blocks; `name` is its label.
    pub fn copy(mut self, name: impl Into<SharedString>) -> Self {
        self.copy = Some(name.into());
        self
    }

    /// Adds another action next to Retry (open the settings, abort the merge).
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// Shows a primary Retry button reading `label`.
    pub fn on_retry(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.retry = Some((label.into(), Box::new(handler)));
        self
    }
}

impl RenderOnce for FailureView {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let id = self.id.clone();
        let block = |block: CodeBlock| match &self.copy {
            Some(name) => block.copy(name.clone()),
            None => block,
        };
        let command = self.command.map(|(label, command)| {
            block(
                CodeBlock::new((id.clone(), "command"))
                    .label(label)
                    .lines([command]),
            )
        });
        let output = self.output.map(|(label, lines)| {
            block(
                CodeBlock::new((id.clone(), "output"))
                    .label(label)
                    .lines(lines),
            )
        });
        let has_actions = self.retry.is_some() || !self.actions.is_empty();
        v_flex()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .aria_label(self.title.clone())
            .w_full()
            .gap_3()
            .child(
                h_flex()
                    .items_start()
                    .gap_2()
                    .child(
                        div().flex_none().pt_0p5().child(
                            Icon::new(self.kind.icon())
                                .size(icon::DEFAULT)
                                .text_color(self.kind.color(theme)),
                        ),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .text_sm()
                            .child(div().font_semibold().child(self.title))
                            .when_some(self.summary, |col, summary| col.child(summary))
                            .when_some(self.hint, |col, hint| {
                                col.child(div().text_color(theme.muted_foreground).child(hint))
                            }),
                    ),
            )
            .children(command)
            .children(output)
            .when(has_actions, |col| {
                col.child(
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .children(self.retry.map(|(label, handler)| {
                            ActionButton::primary((id.clone(), "retry"), label)
                                .small()
                                .on_click(move |event, window, cx| handler(event, window, cx))
                        }))
                        .children(self.actions),
                )
            })
    }
}

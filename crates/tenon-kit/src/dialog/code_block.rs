//! Lines of code on a tinted block.

use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _, h_flex, scroll::ScrollableElement as _, v_flex,
};
use gpui_kit::{
    App, ClipboardItem, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, SharedString, Styled as _, Window, div, prelude::FluentBuilder as _,
};

use crate::controls::IconButton;
use crate::foundations::tokens::height;
use crate::icons::Ph;
use crate::theme::TenonColors;

/// Lines of code (a command, a path, a log) on a tinted block that scrolls past
/// [`height::CODE_BLOCK_MAX`], under a small label if it has one ([`Self::label`]). With
/// [`Self::copy`] a button with that name puts the lines on the clipboard. The block's fill
/// is [`TenonColors::well`], so it shows in a dialog or a toast too.
#[derive(IntoElement)]
pub struct CodeBlock {
    id: ElementId,
    label: Option<SharedString>,
    lines: Vec<SharedString>,
    copy: Option<SharedString>,
    on_copy: Option<CopyHandler>,
}

type CopyHandler = Rc<dyn Fn(&mut Window, &mut App)>;

impl CodeBlock {
    /// A block without a label. `id` must be unique on the page (it names the scroll area
    /// and the Copy button).
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            label: None,
            lines: Vec::new(),
            copy: None,
            on_copy: None,
        }
    }

    /// A small label above the block ("Will run", "Output").
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Sets the lines, one element each.
    pub fn lines<S: Into<SharedString>>(mut self, lines: impl IntoIterator<Item = S>) -> Self {
        self.lines = lines.into_iter().map(Into::into).collect();
        self
    }

    /// Adds a Copy button; `name` is its tooltip and accessible label.
    pub fn copy(mut self, name: impl Into<SharedString>) -> Self {
        self.copy = Some(name.into());
        self
    }

    /// Called after the Copy button put the lines on the clipboard, so the app can say
    /// "Copied". No effect without [`Self::copy`].
    pub fn on_copy(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_copy = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for CodeBlock {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let on_copy = self.on_copy;
        let text = self
            .lines
            .iter()
            .map(|line| line.as_ref())
            .collect::<Vec<_>>()
            .join("\n");
        v_flex()
            .id(self.id.clone())
            .w_full()
            .gap_1()
            .when_some(self.label, |this, label| {
                this.child(
                    div()
                        .text_xs()
                        .font_medium()
                        .text_color(theme.muted_foreground)
                        .child(label),
                )
            })
            .child(
                h_flex()
                    .w_full()
                    .items_start()
                    .gap_1()
                    .pl_2()
                    .pr_1()
                    .py_1()
                    .min_h_7()
                    .rounded(theme.radius)
                    .bg(TenonColors::get(cx).well)
                    .child(
                        v_flex()
                            .id((self.id.clone(), "lines"))
                            .flex_1()
                            .min_w_0()
                            .max_h(height::CODE_BLOCK_MAX)
                            .overflow_y_scrollbar()
                            .py_0p5()
                            .text_xs()
                            .font_family(theme.mono_font_family.clone())
                            .children(self.lines.into_iter().map(|line| div().child(line))),
                    )
                    .when_some(self.copy, |block, name| {
                        block.child(
                            IconButton::new((self.id.clone(), "copy"), Ph::Copy, name).on_click(
                                move |_, window, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                                    if let Some(on_copy) = &on_copy {
                                        on_copy(window, cx);
                                    }
                                },
                            ),
                        )
                    }),
            )
    }
}

//! The page of a tab whose repository did not open: what happened in words, what can be
//! done, and git's own message behind "Show details".

use crate::ui::icons::Ph;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::{
    AnyElement, ClickEvent, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _, rems,
};
use tenon_model::{Error, ErrorKind};

use crate::i18n::fl;
use crate::text;

use super::Workspace;

/// The icon, title and body that tell what went wrong in `error`.
fn failure_text(error: &Error) -> (Ph, String, String) {
    match &error.kind {
        ErrorKind::PathNotFound { .. } => (
            Ph::FolderDashed,
            fl!("failure-missing-title"),
            fl!("failure-missing-body"),
        ),
        ErrorKind::NotARepository { .. } => (
            Ph::Folder,
            fl!("failure-not-repo-title"),
            fl!("failure-not-repo-body"),
        ),
        ErrorKind::BareRepository { .. } => (
            Ph::Folder,
            fl!("failure-bare-title"),
            fl!("failure-bare-body"),
        ),
        _ => (Ph::Warning, fl!("failure-title"), text::error(error)),
    }
}

/// The folder that did not open, in a pill.
fn failure_path(path: String, cx: &Context<Workspace>) -> impl IntoElement + use<> {
    let theme = cx.theme();
    h_flex()
        .max_w_full()
        .gap_1p5()
        .px_2()
        .py_1()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.muted.opacity(0.5))
        .child(
            Icon::new(Ph::Folder)
                .size_3p5()
                .text_color(theme.muted_foreground),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_xs()
                .font_family(theme.mono_font_family.clone())
                .child(path),
        )
}

impl Workspace {
    /// A tab whose repository did not open: what happened in words, what can be done,
    /// and git's own message behind "Show details".
    pub(super) fn render_failure(
        &self,
        key: u64,
        path: String,
        error: &Error,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let (icon, title, body) = failure_text(error);
        // Red only for a real failure; a missing folder or a plain folder is a state.
        let alarming = !matches!(
            error.kind,
            ErrorKind::PathNotFound { .. }
                | ErrorKind::NotARepository { .. }
                | ErrorKind::BareRepository { .. }
        );
        let detail = error.detail.trim().to_owned();
        let actions = self.failure_actions(key, &path, error, cx);

        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .px_8()
            .child(
                v_flex()
                    .w_full()
                    .max_w(rems(32.))
                    .items_center()
                    .gap_4()
                    .child(
                        div()
                            .size(rems(3.5))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(theme.radius_lg)
                            .bg(if alarming {
                                theme.danger.opacity(0.12)
                            } else {
                                theme.muted
                            })
                            .child(Icon::new(icon).size_7().text_color(if alarming {
                                theme.danger
                            } else {
                                theme.muted_foreground
                            })),
                    )
                    .child(
                        v_flex()
                            .items_center()
                            .gap_1p5()
                            .child(div().text_lg().font_semibold().child(title))
                            .child(
                                div()
                                    .text_sm()
                                    .text_center()
                                    .text_color(theme.muted_foreground)
                                    .child(body),
                            ),
                    )
                    .when(!path.is_empty(), |this| {
                        this.child(failure_path(path.clone(), cx))
                    })
                    .child(actions)
                    .when(!detail.is_empty(), |this| {
                        this.child(self.failure_details(key, detail, cx))
                    }),
            )
            .into_any_element()
    }

    /// The buttons of the failure page: the way out is the main action when the folder is
    /// gone, making it a repository when it is not one, and trying again otherwise.
    fn failure_actions(
        &self,
        key: u64,
        path: &str,
        error: &Error,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let missing = matches!(error.kind, ErrorKind::PathNotFound { .. });
        let not_a_repo = matches!(error.kind, ErrorKind::NotARepository { .. });
        let recent = self.settings.recent.iter().any(|recent| recent == path);

        let retry = Button::new("failure-retry")
            .icon(Ph::ArrowClockwise)
            .label(fl!("failure-retry"))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.retry_opening(key, cx)));
        let leave = if missing && recent {
            Button::new("failure-forget")
                .label(fl!("failure-forget"))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.forget_tab(key, cx)))
        } else {
            Button::new("failure-close")
                .label(fl!("failure-close"))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if let Some(ix) = this.tabs.iter().position(|tab| tab.key == key) {
                        this.close(ix, cx);
                    }
                }))
        };
        if missing {
            h_flex()
                .gap_2()
                .child(retry.outline())
                .child(leave.primary())
        } else if not_a_repo {
            h_flex()
                .gap_2()
                .child(
                    Button::new("failure-init")
                        .icon(Ph::GitBranch)
                        .label(fl!("failure-init"))
                        .primary()
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.init_in_tab(key, window, cx)
                        })),
                )
                .child(leave.outline())
        } else {
            h_flex()
                .gap_2()
                .child(retry.primary())
                .child(leave.outline())
        }
    }

    /// The "Show details" toggle and, when shown, git's own message with a copy button.
    fn failure_details(
        &self,
        key: u64,
        detail: String,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let details_shown = self.failure_details == Some(key);
        let copied = detail.clone();
        v_flex()
            .w_full()
            .items_center()
            .gap_4()
            .child(
                Button::new("failure-details")
                    .ghost()
                    .xsmall()
                    .icon(if details_shown {
                        Ph::CaretUp
                    } else {
                        Ph::CaretDown
                    })
                    .label(if details_shown {
                        fl!("failure-hide-details")
                    } else {
                        fl!("failure-show-details")
                    })
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.failure_details = (this.failure_details != Some(key)).then_some(key);
                        cx.notify();
                    })),
            )
            .when(details_shown, |this| {
                this.child(
                    v_flex()
                        .w_full()
                        .gap_2()
                        .p_3()
                        .rounded(theme.radius)
                        .border_1()
                        .border_color(theme.border)
                        .bg(theme.muted.opacity(0.5))
                        .child(
                            div()
                                .id("failure-detail-text")
                                .max_h(rems(12.))
                                .overflow_y_scroll()
                                .text_xs()
                                .font_family(theme.mono_font_family.clone())
                                .text_color(theme.muted_foreground)
                                .child(detail.clone()),
                        )
                        .child(
                            h_flex().justify_end().child(
                                Button::new("failure-copy")
                                    .ghost()
                                    .xsmall()
                                    .icon(Ph::Copy)
                                    .label(fl!("failure-copy-details"))
                                    .on_click(move |_, window, cx| {
                                        crate::ui::copy_to_clipboard(copied.clone(), window, cx)
                                    }),
                            ),
                        ),
                )
            })
    }
}

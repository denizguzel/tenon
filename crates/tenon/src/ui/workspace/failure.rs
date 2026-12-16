//! The page of a tab whose repository did not open: what happened in words, what can be
//! done, and git's own message behind "Show details".

use crate::ui::icons::Ph;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, ClickEvent, Context, IntoElement, ParentElement as _, Styled as _, div,
    prelude::FluentBuilder as _, rems,
};
use tenon_kit::controls::{ActionButton, ButtonKind, Link};
use tenon_kit::dialog::CodeBlock;
use tenon_kit::foundations::tokens::icon;
use tenon_kit::foundations::{IconTile, Tone, text};
use tenon_kit::theme::TenonColors;
use tenon_model::{Error, ErrorKind};

use crate::i18n::fl;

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
        _ => (Ph::Warning, fl!("failure-title"), crate::text::error(error)),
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
        .bg(TenonColors::of(theme).well)
        .child(
            Icon::new(Ph::Folder)
                .size(icon::SMALL)
                .text_color(theme.muted_foreground),
        )
        .child(text::mono(path, cx).min_w_0().truncate())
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
                    .child(IconTile::new(icon).large().tone(if alarming {
                        Tone::Danger
                    } else {
                        Tone::Muted
                    }))
                    .child(
                        v_flex()
                            .items_center()
                            .gap_1p5()
                            .child(div().text_lg().font_semibold().child(title))
                            .child(text::muted(body, cx).text_center()),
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

        let retry = ActionButton::new("failure-retry", fl!("failure-retry"))
            .icon(Ph::ArrowClockwise)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.retry_opening(key, cx)));
        let leave = if missing && recent {
            ActionButton::new("failure-forget", fl!("failure-forget"))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.forget_tab(key, cx)))
        } else {
            ActionButton::new("failure-close", fl!("failure-close")).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    if let Some(ix) = this.tabs.iter().position(|tab| tab.key == key) {
                        this.close(ix, cx);
                    }
                },
            ))
        };
        if missing {
            h_flex()
                .gap_2()
                .child(retry.kind(ButtonKind::Outline))
                .child(leave.kind(ButtonKind::Primary))
        } else if not_a_repo {
            h_flex()
                .gap_2()
                .child(
                    ActionButton::primary("failure-init", fl!("failure-init"))
                        .icon(Ph::GitBranch)
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.init_in_tab(key, window, cx)
                        })),
                )
                .child(leave.kind(ButtonKind::Outline))
        } else {
            h_flex()
                .gap_2()
                .child(retry.kind(ButtonKind::Primary))
                .child(leave.kind(ButtonKind::Outline))
        }
    }

    /// The "Show details" toggle and, when shown, git's own message with a copy button.
    fn failure_details(
        &self,
        key: u64,
        detail: String,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let details_shown = self.failure_details == Some(key);
        let lines: Vec<String> = detail.lines().map(str::to_owned).collect();
        v_flex()
            .w_full()
            .items_center()
            .gap_4()
            .child(
                Link::new(
                    "failure-details",
                    if details_shown {
                        fl!("failure-hide-details")
                    } else {
                        fl!("failure-show-details")
                    },
                )
                .disclosure(details_shown)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.failure_details = (this.failure_details != Some(key)).then_some(key);
                    cx.notify();
                })),
            )
            .when(details_shown, |this| {
                this.child(
                    CodeBlock::new("failure-detail-text")
                        .lines(lines)
                        .copy(fl!("failure-copy-details"))
                        // The app's copy toast says what was copied.
                        .on_copy(move |window, cx| {
                            crate::ui::copy_to_clipboard(detail.clone(), window, cx)
                        }),
                )
            })
    }
}

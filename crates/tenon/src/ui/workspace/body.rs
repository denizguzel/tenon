//! The window's body: the active tab's repository, the clone and open progress, the failure
//! page of a repository that did not open, and the welcome page.

use crate::ui::icons::Ph;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    spinner::Spinner,
    v_flex,
};
use gpui_kit::{
    AnyElement, ClickEvent, Context, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, div,
    prelude::FluentBuilder as _,
};

use crate::i18n::fl;
use crate::ui::repo_view::repo_title;

use super::{TabState, Workspace};

impl Workspace {
    pub(super) fn render_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let Some(tab) = self.tabs.get(self.active) else {
            let welcome = self.render_welcome(cx);
            return match self.render_git_notice(cx) {
                Some(notice) => v_flex()
                    .size_full()
                    .child(notice)
                    .child(div().flex_1().min_h_0().child(welcome))
                    .into_any_element(),
                None => welcome,
            };
        };
        let centered = || v_flex().size_full().items_center().justify_center().gap_2();
        match &tab.state {
            TabState::Open(view) => view.clone().into_any_element(),
            TabState::Start(start) => {
                let start = start.clone();
                match self.render_git_notice(cx) {
                    Some(notice) => v_flex()
                        .size_full()
                        .child(notice)
                        .child(div().flex_1().min_h_0().child(start))
                        .into_any_element(),
                    None => start.into_any_element(),
                }
            }
            TabState::Cloning(cloning) => {
                let phase = cloning
                    .progress
                    .as_ref()
                    .map(|progress| match progress.percent {
                        Some(percent) => fl!(
                            "progress-percent",
                            action = progress.phase.clone(),
                            percent = u32::from(percent)
                        ),
                        None => progress.phase.clone(),
                    });
                centered()
                    .text_sm()
                    .text_color(muted)
                    .child(Spinner::new())
                    .child(fl!("clone-in-progress", path = tab.path.clone()))
                    .children(phase.map(|phase| div().text_xs().child(phase)))
                    .child(
                        Button::new("clone-cancel")
                            .small()
                            .outline()
                            .label(fl!("dialog-cancel"))
                            .on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| this.cancel_clone(cx)),
                            ),
                    )
                    .into_any_element()
            }
            TabState::Opening => centered()
                .text_sm()
                .text_color(muted)
                .child(Spinner::new())
                .child(fl!("open-in-progress"))
                .into_any_element(),
            TabState::Failed(error) => {
                let (key, path, error) = (tab.key, tab.path.clone(), error.clone());
                self.render_failure(key, path, &error, cx)
            }
        }
    }

    pub(super) fn render_welcome(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let recent: Vec<String> = self.settings.recent.iter().take(8).cloned().collect();
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_3()
            .child(
                Icon::new(Ph::GitBranch)
                    .size_8()
                    .text_color(theme.muted_foreground),
            )
            .child(div().text_sm().child(fl!("welcome-title")))
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(crate::i18n::fl_os!(
                        "welcome-description",
                        "welcome-description-macos",
                        "welcome-description-linux"
                    )),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("welcome-open")
                            .small()
                            .primary()
                            .icon(Ph::FolderOpen)
                            .label(fl!("open-dialog-title"))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.pick_repository(window, cx)
                            })),
                    )
                    .child(
                        Button::new("welcome-clone")
                            .small()
                            .outline()
                            .icon(Ph::DownloadSimple)
                            .label(fl!("clone-title"))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.ask_to_clone(window, cx)
                            })),
                    )
                    .child(
                        Button::new("welcome-init")
                            .small()
                            .outline()
                            .icon(Ph::Plus)
                            .label(fl!("init-title"))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.ask_to_init(window, cx)
                            })),
                    ),
            )
            .when(!recent.is_empty(), |this| {
                this.child(
                    v_flex()
                        .mt_4()
                        .w_96()
                        .gap_0p5()
                        .child(
                            div()
                                .px_2()
                                .pb_1()
                                .text_xs()
                                .font_medium()
                                .text_color(theme.muted_foreground)
                                .child(fl!("welcome-recent")),
                        )
                        .children(recent.into_iter().enumerate().map(|(ix, path)| {
                            let open_path = path.clone();
                            h_flex()
                                .id(ElementId::NamedInteger("recent".into(), ix as u64))
                                .h_6()
                                .px_2()
                                .gap_2()
                                .rounded(theme.radius)
                                .text_sm()
                                .hover(|this| this.bg(theme.list_hover))
                                .child(div().flex_none().child(repo_title(&path)))
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child(path),
                                )
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.open(open_path.clone(), true, cx)
                                }))
                        })),
                )
            })
            .into_any_element()
    }
}

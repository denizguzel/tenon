//! The window's body: the active tab's repository, the clone and open progress, the failure
//! page of a repository that did not open, and the welcome page.

use crate::ui::icons::Ph;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, ClickEvent, Context, ElementId, IntoElement, ParentElement as _, Styled as _, div,
    prelude::FluentBuilder as _,
};
use tenon_kit::controls::ActionButton;
use tenon_kit::feedback::{Spinner, TaskProgress};
use tenon_kit::foundations::text;
use tenon_kit::foundations::tokens::{icon, width};
use tenon_kit::list::ListRow;

use crate::i18n::fl;
use crate::ui::repo_view::repo_title;

use super::{TabState, Workspace};

impl Workspace {
    pub(super) fn render_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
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
                let fraction = cloning
                    .progress
                    .as_ref()
                    .and_then(|progress| progress.percent)
                    .map(|percent| f32::from(percent) / 100.);
                centered()
                    .child(
                        div().w(width::POPOVER_WIDE).max_w_full().child(
                            TaskProgress::new(
                                "clone-progress",
                                fl!("clone-in-progress", path = tab.path.clone()),
                            )
                            .when_some(phase, |task, phase| task.detail(phase))
                            .fraction(fraction)
                            .on_cancel(
                                fl!("dialog-cancel"),
                                cx.listener(|this, _: &ClickEvent, _, cx| this.cancel_clone(cx)),
                            ),
                        ),
                    )
                    .into_any_element()
            }
            TabState::Opening => centered()
                .child(Spinner::new())
                .child(text::muted(fl!("open-in-progress"), cx))
                .into_any_element(),
            TabState::Failed(error) => {
                let (key, path, error) = (tab.key, tab.path.clone(), error.clone());
                self.render_failure(key, path, &error, cx)
            }
        }
    }

    pub(super) fn render_welcome(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let recent: Vec<String> = self.settings.recent.iter().take(8).cloned().collect();
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_3()
            .child(
                Icon::new(Ph::GitBranch)
                    .size(icon::EMPTY_STATE)
                    .text_color(muted),
            )
            .child(text::body(fl!("welcome-title")))
            .child(text::muted(
                crate::i18n::fl_os!(
                    "welcome-description",
                    "welcome-description-macos",
                    "welcome-description-linux"
                ),
                cx,
            ))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        ActionButton::primary("welcome-open", fl!("open-dialog-title"))
                            .small()
                            .icon(Ph::FolderOpen)
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.pick_repository(window, cx)
                            })),
                    )
                    .child(
                        ActionButton::outline("welcome-clone", fl!("clone-title"))
                            .small()
                            .icon(Ph::DownloadSimple)
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.ask_to_clone(window, cx)
                            })),
                    )
                    .child(
                        ActionButton::outline("welcome-init", fl!("init-title"))
                            .small()
                            .icon(Ph::Plus)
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
                            text::caption(fl!("welcome-recent"), cx)
                                .px_2()
                                .pb_1()
                                .font_medium(),
                        )
                        .children(recent.into_iter().enumerate().map(|(ix, path)| {
                            let open_path = path.clone();
                            let title = repo_title(&path);
                            ListRow::new(ElementId::NamedInteger("recent".into(), ix as u64))
                                .accessible_label(title.clone())
                                .child(div().flex_none().child(title))
                                .child(text::caption(path, cx).min_w_0().truncate())
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.open(open_path.clone(), true, cx)
                                }))
                        })),
                )
            })
            .into_any_element()
    }
}

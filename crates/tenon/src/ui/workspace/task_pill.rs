//! The title bar's task indicator: a pill while something runs ("2 tasks · 34%") and its
//! popover listing each task with its repository, progress and Cancel. The tasks
//! themselves come from `ui/tasks.rs`.

use std::rc::Rc;

use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    popover::Popover,
    progress::{Progress, ProgressCircle},
    v_flex,
};
use gpui_kit::{
    AnyElement, App, Context, ElementId, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Task,
    WeakEntity, div, prelude::FluentBuilder as _, rems,
};

use super::Workspace;
use crate::i18n::fl;
use crate::ui::icons::Ph;
use crate::ui::tasks::{self, TaskInfo};

/// A task as its popover row shows it, with the name of its repository's tab.
struct Row {
    task: TaskInfo,
    /// The tab's title, and the path to switch to it, when the repository has a tab.
    tab: Option<(SharedString, SharedString)>,
}

impl Workspace {
    /// The task list changed: redraw now, and again once a task that just started has run
    /// long enough to show.
    pub(super) fn tasks_changed(&mut self, cx: &mut Context<Self>) {
        let (_, next) = tasks::visible(cx);
        self._tasks_reveal = match next {
            Some(wait) => cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(wait + std::time::Duration::from_millis(10))
                    .await;
                let _ = this.update(cx, |_, cx| cx.notify());
            }),
            None => Task::ready(()),
        };
        cx.notify();
    }

    /// Opens the list of running tasks ([`tasks::ShowTasks`]).
    pub(super) fn show_tasks(&mut self, cx: &mut Context<Self>) {
        self.tasks_open = true;
        cx.notify();
    }

    fn set_tasks_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.tasks_open != open {
            self.tasks_open = open;
            cx.notify();
        }
    }

    /// Switches to the tab of the repository at `path`, if it has one.
    fn show_task_tab(&mut self, path: &str, cx: &mut Context<Self>) {
        if let Some(ix) = self.tabs.iter().position(|tab| tab.path == path) {
            self.activate(ix, cx);
        }
    }

    /// The pill, while a task runs or its list is open.
    pub(super) fn render_task_pill(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (running, _) = tasks::visible(cx);
        if running.is_empty() && !self.tasks_open {
            return None;
        }
        let progress: Vec<_> = running.iter().map(|task| task.progress).collect();
        let summary = tasks::summarize(&progress);
        let label = match (summary.count, summary.percent) {
            (0, _) => fl!("tasks-none"),
            (count, Some(percent)) => {
                fl!(
                    "tasks-pill-percent",
                    count = count,
                    percent = u32::from(percent)
                )
            }
            (count, None) => fl!("tasks-pill", count = count),
        };
        let theme = cx.theme().clone();
        let indicator = if summary.count == 0 {
            Icon::new(Ph::CheckCircle)
                .size_3p5()
                .text_color(theme.success)
                .into_any_element()
        } else {
            ProgressCircle::new("tasks-ring")
                .color(theme.primary)
                .value(summary.percent.map_or(0., f32::from))
                .loading(summary.percent.is_none())
                .size_3p5()
                .into_any_element()
        };
        let rows: Rc<Vec<Row>> = Rc::new(
            running
                .into_iter()
                .map(|task| {
                    let tab = task.repo.as_ref().and_then(|repo| {
                        self.tabs
                            .iter()
                            .find(|tab| tab.path == repo.path.as_ref())
                            .map(|tab| (tab.title.clone(), repo.path.clone()))
                    });
                    Row { task, tab }
                })
                .collect(),
        );
        // Weak: the popover's state keeps its open-change callback.
        let workspace = cx.weak_entity();
        let on_change = workspace.clone();
        let popover = Popover::new("tasks-popover")
            .anchor(gpui_kit::Anchor::TopRight)
            .open(self.tasks_open)
            .on_open_change(move |open, _, cx| {
                let _ = on_change.update(cx, |this, cx| this.set_tasks_open(*open, cx));
            })
            .trigger(
                Button::new("tasks-pill")
                    .ghost()
                    .xsmall()
                    .accessibility_label(label.clone())
                    .tooltip(fl!("tasks-tooltip"))
                    .child(h_flex().gap_1p5().text_xs().child(indicator).child(label)),
            )
            .p_0()
            .content(move |_, _, cx| render_list(&rows, &workspace, cx));
        Some(
            div()
                // The title bar is the window's drag region; the pill is not.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(popover)
                .into_any_element(),
        )
    }
}

/// The popover: a header, then one row per task, or a line saying nothing runs.
fn render_list(rows: &[Row], workspace: &WeakEntity<Workspace>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    v_flex()
        .w(rems(24.))
        .child(
            h_flex()
                .h_8()
                .px_3()
                .text_xs()
                .font_medium()
                .text_color(theme.muted_foreground)
                .child(fl!("tasks-title")),
        )
        .when(rows.is_empty(), |this| {
            this.child(
                div()
                    .px_3()
                    .pb_3()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(fl!("tasks-empty")),
            )
        })
        .children(
            rows.iter()
                .map(|row| render_row(row, workspace, cx).into_any_element()),
        )
        .into_any_element()
}

fn render_row(row: &Row, workspace: &WeakEntity<Workspace>, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let task = &row.task;
    let id = task.id as usize;
    let percent = task.progress.percent();
    let repo = row
        .tab
        .clone()
        .map(|(title, path)| (title, Some(path)))
        .or_else(|| task.repo.as_ref().map(|repo| (repo.name.clone(), None)));
    let cancel = task.cancel.clone().map(|cancel| {
        Button::new(ElementId::NamedInteger("task-cancel".into(), id as u64))
            .ghost()
            .xsmall()
            .icon(Ph::X)
            .accessibility_label(fl!("tasks-cancel"))
            .tooltip(fl!("tasks-cancel"))
            .on_click(move |_, window, cx| cancel(window, cx))
    });
    v_flex()
        .id(ElementId::NamedInteger("task".into(), id as u64))
        .test_support()
        .role(Role::Group)
        .aria_label(task.title.clone())
        .px_3()
        .py_2()
        .gap_1()
        .border_t_1()
        .border_color(theme.border)
        .child(
            h_flex()
                .gap_1p5()
                .text_sm()
                .when_some(task.icon, |this, icon| {
                    this.child(
                        Icon::new(icon)
                            .size_3p5()
                            .text_color(theme.muted_foreground),
                    )
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_medium()
                        .child(task.title.clone()),
                )
                .when_some(percent, |this, percent| {
                    this.child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(fl!("tasks-percent", percent = u32::from(percent))),
                    )
                })
                .children(cancel),
        )
        .when(repo.is_some() || task.detail.is_some(), |this| {
            this.child(
                h_flex()
                    .gap_2()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .when_some(repo, |this, (name, path)| {
                        let link = div()
                            .id(ElementId::NamedInteger("task-repo".into(), id as u64))
                            .flex_none()
                            .max_w(rems(12.))
                            .truncate()
                            .child(name);
                        this.child(match path {
                            Some(path) => {
                                let workspace = workspace.clone();
                                link.text_color(theme.link)
                                    .cursor_pointer()
                                    .hover(|this| this.underline())
                                    .on_click(move |_, _, cx| {
                                        let _ = workspace.update(cx, |this, cx| {
                                            this.show_task_tab(&path, cx);
                                            this.set_tasks_open(false, cx);
                                        });
                                    })
                                    .into_any_element()
                            }
                            None => link.into_any_element(),
                        })
                    })
                    .when_some(task.detail.clone(), |this, detail| {
                        this.child(div().flex_1().min_w_0().truncate().child(detail))
                    }),
            )
        })
        .child(
            Progress::new(ElementId::NamedInteger("task-progress".into(), id as u64))
                .xsmall()
                .color(theme.primary)
                .value(percent.map_or(0., f32::from))
                .loading(percent.is_none()),
        )
}

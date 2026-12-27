//! The title bar's task indicator: a pill while something runs ("Pushing · 34%", "2 tasks · 34%") and its
//! popover listing each task with its repository, progress and Cancel. The tasks
//! themselves come from `ui/tasks.rs`.

use gpui_kit::{
    AnyElement, App, ClickEvent, Context, ElementId, IntoElement as _, SharedString, Task,
    WeakEntity, Window,
};
use tenon_kit::chrome::{TaskList, TaskPill, TaskRow};

use super::Workspace;
use crate::i18n::fl;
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
            // One task says what it is.
            (1, Some(percent)) => fl!(
                "tasks-pill-single",
                task = running[0].title.as_ref(),
                percent = u32::from(percent)
            ),
            (1, None) => running[0].title.to_string(),
            (count, Some(percent)) => {
                fl!(
                    "tasks-pill-percent",
                    count = count,
                    percent = u32::from(percent)
                )
            }
            (count, None) => fl!("tasks-pill", count = count),
        };
        // Weak: the popover's state keeps its open-change callback.
        let workspace = cx.weak_entity();
        let list = running.into_iter().fold(
            TaskList::new(fl!("tasks-title"), fl!("tasks-empty")),
            |list, task| {
                let tab = task.repo.as_ref().and_then(|repo| {
                    self.tabs
                        .iter()
                        .find(|tab| tab.path == repo.path.as_ref())
                        .map(|tab| (tab.title.clone(), repo.path.clone()))
                });
                list.row(task_row(Row { task, tab }, &workspace))
            },
        );
        let on_change = workspace.clone();
        Some(
            TaskPill::new("tasks-pill", label)
                .progress(summary.percent)
                .idle(summary.count == 0)
                .tooltip(fl!("tasks-tooltip"))
                .open(self.tasks_open)
                .on_open_change(move |open, _, cx| {
                    let _ = on_change.update(cx, |this, cx| this.set_tasks_open(open, cx));
                })
                .list(list)
                .into_any_element(),
        )
    }
}

/// One task's row in the list: its repository links to the repository's tab.
fn task_row(row: Row, workspace: &WeakEntity<Workspace>) -> TaskRow {
    let Row { task, tab } = row;
    let id = task.id;
    let mut item = TaskRow::new(
        ElementId::NamedInteger("task".into(), id),
        task.title.clone(),
    );
    if let Some(icon) = task.icon {
        item = item.icon(icon);
    }
    item = match tab {
        Some((title, path)) => {
            let workspace = workspace.clone();
            item.repo(
                title,
                Some(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                    let _ = workspace.update(cx, |this, cx| {
                        this.show_task_tab(&path, cx);
                        this.set_tasks_open(false, cx);
                    });
                }),
            )
        }
        None => match &task.repo {
            Some(repo) => item.repo(
                repo.name.clone(),
                None::<fn(&ClickEvent, &mut Window, &mut App)>,
            ),
            None => item,
        },
    };
    if let Some(detail) = task.detail.clone() {
        item = item.detail(detail);
    }
    if let Some(percent) = task.progress.percent() {
        item = item.progress(percent, fl!("tasks-percent", percent = u32::from(percent)));
    }
    if let Some(cancel) = task.cancel.clone() {
        item = item.cancel(fl!("tasks-cancel"), move |_, window, cx| cancel(window, cx));
    }
    item
}

//! Long-running work, visible from anywhere in the window: an app-wide list of running
//! tasks that any view adds to ([`NewTask::start`]), updates through the [`TaskHandle`] it
//! gets back and ends by dropping or [`TaskHandle::finish`]ing it. The title bar shows a
//! pill while something runs ("Pushing · 34%", "2 tasks · 34%") whose popover lists them, each with its
//! repository, progress and a Cancel where the task can be stopped (`workspace/chrome.rs`).
//!
//! A task lives as long as its handle: one dropped with the view or future holding it
//! leaves the list by itself, so a closed tab never leaves a task behind.

use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use tenon_model::ProgressStep;

use gpui_kit::{App, BorrowAppContext as _, Global, SharedString, Window, actions};

use super::icons::Ph;
use super::repo::RepoHandle;
use crate::text;

actions!(
    tenon,
    [
        /// Opens the title bar's list of running tasks.
        ShowTasks
    ]
);

/// Opens the title bar's list of running tasks, as a click on its pill does; for a button
/// elsewhere in the window (History's "View tasks").
pub(in crate::ui) fn show(window: &mut Window, cx: &mut App) {
    window.dispatch_action(Box::new(ShowTasks), cx);
}

/// A task shows only once it has run this long, so quick work does not flash the pill
/// (the same delay as every other loading indicator).
pub(in crate::ui) const REVEAL_AFTER: Duration = Duration::from_millis(150);

/// How far a task has come.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::ui) enum TaskProgress {
    /// Running, without a measure of how far: an indeterminate bar.
    Unknown,
    /// Between 0 and 1.
    Fraction(f32),
    /// `done` of `total` steps (commits walked, operations run).
    Steps { done: u64, total: u64 },
}

impl TaskProgress {
    /// Between 0 and 1, when known.
    pub(in crate::ui) fn fraction(self) -> Option<f32> {
        match self {
            Self::Unknown => None,
            Self::Fraction(fraction) if fraction.is_nan() => None,
            Self::Fraction(fraction) => Some(fraction.clamp(0., 1.)),
            Self::Steps { total: 0, .. } => None,
            Self::Steps { done, total } => Some((done as f64 / total as f64).clamp(0., 1.) as f32),
        }
    }

    /// The whole percent reached, rounded down so 100 means done.
    pub(in crate::ui) fn percent(self) -> Option<u8> {
        self.fraction().map(percent)
    }
}

fn percent(fraction: f32) -> u8 {
    (fraction * 100.).floor().clamp(0., 100.) as u8
}

/// What the pill says about all running tasks together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::ui) struct Summary {
    pub(in crate::ui) count: usize,
    /// The average of their progress; only when every task knows its own, since one
    /// without would make the figure a guess.
    pub(in crate::ui) percent: Option<u8>,
}

pub(in crate::ui) fn summarize(progress: &[TaskProgress]) -> Summary {
    let fractions: Option<Vec<f32>> = progress.iter().map(|p| p.fraction()).collect();
    let percent = fractions
        .filter(|fractions| !fractions.is_empty())
        .map(|fractions| percent(fractions.iter().sum::<f32>() / fractions.len() as f32));
    Summary {
        count: progress.len(),
        percent,
    }
}

/// The repository a task works in; its name links to the repository's tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::ui) struct TaskRepo {
    /// The path as opened, which is also its tab's.
    pub(in crate::ui) path: SharedString,
    /// Shown when no tab has the path (anymore); the tab's own title otherwise.
    pub(in crate::ui) name: SharedString,
}

impl TaskRepo {
    pub(in crate::ui) fn new(path: impl Into<SharedString>) -> Self {
        let path = path.into();
        let name = super::repo_view::repo_title(&path).into();
        Self { path, name }
    }

    pub(in crate::ui) fn of(handle: &RepoHandle) -> Self {
        Self::new(handle.path.clone())
    }
}

type CancelFn = Rc<dyn Fn(&mut Window, &mut App)>;

/// One running task as the list shows it.
#[derive(Clone)]
pub(in crate::ui) struct TaskInfo {
    pub(in crate::ui) id: u64,
    pub(in crate::ui) title: SharedString,
    pub(in crate::ui) icon: Option<Ph>,
    pub(in crate::ui) repo: Option<TaskRepo>,
    /// A line under the title: git's phase ("Receiving objects"), what is counted.
    pub(in crate::ui) detail: Option<SharedString>,
    pub(in crate::ui) progress: TaskProgress,
    pub(in crate::ui) cancel: Option<CancelFn>,
    pub(in crate::ui) started: Instant,
}

/// A task to start; see [`NewTask::start`].
pub(in crate::ui) struct NewTask(TaskInfo);

impl NewTask {
    pub(in crate::ui) fn new(title: impl Into<SharedString>) -> Self {
        Self(TaskInfo {
            id: 0,
            title: title.into(),
            icon: None,
            repo: None,
            detail: None,
            progress: TaskProgress::Unknown,
            cancel: None,
            started: Instant::now(),
        })
    }

    pub(in crate::ui) fn icon(mut self, icon: Ph) -> Self {
        self.0.icon = Some(icon);
        self
    }

    pub(in crate::ui) fn repo(mut self, repo: TaskRepo) -> Self {
        self.0.repo = Some(repo);
        self
    }

    pub(in crate::ui) fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.0.detail = Some(detail.into());
        self
    }

    pub(in crate::ui) fn progress(mut self, progress: TaskProgress) -> Self {
        self.0.progress = progress;
        self
    }

    /// Offers Cancel in the list; `cancel` asks the work to stop, and the task stays
    /// listed until its owner finishes it.
    pub(in crate::ui) fn cancel(
        mut self,
        cancel: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.0.cancel = Some(Rc::new(cancel));
        self
    }

    /// Adds the task to the list. It stays there while the returned handle lives.
    #[must_use = "the task ends when its handle is dropped"]
    pub(in crate::ui) fn start(self, cx: &mut App) -> TaskHandle {
        let alive = Rc::new(());
        let id = cx.default_global::<Tasks>().next_id + 1;
        let mut info = self.0;
        info.id = id;
        let entry = Entry {
            alive: Rc::downgrade(&alive),
            info,
        };
        cx.update_global::<Tasks, _>(|tasks, _| {
            tasks.next_id = id;
            tasks.entries.retain(Entry::is_alive);
            tasks.entries.push(entry);
        });
        TaskHandle { id, _alive: alive }
    }
}

/// A running task. Dropping it takes the task off the list (shown at the next redraw);
/// [`Self::finish`] does so at once.
pub(in crate::ui) struct TaskHandle {
    id: u64,
    _alive: Rc<()>,
}

impl TaskHandle {
    pub(in crate::ui) fn set_progress(&self, progress: TaskProgress, cx: &mut App) {
        self.update(cx, |info| {
            let changed = info.progress != progress;
            info.progress = progress;
            changed
        });
    }

    /// For a walk over `total` items of which `done` are behind it.
    pub(in crate::ui) fn set_steps(&self, done: u64, total: u64, cx: &mut App) {
        self.set_progress(TaskProgress::Steps { done, total }, cx);
    }

    pub(in crate::ui) fn set_detail(&self, detail: Option<SharedString>, cx: &mut App) {
        self.update(cx, |info| {
            let changed = info.detail != detail;
            info.detail = detail;
            changed
        });
    }

    /// Shows where git is. A phase that is not the work itself moves only the detail line,
    /// so the task's own percentage never stands at 100% while the work goes on.
    pub(in crate::ui) fn set_step(&self, step: &ProgressStep, cx: &mut App) {
        let progress = text::progress_percent(step).map_or(TaskProgress::Unknown, |percent| {
            TaskProgress::Fraction(f32::from(percent) / 100.)
        });
        self.set_progress(progress, cx);
        self.set_detail(Some(text::progress_detail(step).into()), cx);
    }

    /// Ends the task now.
    pub(in crate::ui) fn finish(self, cx: &mut App) {
        let id = self.id;
        drop(self);
        if cx.has_global::<Tasks>() {
            cx.update_global::<Tasks, _>(|tasks, _| {
                tasks
                    .entries
                    .retain(|entry| entry.info.id != id && entry.is_alive());
            });
        }
    }

    /// Changes the task; observers hear of it only when `change` says it changed
    /// something, so repeated progress does not redraw the window.
    fn update(&self, cx: &mut App, change: impl FnOnce(&mut TaskInfo) -> bool) {
        let listed = cx
            .try_global::<Tasks>()
            .is_some_and(|tasks| tasks.entries.iter().any(|entry| entry.info.id == self.id));
        if !listed {
            return;
        }
        // Edited outside `update_global` first, so an unchanged value notifies nobody.
        let mut tasks = cx.global::<Tasks>().entries.clone();
        let Some(entry) = tasks.iter_mut().find(|entry| entry.info.id == self.id) else {
            return;
        };
        if change(&mut entry.info) {
            cx.update_global::<Tasks, _>(|global, _| {
                global.entries = tasks;
                global.entries.retain(Entry::is_alive);
            });
        }
    }
}

#[derive(Clone)]
struct Entry {
    alive: Weak<()>,
    info: TaskInfo,
}

impl Entry {
    fn is_alive(&self) -> bool {
        self.alive.strong_count() > 0
    }
}

/// The running tasks, in the order they started.
#[derive(Default)]
pub(in crate::ui) struct Tasks {
    entries: Vec<Entry>,
    next_id: u64,
}

impl Global for Tasks {}

/// The tasks whose handles still live, oldest first.
pub(in crate::ui) fn running(cx: &App) -> Vec<TaskInfo> {
    cx.try_global::<Tasks>()
        .map(|tasks| {
            tasks
                .entries
                .iter()
                .filter(|entry| entry.is_alive())
                .map(|entry| entry.info.clone())
                .collect()
        })
        .unwrap_or_default()
}

/// The running tasks that have run long enough to be shown, and when the next one that
/// has not will have (to redraw then).
pub(in crate::ui) fn visible(cx: &App) -> (Vec<TaskInfo>, Option<Duration>) {
    let mut next = None::<Duration>;
    let tasks = running(cx)
        .into_iter()
        .filter(|task| {
            let age = task.started.elapsed();
            if age >= REVEAL_AFTER {
                return true;
            }
            let wait = REVEAL_AFTER - age;
            next = Some(next.map_or(wait, |next| next.min(wait)));
            false
        })
        .collect();
    (tasks, next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractions_are_clamped_and_steps_divide() {
        assert_eq!(TaskProgress::Unknown.fraction(), None);
        assert_eq!(TaskProgress::Fraction(1.5).fraction(), Some(1.));
        assert_eq!(TaskProgress::Fraction(f32::NAN).fraction(), None);
        assert_eq!(TaskProgress::Steps { done: 0, total: 0 }.fraction(), None);
        assert_eq!(
            TaskProgress::Steps {
                done: 1_510_589,
                total: 1_510_589
            }
            .percent(),
            Some(100)
        );
        // Rounded down: 99.9% is not done.
        assert_eq!(
            TaskProgress::Steps {
                done: 999,
                total: 1000
            }
            .percent(),
            Some(99)
        );
        assert_eq!(
            TaskProgress::Steps { done: 7, total: 4 }.percent(),
            Some(100)
        );
    }

    #[test]
    fn summary_averages_only_when_every_task_knows_its_progress() {
        assert_eq!(
            summarize(&[]),
            Summary {
                count: 0,
                percent: None
            }
        );
        assert_eq!(
            summarize(&[TaskProgress::Fraction(0.34)]),
            Summary {
                count: 1,
                percent: Some(34)
            }
        );
        assert_eq!(
            summarize(&[
                TaskProgress::Fraction(0.2),
                TaskProgress::Steps { done: 3, total: 5 }
            ]),
            Summary {
                count: 2,
                percent: Some(40)
            }
        );
        assert_eq!(
            summarize(&[TaskProgress::Fraction(0.5), TaskProgress::Unknown]),
            Summary {
                count: 2,
                percent: None
            }
        );
    }
}

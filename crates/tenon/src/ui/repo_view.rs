use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _, alert::Alert, h_flex, list::ListItem, tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{
    AnyElement, App, Context, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Task, Window, div, prelude::FluentBuilder as _,
    uniform_list,
};
use tenon_backend::{Backend, Router};
use tenon_model::{Error, ErrorKind, RepoEvent, RepoInfo, RepoStatus, Result};

use crate::changes::{self, Row, Tone};
use crate::text;

/// A repository that has just been opened, before it gets a view.
pub(super) struct OpenedRepo {
    backend: Arc<dyn Backend>,
    events: flume::Receiver<RepoEvent>,
    info: RepoInfo,
    status: RepoStatus,
    display_path: String,
}

impl OpenedRepo {
    /// Blocking: resolves the backend (possibly starting a WSL agent), opens the repository
    /// and reads its first status.
    pub(super) fn open(router: &Router, path: &str) -> Result<Self> {
        let resolved = router.resolve(path)?;
        let backend = resolved.backend;
        // Subscribe before opening so that no change can slip between the two.
        let events = backend.subscribe();
        let info = backend.open_repo(&resolved.path)?;
        let status = match backend.status(info.id) {
            Ok(status) => status,
            Err(error) => {
                let _ = backend.close_repo(info.id);
                return Err(error);
            }
        };
        Ok(Self {
            backend,
            events,
            info,
            status,
            display_path: path.to_owned(),
        })
    }

    pub(super) fn close_in_background(self) {
        close_in_background(self.backend, &self.info);
    }
}

/// One open repository: its head, a summary and the list of changes, updated live.
pub(super) struct RepoView {
    backend: Arc<dyn Backend>,
    info: RepoInfo,
    display_path: SharedString,
    head: SharedString,
    summary: SharedString,
    rows: Rc<Vec<Row>>,
    /// The latest problem reported while the repository was open.
    problem: Option<Error>,
    _events: Task<()>,
}

impl RepoView {
    pub(super) fn new(opened: OpenedRepo, cx: &mut Context<Self>) -> Self {
        let OpenedRepo {
            backend,
            events,
            info,
            status,
            display_path,
        } = opened;
        let events_task = cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv_async().await {
                if this.update(cx, |this, cx| this.apply(event, cx)).is_err() {
                    return; // The view is gone.
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.problem = Some(Error::new(
                    ErrorKind::AgentDisconnected,
                    "event stream ended",
                ));
                cx.notify();
            });
        });
        let mut this = Self {
            backend,
            info,
            display_path: display_path.into(),
            head: SharedString::default(),
            summary: SharedString::default(),
            rows: Rc::default(),
            problem: None,
            _events: events_task,
        };
        this.set_status(&status);
        this
    }

    fn apply(&mut self, event: RepoEvent, cx: &mut Context<Self>) {
        match event {
            RepoEvent::StatusChanged { repo, status, .. } if repo == self.info.id => {
                self.set_status(&status);
                cx.notify();
            }
            RepoEvent::Problem { repo, error } if repo == self.info.id => {
                self.problem = Some(error);
                cx.notify();
            }
            _ => {}
        }
    }

    fn set_status(&mut self, status: &RepoStatus) {
        self.head = text::head(&status.head).into();
        self.summary = text::status_summary(status.entries.len()).into();
        self.rows = Rc::new(changes::rows(status));
    }
}

impl Drop for RepoView {
    fn drop(&mut self) {
        close_in_background(Arc::clone(&self.backend), &self.info);
    }
}

/// Closing waits for an in-flight refresh, so keep it off the UI thread.
fn close_in_background(backend: Arc<dyn Backend>, info: &RepoInfo) {
    let id = info.id;
    std::thread::spawn(move || {
        if let Err(error) = backend.close_repo(id) {
            eprintln!("closing {id} failed: {error}");
        }
    });
}

impl Render for RepoView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, border) = (theme.muted_foreground, theme.border);
        let rows = Rc::clone(&self.rows);
        let list = if rows.is_empty() {
            v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .text_color(muted)
                .child(self.summary.clone())
                .into_any_element()
        } else {
            uniform_list("changes", rows.len(), move |range, _, cx| {
                range.map(|ix| render_row(&rows[ix], cx)).collect()
            })
            .size_full()
            .into_any_element()
        };

        v_flex()
            .size_full()
            .min_h_0()
            .child(
                h_flex()
                    .flex_none()
                    .gap_3()
                    .px_4()
                    .py_2()
                    .border_b_1()
                    .border_color(border)
                    .child(div().font_medium().child(self.head.clone()))
                    .child(
                        div()
                            .text_sm()
                            .text_color(muted)
                            .child(self.summary.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(muted)
                            .truncate()
                            .child(self.display_path.clone()),
                    ),
            )
            .when_some(self.info.watch_error.as_ref(), |this, error| {
                this.child(Alert::warning("watch-error", text::error(error)).banner())
            })
            .when_some(self.problem.as_ref(), |this, error| {
                this.child(Alert::warning("repo-problem", text::error(error)).banner())
            })
            .child(div().flex_1().min_h_0().child(list))
    }
}

fn render_row(row: &Row, cx: &App) -> AnyElement {
    let theme = cx.theme();
    match row {
        Row::Header { id, title, count } => ListItem::new(SharedString::from(id.clone()))
            .h_8()
            .w_full()
            .px_4()
            .child(
                h_flex()
                    .gap_2()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(div().font_semibold().child(title.clone()))
                    .child(count.to_string()),
            )
            .into_any_element(),
        Row::Change(change) => {
            let color = match change.tone {
                Tone::Added => theme.success,
                Tone::Modified => theme.warning,
                Tone::Deleted | Tone::Conflicted => theme.danger,
            };
            let label = SharedString::from(change.label.clone());
            ListItem::new(SharedString::from(change.id.clone()))
                .h_8()
                .w_full()
                .px_4()
                .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
                .child(
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .gap_2()
                        .child(
                            h_flex()
                                .w_4()
                                .flex_none()
                                .justify_center()
                                .font_semibold()
                                .text_color(color)
                                .child(change.code),
                        )
                        .child(div().flex_none().text_sm().child(change.file_name.clone()))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .truncate()
                                .child(change.directory.clone()),
                        ),
                )
                .into_any_element()
        }
    }
}

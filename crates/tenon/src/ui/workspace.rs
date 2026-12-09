use std::sync::Arc;

use gpui_kit::component::{
    ActiveTheme as _, Theme,
    alert::Alert,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState},
    spinner::Spinner,
    v_flex,
};
use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Task, Window, div,
};
use tenon_backend::Router;

use super::repo_view::{OpenedRepo, RepoView};
use crate::i18n::fl;
use crate::text;

/// What the area below the path bar shows.
enum Pane {
    Empty,
    Opening,
    Failed(tenon_model::Error),
    Open(Entity<RepoView>),
}

/// The window's content: a path bar and the repository opened from it.
pub(super) struct Workspace {
    router: Arc<Router>,
    path: Entity<InputState>,
    pane: Pane,
    /// Bumped on every open request; results of older requests are discarded.
    revision: u64,
    _open_task: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl Workspace {
    pub(super) fn new(
        router: Arc<Router>,
        initial_path: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        window.set_window_title(&fl!("app-name"));
        Theme::sync_system_appearance(Some(window), cx);

        let path = cx.new(|cx| {
            let state = InputState::new(window, cx).placeholder(fl!("open-placeholder"));
            match &initial_path {
                Some(initial) => state.default_value(initial.clone()),
                None => state,
            }
        });
        let on_enter = cx.subscribe_in(&path, window, |this, state, event, _, cx| {
            if let InputEvent::PressEnter { .. } = event {
                let requested = state.read(cx).value().to_string();
                this.open(requested, cx);
            }
        });

        let mut this = Self {
            router,
            path,
            pane: Pane::Empty,
            revision: 0,
            _open_task: Task::ready(()),
            _subscriptions: vec![on_enter],
        };
        if let Some(initial) = initial_path {
            this.open(initial, cx);
        }
        this
    }

    /// Opens `path` off the UI thread; starting a WSL agent can take a moment.
    fn open(&mut self, path: String, cx: &mut Context<Self>) {
        let path = path.trim().to_owned();
        if path.is_empty() {
            return;
        }
        self.revision += 1;
        let revision = self.revision;
        self.pane = Pane::Opening;
        let router = Arc::clone(&self.router);
        self._open_task = cx.spawn(async move |this, cx| {
            let opened = cx
                .background_spawn(async move { OpenedRepo::open(&router, &path) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.revision != revision {
                    if let Ok(stale) = opened {
                        stale.close_in_background();
                    }
                    return;
                }
                this.pane = match opened {
                    Ok(opened) => Pane::Open(cx.new(|cx| RepoView::new(opened, cx))),
                    Err(error) => Pane::Failed(error),
                };
                cx.notify();
            });
        });
        cx.notify();
    }

    fn render_pane(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let centered = || v_flex().size_full().items_center().justify_center().gap_2();
        match &self.pane {
            Pane::Empty => centered()
                .text_color(muted)
                .child(fl!("open-empty"))
                .into_any_element(),
            Pane::Opening => centered()
                .text_color(muted)
                .child(Spinner::new())
                .child(fl!("open-in-progress"))
                .into_any_element(),
            Pane::Failed(error) => v_flex()
                .p_4()
                .gap_2()
                .child(Alert::error("open-error", text::error(error)))
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(text::error_details(error)),
                )
                .into_any_element(),
            Pane::Open(view) => view.clone().into_any_element(),
        }
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (background, foreground, border) = (theme.background, theme.foreground, theme.border);
        v_flex()
            .size_full()
            .bg(background)
            .text_color(foreground)
            .child(
                h_flex()
                    .flex_none()
                    .gap_2()
                    .p_2()
                    .border_b_1()
                    .border_color(border)
                    .child(div().flex_1().min_w_0().child(Input::new(&self.path)))
                    .child(
                        Button::new("open")
                            .primary()
                            .label(fl!("open-button"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let requested = this.path.read(cx).value().to_string();
                                this.open(requested, cx);
                            })),
                    ),
            )
            .child(div().flex_1().min_h_0().child(self.render_pane(cx)))
    }
}

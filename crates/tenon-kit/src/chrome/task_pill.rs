//! Running tasks: the pill in the title bar and its list.

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::progress::{Progress, ProgressCircle};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, Window, div, prelude::FluentBuilder as _,
};

use super::OnClick;
use crate::controls::{IconButton, Link};
use crate::foundations::text;
use crate::foundations::tokens::{height, icon, width};
use crate::icons::Ph;
use crate::menu::Popover;

/// One running task in the list: icon and title, its repository, a detail line (git's
/// phase) and a progress bar (indeterminate without a percentage), and Cancel.
#[derive(Clone, IntoElement)]
pub struct TaskRow {
    id: ElementId,
    title: SharedString,
    icon: Option<Ph>,
    repo: Option<SharedString>,
    on_repo: Option<OnClick>,
    detail: Option<SharedString>,
    percent: Option<u8>,
    percent_text: Option<SharedString>,
    cancel: Option<(SharedString, OnClick)>,
}

impl TaskRow {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            icon: None,
            repo: None,
            on_repo: None,
            detail: None,
            percent: None,
            percent_text: None,
            cancel: None,
        }
    }

    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The repository's name; with `on_click` it is a link to its tab.
    pub fn repo(
        mut self,
        name: impl Into<SharedString>,
        on_click: Option<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
    ) -> Self {
        self.repo = Some(name.into());
        self.on_repo = on_click.map(|handler| Rc::new(handler) as OnClick);
        self
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// 0 to 100, with its text ("34%") as the language writes it.
    pub fn progress(mut self, percent: u8, text: impl Into<SharedString>) -> Self {
        self.percent = Some(percent.min(100));
        self.percent_text = Some(text.into());
        self
    }

    /// The cancel button; `label` is its tooltip and accessible name.
    pub fn cancel(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.cancel = Some((label.into(), Rc::new(handler)));
        self
    }
}

impl RenderOnce for TaskRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let id = self.id;
        let cancel = self.cancel.map(|(label, handler)| {
            IconButton::new((id.clone(), "cancel".to_string()), Ph::X, label)
                .on_click(move |event, window, cx| handler(event, window, cx))
        });
        let repo = self.repo.map(|name| match self.on_repo {
            Some(handler) => Link::new((id.clone(), "repo".to_string()), name)
                .on_click(move |event, window, cx| handler(event, window, cx))
                .into_any_element(),
            None => div().flex_none().truncate().child(name).into_any_element(),
        });
        v_flex()
            .id(id.clone())
            .test_support()
            .role(Role::Group)
            .aria_label(self.title.clone())
            .px_3()
            .py_2()
            .gap_1()
            .border_t_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .gap_1p5()
                    .text_sm()
                    .when_some(self.icon, |this, glyph| {
                        this.child(
                            Icon::new(glyph)
                                .size(icon::SMALL)
                                .text_color(theme.muted_foreground),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_medium()
                            .child(self.title),
                    )
                    .when_some(self.percent_text, |this, text| {
                        this.child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(text),
                        )
                    })
                    .children(cancel),
            )
            .when(repo.is_some() || self.detail.is_some(), |this| {
                this.child(
                    // One under the other: a long repository name would cut off the detail,
                    // whose end says how much was sent and how fast.
                    v_flex()
                        .gap_0p5()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .when_some(repo, |this, repo| {
                            this.child(h_flex().min_w_0().child(repo))
                        })
                        .when_some(self.detail, |this, detail| {
                            this.child(div().w_full().truncate().child(detail))
                        }),
                )
            })
            .child(
                Progress::new((id, "progress".to_string()))
                    .xsmall()
                    .color(theme.primary)
                    .value(self.percent.map_or(0., f32::from))
                    .loading(self.percent.is_none()),
            )
    }
}

/// The popover's content: a header, then a row per task or a line saying nothing runs.
#[derive(Clone, IntoElement)]
pub struct TaskList {
    title: SharedString,
    empty: SharedString,
    rows: Vec<TaskRow>,
}

impl TaskList {
    /// `title` is the header ("Running tasks"), `empty` the line shown without rows.
    pub fn new(title: impl Into<SharedString>, empty: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            empty: empty.into(),
            rows: Vec::new(),
        }
    }

    pub fn row(mut self, row: TaskRow) -> Self {
        self.rows.push(row);
        self
    }
}

impl RenderOnce for TaskList {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .w(width::POPOVER_WIDE)
            .child(
                h_flex()
                    .h(height::CONTROL)
                    .px_3()
                    .text_xs()
                    .font_medium()
                    .text_color(theme.muted_foreground)
                    .child(self.title),
            )
            .when(self.rows.is_empty(), |this| {
                this.child(div().px_3().pb_3().child(text::muted(self.empty, cx)))
            })
            .children(self.rows)
    }
}

type OnOpenChange = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// The title bar's task indicator: a ring (or a check while idle) and a label such as
/// "2 tasks · 34%". With [`TaskPill::list`] a click opens the list in a popover.
#[derive(IntoElement)]
pub struct TaskPill {
    id: ElementId,
    label: SharedString,
    percent: Option<u8>,
    idle: bool,
    tooltip: Option<SharedString>,
    open: Option<bool>,
    on_open_change: Option<OnOpenChange>,
    list: Option<TaskList>,
}

impl TaskPill {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            percent: None,
            idle: false,
            tooltip: None,
            open: None,
            on_open_change: None,
            list: None,
        }
    }

    /// The ring's fill, 0 to 100; without it the ring spins.
    pub fn progress(mut self, percent: impl Into<Option<u8>>) -> Self {
        self.percent = percent.into();
        self
    }

    /// Nothing runs: a green check instead of the ring (the list is still open).
    pub fn idle(mut self, idle: bool) -> Self {
        self.idle = idle;
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    /// Controls whether the list is open.
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    pub fn on_open_change(
        mut self,
        handler: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_open_change = Some(Rc::new(handler));
        self
    }

    /// The list a click opens.
    pub fn list(mut self, list: TaskList) -> Self {
        self.list = Some(list);
        self
    }
}

impl RenderOnce for TaskPill {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let indicator: AnyElement = if self.idle {
            Icon::new(Ph::CheckCircle)
                .size(icon::SMALL)
                .text_color(theme.success)
                .into_any_element()
        } else {
            ProgressCircle::new((self.id.clone(), "ring".to_string()))
                .color(theme.primary)
                .value(self.percent.map_or(0., f32::from))
                .loading(self.percent.is_none())
                .size_3p5()
                .into_any_element()
        };
        let mut trigger = Button::new((self.id.clone(), "trigger".to_string()))
            .ghost()
            .xsmall()
            .accessibility_label(self.label.clone())
            .child(
                h_flex()
                    .gap_1p5()
                    .text_xs()
                    .child(indicator)
                    .child(self.label),
            );
        if let Some(tooltip) = self.tooltip {
            trigger = trigger.tooltip(tooltip);
        }
        let Some(list) = self.list else {
            return trigger.into_any_element();
        };
        let mut popover = Popover::new(self.id)
            .anchor(gpui_kit::Anchor::TopRight)
            .trigger(trigger)
            .p_0()
            .content(move |_, _, _| list.clone().into_any_element());
        if let Some(open) = self.open {
            popover = popover.open(open);
        }
        if let Some(handler) = self.on_open_change {
            popover = popover.on_open_change(move |open, window, cx| handler(*open, window, cx));
        }
        popover.into_any_element()
    }
}

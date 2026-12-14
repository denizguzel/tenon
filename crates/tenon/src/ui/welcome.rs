//! The welcome shown on the very first start, in place of the tabs: a greeting with the
//! ways to begin on the left and a drawing on the right, then a second step that sets
//! git's global `user.name` and `user.email` next to a preview of a commit made with them.
//! Also the drawing itself, which the empty Start page shows at its edges.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState},
    v_flex,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, EventEmitter, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, div, px, rems,
};
use tenon_backend::Router;

use super::icons::Ph;
use crate::i18n::fl;

const IDENTITY_KEYS: [&str; 2] = ["user.name", "user.email"];

/// How long the identity must stay unchanged before the preview's avatar follows it, so a
/// picture is not looked up for every letter typed.
const PREVIEW_DELAY: Duration = Duration::from_millis(500);

/// What the user chose to do first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Choice {
    Open,
    Clone,
    /// Only offered on Windows.
    #[cfg_attr(not(windows), allow(dead_code))]
    Wsl,
    Skip,
}

pub(super) enum WelcomeEvent {
    /// The welcome is over; `Choice` says what to show next.
    Done(Choice),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Greeting,
    Identity,
}

pub(super) struct WelcomeView {
    router: Arc<Router>,
    step: Step,
    choice: Choice,
    name: Entity<InputState>,
    email: Entity<InputState>,
    /// The global identity as read, to write only what was changed.
    loaded: [Option<String>; 2],
    /// The identity the preview's avatar is drawn for.
    shown: (String, String),
    _preview: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<WelcomeEvent> for WelcomeView {}

impl WelcomeView {
    pub(super) fn new(router: Arc<Router>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| {
            InputState::new(window, cx).placeholder(fl!("welcome-identity-name-placeholder"))
        });
        let email = cx.new(|cx| {
            InputState::new(window, cx).placeholder(fl!("welcome-identity-email-placeholder"))
        });
        let follow = |input: &Entity<InputState>, cx: &mut Context<Self>| {
            cx.subscribe(input, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.identity_edited(cx);
                }
            })
        };
        let subscriptions = vec![follow(&name, cx), follow(&email, cx)];
        let this = Self {
            router,
            step: Step::Greeting,
            choice: Choice::Skip,
            name,
            email,
            loaded: [None, None],
            shown: Default::default(),
            _preview: Task::ready(()),
            _subscriptions: subscriptions,
        };
        this.load_identity(window, cx);
        this
    }

    /// Fills the inputs with the global identity, read off the UI thread.
    fn load_identity(&self, window: &mut Window, cx: &mut Context<Self>) {
        let router = Arc::clone(&self.router);
        cx.spawn_in(window, async move |this, cx| {
            let keys = IDENTITY_KEYS.map(str::to_owned).to_vec();
            let result = cx
                .background_spawn(async move { router.environment(None)?.global_config(keys) })
                .await;
            let values = match result {
                Ok(values) => values,
                Err(error) => {
                    tracing::warn!("cannot read the global git identity: {error}");
                    return;
                }
            };
            let loaded = IDENTITY_KEYS.map(|key| {
                values
                    .iter()
                    .find(|value| value.key == key)
                    .and_then(|value| value.effective.clone())
            });
            let _ = this.update_in(cx, |this, window, cx| {
                for (input, value) in [(&this.name, &loaded[0]), (&this.email, &loaded[1])] {
                    // What was typed while git answered stays.
                    if let Some(value) = value
                        && input.read(cx).value().is_empty()
                    {
                        let value = value.clone();
                        input.update(cx, |input, cx| input.set_value(value, window, cx));
                    }
                }
                this.shown = this.identity(cx);
                this.loaded = loaded;
                cx.notify();
            });
        })
        .detach();
    }

    fn identity(&self, cx: &App) -> (String, String) {
        let text = |input: &Entity<InputState>| input.read(cx).value().trim().to_owned();
        (text(&self.name), text(&self.email))
    }

    fn identity_edited(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        self._preview = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PREVIEW_DELAY).await;
            let _ = this.update(cx, |this, cx| {
                this.shown = this.identity(cx);
                cx.notify();
            });
        });
    }

    fn choose(&mut self, choice: Choice, cx: &mut Context<Self>) {
        self.choice = choice;
        if choice == Choice::Skip {
            cx.emit(WelcomeEvent::Done(choice));
        } else {
            self.step = Step::Identity;
            cx.notify();
        }
    }

    /// Writes the identity where it was changed (an emptied field is left as it was),
    /// then ends the welcome.
    fn finish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (name, email) = self.identity(cx);
        let changes: Vec<(String, String)> = IDENTITY_KEYS
            .iter()
            .zip([name, email])
            .zip(&self.loaded)
            .filter(|((_, value), loaded)| !value.is_empty() && loaded.as_ref() != Some(value))
            .map(|((key, value), _)| ((*key).to_owned(), value))
            .collect();
        if !changes.is_empty() {
            let router = Arc::clone(&self.router);
            window
                .spawn(cx, async move |cx| {
                    let result = cx
                        .background_spawn(async move {
                            let backend = router.environment(None)?;
                            for (key, value) in changes {
                                backend.set_global_config(key, Some(value))?;
                            }
                            Ok::<_, tenon_model::Error>(())
                        })
                        .await;
                    if let Err(error) = result {
                        let _ = cx.update(|window, cx| {
                            use gpui_kit::component::WindowExt as _;
                            window.push_notification(
                                super::toast::error(crate::text::error(&error))
                                    .title(fl!("preferences-identity-failed")),
                                cx,
                            );
                        });
                    }
                })
                .detach();
        }
        cx.emit(WelcomeEvent::Done(self.choice));
    }

    fn render_greeting(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let mut choices = vec![
            (
                "welcome-open",
                Choice::Open,
                Ph::FolderOpen,
                fl!("welcome-first-open"),
                fl!("welcome-first-open-hint"),
            ),
            (
                "welcome-clone",
                Choice::Clone,
                Ph::DownloadSimple,
                fl!("welcome-first-clone"),
                fl!("welcome-first-clone-hint"),
            ),
        ];
        if cfg!(windows) {
            choices.push((
                "welcome-wsl",
                Choice::Wsl,
                Ph::TerminalWindow,
                fl!("welcome-first-wsl"),
                fl!("welcome-first-wsl-hint"),
            ));
        }
        let rows = choices.into_iter().map(|(id, choice, icon, title, hint)| {
            h_flex()
                .id(id)
                .test_support()
                .role(Role::Button)
                .aria_label(title.clone())
                .cursor_pointer()
                .gap_3()
                .p_3()
                .rounded(theme.radius_lg)
                .border_1()
                .border_color(theme.border)
                .hover(|this| {
                    this.border_color(theme.primary)
                        .bg(theme.primary.opacity(0.06))
                })
                .child(tile(icon, &theme))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(div().font_medium().child(title))
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(hint),
                        ),
                )
                .child(
                    Icon::new(Ph::CaretRight)
                        .small()
                        .text_color(theme.muted_foreground),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.choose(choice, cx)))
        });
        v_flex()
            .w(rems(27.))
            .gap_8()
            .child(
                v_flex()
                    .gap_3()
                    .child(gpui_kit::img(super::icons::APP_ICON).size_12())
                    .child(
                        div()
                            .text_3xl()
                            .font_semibold()
                            .child(fl!("welcome-first-title")),
                    )
                    .child(
                        div()
                            .text_color(theme.muted_foreground)
                            .child(fl!("welcome-first-lead")),
                    ),
            )
            .child(v_flex().gap_2().children(rows))
            .child(
                h_flex().child(
                    Button::new("welcome-skip")
                        .ghost()
                        .small()
                        .label(fl!("welcome-first-skip"))
                        .on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.choose(Choice::Skip, cx)
                            }),
                        ),
                ),
            )
            .into_any_element()
    }

    fn render_identity(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let field = |label: String, input: &Entity<InputState>| {
            v_flex()
                .gap_1()
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(label),
                )
                .child(Input::new(input))
        };
        v_flex()
            .w(rems(27.))
            .gap_8()
            .child(
                v_flex()
                    .gap_3()
                    .child(
                        div()
                            .text_xs()
                            .font_medium()
                            .text_color(theme.primary)
                            .child(fl!("welcome-step", step = 2, count = 2)),
                    )
                    .child(
                        div()
                            .text_3xl()
                            .font_semibold()
                            .child(fl!("welcome-identity-title")),
                    )
                    .child(
                        div()
                            .text_color(theme.muted_foreground)
                            .child(fl!("welcome-identity-lead")),
                    ),
            )
            .child(
                v_flex()
                    .gap_4()
                    .child(field(fl!("welcome-identity-name"), &self.name))
                    .child(field(fl!("welcome-identity-email"), &self.email))
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(fl!("welcome-identity-later")),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("welcome-continue")
                            .primary()
                            .label(fl!("welcome-continue"))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.finish(window, cx)
                            })),
                    )
                    .child(
                        Button::new("welcome-back")
                            .ghost()
                            .label(fl!("welcome-back"))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.step = Step::Greeting;
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    /// The commit list with one commit by the identity being typed on top.
    fn render_preview(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (name, _) = self.identity(cx);
        let name = if name.is_empty() {
            fl!("welcome-identity-name-placeholder")
        } else {
            name
        };
        let (shown_name, shown_email) = self.shown.clone();
        let avatar = super::avatars::avatar(&shown_name, &shown_email, px(22.), cx);
        let own = h_flex()
            .h(ROW)
            .gap_3()
            .child(lanes(0, &[(Lane::Start, theme.primary)], &theme))
            .child(avatar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .font_medium()
                    .child(fl!("welcome-identity-subject")),
            )
            .child(
                div()
                    .flex_none()
                    .max_w(px(150.))
                    .truncate()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(name),
            )
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(fl!("welcome-identity-now")),
            );
        let older = [0.72, 0.5, 0.64, 0.42].into_iter().map(|width| {
            placeholder_row(
                lanes(0, &[(Lane::Through, theme.primary)], &theme),
                width,
                &theme,
            )
        });
        v_flex()
            .gap_3()
            .child(
                div()
                    .text_xs()
                    .font_medium()
                    .text_color(theme.muted_foreground)
                    .child(fl!("welcome-identity-preview")),
            )
            .child(frame(
                v_flex().child(own).children(older).into_any_element(),
                px(460.),
                &theme,
            ))
            .into_any_element()
    }
}

impl Render for WelcomeView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let (left, right) = match self.step {
            Step::Greeting => (self.render_greeting(cx), graph_art(px(420.), cx)),
            Step::Identity => (self.render_identity(cx), self.render_preview(cx)),
        };
        h_flex()
            .size_full()
            .child(
                v_flex()
                    .flex_1()
                    .h_full()
                    .items_center()
                    .justify_center()
                    .p_8()
                    .child(left),
            )
            .child(
                v_flex()
                    .flex_1()
                    .h_full()
                    .items_center()
                    .justify_center()
                    .p_8()
                    .border_l_1()
                    .border_color(theme.border)
                    .bg(theme.sidebar)
                    .overflow_hidden()
                    .child(right),
            )
    }
}

/// An icon on a tinted square.
pub(super) fn tile(icon: Ph, theme: &gpui_kit::component::Theme) -> impl IntoElement + use<> {
    div()
        .flex_none()
        .size_10()
        .rounded(theme.radius_lg)
        .bg(theme.primary.opacity(0.15))
        .flex()
        .items_center()
        .justify_center()
        .child(Icon::new(icon).size_5().text_color(theme.primary))
}

const ROW: gpui_kit::Pixels = px(34.);
const LANE: f32 = 18.;
const DOT: f32 = 10.;

/// What a lane does in one row of the drawn graph.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lane {
    /// Runs through the row.
    Through,
    /// Its newest commit: nothing above.
    Start,
    /// Leaves the lane to its left in this row: nothing below, an elbow down to it.
    Split,
}

/// The graph cell of a row: the lines of its lanes and the dot of the commit in lane
/// `commit`.
fn lanes(
    commit: usize,
    lanes: &[(Lane, Hsla)],
    theme: &gpui_kit::component::Theme,
) -> impl IntoElement + use<> {
    let x = |lane: usize| 8. + lane as f32 * LANE;
    let half = ROW / 2.;
    let mut cell = div()
        .relative()
        .flex_none()
        .h(ROW)
        .w(px(x(lanes.len().max(2) - 1) + 12.));
    for (ix, (kind, color)) in lanes.iter().enumerate() {
        let line = div().absolute().left(px(x(ix) - 1.)).w(px(2.)).bg(*color);
        cell = cell.child(match kind {
            Lane::Through => line.top_0().bottom_0(),
            Lane::Start => line.top(half).bottom_0(),
            Lane::Split => line.top_0().h(half - px(6.)),
        });
        if *kind == Lane::Split && ix > 0 {
            // From the lane down and left to the commit it grew from.
            cell = cell.child(
                div()
                    .absolute()
                    .left(px(x(ix - 1)))
                    .top(half - px(8.))
                    .w(px(LANE + 1.))
                    .h(px(9.))
                    .border_r_2()
                    .border_b_2()
                    .rounded_br(px(8.))
                    .border_color(*color),
            );
        }
    }
    let color = lanes.get(commit).map_or(theme.primary, |(_, color)| *color);
    cell.child(
        div()
            .absolute()
            .left(px(x(commit) - DOT / 2.))
            .top(half - px(DOT / 2.))
            .size(px(DOT))
            .rounded_full()
            .bg(color)
            .border_2()
            .border_color(theme.background),
    )
}

/// A commit row with bars where its text would be; `width` is the subject's, 0..1.
fn placeholder_row<G: IntoElement>(
    graph: G,
    width: f32,
    theme: &gpui_kit::component::Theme,
) -> impl IntoElement + use<G> {
    let bar = |width: f32, strength: f32| {
        div()
            .flex_none()
            .h(px(8.))
            .w(px(width))
            .rounded_full()
            .bg(theme.foreground.opacity(strength))
    };
    h_flex()
        .h(ROW)
        .gap_3()
        .child(graph)
        .child(
            div()
                .flex_none()
                .size(px(18.))
                .rounded_full()
                .bg(theme.foreground.opacity(0.1)),
        )
        .child(div().flex_1().child(bar(230. * width, 0.16)))
        .child(bar(54., 0.09))
        .child(bar(30., 0.07))
}

/// A window-like card around `content`.
fn frame(
    content: AnyElement,
    width: gpui_kit::Pixels,
    theme: &gpui_kit::component::Theme,
) -> impl IntoElement + use<> {
    let knob = || {
        div()
            .size(px(9.))
            .rounded_full()
            .bg(theme.foreground.opacity(0.14))
    };
    v_flex()
        .flex_none()
        .w(width)
        .rounded(theme.radius_lg)
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .shadow_lg()
        .overflow_hidden()
        .child(
            h_flex()
                .h_8()
                .px_3()
                .gap_1p5()
                .border_b_1()
                .border_color(theme.border)
                .child(knob())
                .child(knob())
                .child(knob()),
        )
        .child(div().px_3().py_2().child(content))
}

/// A row of the drawing: the commit's lane, what each lane does there, the subject's width.
type ArtRow<'a> = (usize, &'a [(Lane, Hsla)], f32);

/// A drawing of a commit graph with a branch that was merged, in the theme's colors and
/// without any text.
pub(super) fn graph_art(width: gpui_kit::Pixels, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (main, side) = (theme.primary, theme.blue);
    use Lane::{Split, Start, Through};
    // Newest first.
    let rows: [ArtRow; 7] = [
        (0, &[(Start, main)], 0.62),
        (1, &[(Through, main), (Start, side)], 0.46),
        (1, &[(Through, main), (Through, side)], 0.7),
        (0, &[(Through, main), (Through, side)], 0.54),
        (1, &[(Through, main), (Split, side)], 0.4),
        (0, &[(Through, main)], 0.66),
        (0, &[(Through, main)], 0.5),
    ];
    let rows = rows
        .into_iter()
        .map(|(commit, kinds, width)| placeholder_row(lanes(commit, kinds, theme), width, theme));
    frame(v_flex().children(rows).into_any_element(), width, theme).into_any_element()
}

//! Notifications: a stack in the window's bottom right corner, drawn with tenon-kit's
//! `ToastStack`, above the dialogs. Here are the plumbing it leaves to the app: the queue,
//! merging a notification that comes again into the one already shown, the timers (held
//! while the pointer is over the stack or it is open) and the window each stack belongs
//! to. Anything that says something pushes a [`Toast`] with [`ToastExt::push_toast`].

use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::{
    AnyElement, App, Context, Entity, IntoElement as _, ParentElement as _, Pixels, Render,
    SharedString, Styled as _, Task, WeakEntity, Window, WindowId, div, px,
};
use tenon_kit::controls::ActionButton;
use tenon_kit::feedback::{ENTER_DURATION, EXIT_DURATION, Kind, ToastStack};
use tenon_kit::foundations::tokens::height;

use crate::i18n::fl;

/// How long a notification that hides by itself stays.
const HIDE_AFTER: Duration = Duration::from_secs(5);
/// How long the notifications stay at least once the pointer leaves the stack or it
/// closes, so they do not vanish the moment they are let go.
const LINGER: Duration = Duration::from_secs(2);
/// The most notifications kept; older ones go first.
const MAX_KEPT: usize = 50;
/// Between the stack and the window's edges (and the status bar).
const MARGIN: f32 = 12.;

/// What a notification's button does; the notification closes after it.
type ToastAction = Rc<dyn Fn(&mut Window, &mut App)>;

/// A notification being built; [`ToastExt::push_toast`] shows it.
pub(super) struct Toast {
    kind: Kind,
    title: Option<SharedString>,
    message: SharedString,
    autohide: bool,
    actions: Vec<(SharedString, ToastAction)>,
    key: Option<&'static str>,
}

pub(super) fn success(message: impl Into<SharedString>) -> Toast {
    Toast::new(Kind::Success, message)
}

pub(super) fn warning(message: impl Into<SharedString>) -> Toast {
    Toast::new(Kind::Warning, message)
}

pub(super) fn error(message: impl Into<SharedString>) -> Toast {
    Toast::new(Kind::Danger, message)
}

/// A failed operation: what went wrong as the title, why and what to do below. Stopping
/// at conflicts is a step to take rather than an error, so it is a warning. Stays until
/// closed.
pub(super) fn failure(error: &tenon_model::Error) -> Toast {
    let (title, text) = crate::text::error_parts(error);
    let conflicts = matches!(
        &error.kind,
        tenon_model::ErrorKind::GitFailed {
            reason: tenon_model::GitFailure::Conflicts { .. },
            ..
        }
    );
    let kind = if conflicts {
        Kind::Warning
    } else {
        Kind::Danger
    };
    Toast::new(kind, text).title(title).autohide(false)
}

/// A push that was rejected because the branch's history was rewritten since it was
/// pushed. The caller adds the button that forces it.
pub(super) fn push_rewritten() -> Toast {
    Toast::new(Kind::Warning, fl!("push-rewritten"))
        .title(fl!("git-failure-rejected-title"))
        .autohide(false)
}

impl Toast {
    fn new(kind: Kind, message: impl Into<SharedString>) -> Self {
        Self {
            kind,
            title: None,
            message: message.into(),
            autohide: true,
            actions: Vec::new(),
            key: None,
        }
    }

    /// A button under the message ("Undo", "Pull"); clicking it closes the notification.
    /// A notification with a button stays until it is used or closed.
    pub(super) fn action(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.actions.push((label.into(), Rc::new(handler)));
        self.autohide = false;
        self
    }

    pub(super) fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub(super) fn autohide(mut self, autohide: bool) -> Self {
        self.autohide = autohide;
        self
    }

    /// Replaces the notification shown with the same key instead of joining the stack
    /// ("Copied" says only what was copied last).
    pub(super) fn key(mut self, key: &'static str) -> Self {
        self.key = Some(key);
        self
    }

    /// Whether `other` comes again as this one: merged into it, with a count.
    fn same_as(&self, other: &Toast) -> bool {
        match (self.key, other.key) {
            (Some(a), Some(b)) => a == b,
            (None, None) => {
                self.kind == other.kind
                    && self.title == other.title
                    && self.message == other.message
                    && self.actions.is_empty()
                    && other.actions.is_empty()
            }
            _ => false,
        }
    }
}

/// A plain sentence, said as information.
impl From<String> for Toast {
    fn from(message: String) -> Self {
        Toast::new(Kind::Info, message)
    }
}

impl From<SharedString> for Toast {
    fn from(message: SharedString) -> Self {
        Toast::new(Kind::Info, message)
    }
}

/// Showing a notification in a window.
pub(super) trait ToastExt {
    fn push_toast(&mut self, toast: impl Into<Toast>, cx: &mut App);
}

impl ToastExt for Window {
    fn push_toast(&mut self, toast: impl Into<Toast>, cx: &mut App) {
        let toast = toast.into();
        let id = self.window_handle().window_id();
        let stack = cx
            .try_global::<Stacks>()
            .and_then(|stacks| stacks.0.get(&id))
            .and_then(WeakEntity::upgrade);
        match stack {
            Some(stack) => stack.update(cx, |stack, cx| stack.push(toast, cx)),
            None => tracing::warn!(
                "no notification stack in this window for {:?}",
                toast.title.as_ref().unwrap_or(&toast.message)
            ),
        }
    }
}

/// The stack of each window, for [`ToastExt::push_toast`].
#[derive(Default)]
struct Stacks(HashMap<WindowId, WeakEntity<Toasts>>);

impl gpui_kit::Global for Stacks {}

struct Entry {
    id: u64,
    toast: Toast,
    /// How many times it came.
    repeat: usize,
    /// When it hides by itself, if it does.
    hide_at: Option<Instant>,
    /// When it was pushed: it slides in while that is recent.
    pushed_at: Instant,
    /// On its way out, dropped once its motion is over.
    leaving: bool,
}

/// A window's notifications. Its view is the stack, placed above everything else by the
/// workspace.
pub(super) struct Toasts {
    /// Oldest first.
    entries: Vec<Entry>,
    next_id: u64,
    /// Every notification is listed in one card.
    expanded: bool,
    /// The pointer is over the stack.
    hovered: bool,
    /// What stays free between the status bar and the stack (the commit box).
    floor: Pixels,
    _timer: Task<()>,
}

impl Toasts {
    /// The stack of `window`, which [`ToastExt::push_toast`] then finds.
    pub(super) fn new(window: &Window, cx: &mut Context<Self>) -> Self {
        let id = window.window_handle().window_id();
        let weak = cx.entity().downgrade();
        cx.default_global::<Stacks>().0.insert(id, weak);
        Self {
            entries: Vec::new(),
            next_id: 0,
            expanded: false,
            hovered: false,
            floor: Pixels::ZERO,
            _timer: Task::ready(()),
        }
    }

    /// Keeps `floor` free above the status bar.
    pub(super) fn set_floor(&mut self, floor: Pixels, cx: &mut Context<Self>) {
        if self.floor != floor {
            self.floor = floor;
            cx.notify();
        }
    }

    fn push(&mut self, toast: Toast, cx: &mut Context<Self>) {
        // One that comes again moves to the front with a count instead of stacking up.
        let repeat = match self
            .entries
            .iter()
            .position(|entry| !entry.leaving && entry.toast.same_as(&toast))
        {
            Some(ix) => {
                let earlier = self.entries.remove(ix);
                if toast.key.is_some() {
                    1
                } else {
                    earlier.repeat + 1
                }
            }
            None => 1,
        };
        self.next_id += 1;
        self.entries.push(Entry {
            id: self.next_id,
            hide_at: toast.autohide.then(|| Instant::now() + HIDE_AFTER),
            pushed_at: Instant::now(),
            leaving: false,
            toast,
            repeat,
        });
        if self.entries.len() > MAX_KEPT {
            let extra = self.entries.len() - MAX_KEPT;
            self.entries.drain(..extra);
        }
        self.schedule(cx);
        cx.notify();
    }

    fn remove(&mut self, id: u64, cx: &mut Context<Self>) {
        self.leave(|entry| entry.id == id, cx);
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        self.leave(|_| true, cx);
    }

    /// Sends the notifications `which` picks on their way out, and drops them once they
    /// are gone from view.
    fn leave(&mut self, which: impl Fn(&Entry) -> bool, cx: &mut Context<Self>) {
        let mut ids = Vec::new();
        for entry in self.entries.iter_mut().filter(|e| !e.leaving && which(e)) {
            entry.leaving = true;
            entry.hide_at = None;
            ids.push(entry.id);
        }
        if ids.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(EXIT_DURATION).await;
            let _ = this.update(cx, |this, cx| {
                this.entries.retain(|entry| !ids.contains(&entry.id));
                if this.entries.is_empty() {
                    // The stack is gone from under the pointer, which no longer leaves it.
                    this.hovered = false;
                }
                this.schedule(cx);
                cx.notify();
            });
        })
        .detach();
        self.after_removal(cx);
    }

    /// The notifications not on their way out.
    fn live(&self) -> usize {
        self.entries.iter().filter(|entry| !entry.leaving).count()
    }

    fn after_removal(&mut self, cx: &mut Context<Self>) {
        if self.live() < 2 && self.expanded {
            self.set_expanded(false, cx);
        }
        if self.entries.is_empty() {
            // The stack is gone from under the pointer, which no longer leaves it.
            self.hovered = false;
        }
        self.schedule(cx);
        cx.notify();
    }

    fn set_expanded(&mut self, expanded: bool, cx: &mut Context<Self>) {
        let held = self.held();
        self.expanded = expanded;
        self.held_changed(held, cx);
        cx.notify();
    }

    fn set_hovered(&mut self, hovered: bool, cx: &mut Context<Self>) {
        let held = self.held();
        self.hovered = hovered;
        self.held_changed(held, cx);
    }

    /// The timers wait while the stack is looked at.
    fn held(&self) -> bool {
        self.hovered || self.expanded
    }

    /// Once let go, the notifications stay a little longer before they hide.
    fn held_changed(&mut self, was_held: bool, cx: &mut Context<Self>) {
        if was_held && !self.held() {
            let earliest = Instant::now() + LINGER;
            for hide_at in self.entries.iter_mut().filter_map(|e| e.hide_at.as_mut()) {
                *hide_at = (*hide_at).max(earliest);
            }
        }
        self.schedule(cx);
    }

    /// Wakes up when the next notification is due to hide; not while held.
    fn schedule(&mut self, cx: &mut Context<Self>) {
        let next = self.entries.iter().filter_map(|entry| entry.hide_at).min();
        let Some(next) = next.filter(|_| !self.held()) else {
            self._timer = Task::ready(());
            return;
        };
        let wait = next.saturating_duration_since(Instant::now());
        self._timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |this, cx| this.expire(cx));
        });
    }

    fn expire(&mut self, cx: &mut Context<Self>) {
        if self.held() {
            return;
        }
        let now = Instant::now();
        let due = |entry: &Entry| entry.hide_at.is_some_and(|hide_at| hide_at <= now);
        if self.entries.iter().any(due) {
            self.leave(due, cx);
        } else {
            self.schedule(cx);
        }
    }

    fn card(&self, entry: &Entry, stack: &Entity<Self>) -> tenon_kit::feedback::Toast {
        let id = entry.id;
        let toast = &entry.toast;
        let close = stack.clone();
        let mut card = tenon_kit::feedback::Toast::new(("toast", id as usize), toast.kind)
            .repeat(entry.repeat)
            .arriving(entry.pushed_at.elapsed() < ENTER_DURATION)
            .leaving(entry.leaving)
            .on_close(fl!("dialog-close"), move |_, _, cx| {
                close.update(cx, |stack, cx| stack.remove(id, cx));
            });
        if let Some(title) = &toast.title {
            card = card.title(title.clone());
        }
        if !toast.message.is_empty() {
            card = card.message(toast.message.clone());
        }
        for (ix, (label, handler)) in toast.actions.iter().enumerate() {
            let (handler, stack) = (handler.clone(), stack.clone());
            card = card.action(
                ActionButton::new(("toast-action", ix), label.clone())
                    .small()
                    .on_click(move |_, window, cx| {
                        handler(window, cx);
                        stack.update(cx, |stack, cx| stack.remove(id, cx));
                    }),
            );
        }
        card
    }
}

impl Render for Toasts {
    fn render(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        if self.entries.is_empty() {
            return div().into_any_element();
        }
        let stack = cx.entity();
        let cards = self
            .entries
            .iter()
            .map(|entry| self.card(entry, &stack))
            .collect();
        let bottom = height::STATUS_BAR.to_pixels(window.rem_size()) + self.floor + px(MARGIN);
        // Below the title bar and the tab strip, whatever the window's height.
        let room = (window.viewport_size().height - bottom - px(96.)).max(px(120.));
        let (expand, collapse, clear, hover) =
            (stack.clone(), stack.clone(), stack.clone(), stack.clone());
        let toasts: AnyElement = ToastStack::new("toasts", cards)
            .expanded(self.expanded)
            .max_height(room)
            .summary(fl!("toasts-count", count = self.live()))
            .on_expand(fl!("toasts-show-all"), move |_, _, cx| {
                expand.update(cx, |stack, cx| stack.set_expanded(true, cx));
            })
            .on_collapse(fl!("toasts-collapse"), move |_, _, cx| {
                collapse.update(cx, |stack, cx| stack.set_expanded(false, cx));
            })
            .on_clear(fl!("toasts-clear-all"), move |_, _, cx| {
                clear.update(cx, |stack, cx| stack.clear(cx));
            })
            .on_hover(move |hovered, _, cx| {
                hover.update(cx, |stack, cx| stack.set_hovered(*hovered, cx));
            })
            .into_any_element();
        div()
            .absolute()
            .bottom(bottom)
            .right(px(MARGIN))
            .child(toasts)
            .into_any_element()
    }
}

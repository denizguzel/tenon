//! A foldable section with a size and a copy button.

use std::rc::Rc;

use gpui_kit::TestSupportExt as _;
use gpui_kit::base::actions::Confirm;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement, RenderOnce,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};

use crate::controls::IconButton;
use crate::foundations::tokens::{height, icon};
use crate::foundations::{CountKind, CountPill, Tone};
use crate::icons::Ph;
use crate::theme::TenonColors;

type ToggleHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;
type CopyHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// Where a [`FoldSection`] sits in a stack of sections drawn as one bordered box: the first
/// has rounded top corners, the last rounded bottom corners, and each draws its own top
/// hairline, so the stack needs no container.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FoldEdge {
    /// Alone: a box of its own.
    #[default]
    Only,
    First,
    Middle,
    Last,
}

struct CopyAction {
    label: SharedString,
    copied: bool,
    handler: CopyHandler,
}

/// A row that folds: a caret, an icon, the name, a count, then a size note and a copy button
/// at the end, with its content below when open. The whole header toggles; the copy button
/// copies the section without toggling it.
///
/// A request's sections are a stack of these ([`FoldEdge`]): System prompt, Staged diff
/// (~340 tokens), Left out (3). The caller keeps whether each is open
/// ([`Self::open`], [`Self::on_toggle`]) and what was copied ([`Self::copy`] with
/// `copied`). The header is a button with the section's name and its expanded state, so
/// the driver and screen readers find it; the content goes in with `.child(..)`.
#[derive(IntoElement)]
pub struct FoldSection {
    id: ElementId,
    title: SharedString,
    icon: Option<Ph>,
    tone: Tone,
    count: Option<usize>,
    note: Option<SharedString>,
    open: bool,
    edge: FoldEdge,
    copy: Option<CopyAction>,
    on_toggle: Option<ToggleHandler>,
    body: Vec<AnyElement>,
}

impl FoldSection {
    /// `title` is also the header's accessible name.
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            icon: None,
            tone: Tone::Muted,
            count: None,
            note: None,
            open: false,
            edge: FoldEdge::default(),
            copy: None,
            on_toggle: None,
            body: Vec::new(),
        }
    }

    /// An icon before the name, in the muted tone unless [`Self::tone`] says otherwise.
    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The icon's meaning: [`Tone::Warning`] for a section about what was held back.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// How many things the section holds, on a pill after the name; 0 shows nothing.
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }

    /// A muted note at the end, before the copy button ("~340 tokens", "not in the request").
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn edge(mut self, edge: FoldEdge) -> Self {
        self.edge = edge;
        self
    }

    /// A copy button at the end; `label` is its tooltip and accessible name. `copied` shows
    /// a check instead of the copy icon (the app turns it off again after a moment).
    pub fn copy(
        mut self,
        label: impl Into<SharedString>,
        copied: bool,
        on_copy: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.copy = Some(CopyAction {
            label: label.into(),
            copied,
            handler: Rc::new(on_copy),
        });
        self
    }

    /// Called with whether the section is open after a click on the header.
    pub fn on_toggle(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }
}

impl ParentElement for FoldSection {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.body.extend(elements);
    }
}

impl RenderOnce for FoldSection {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // The header takes Tab, then Enter or Space.
        let focus = window
            .use_keyed_state((self.id.clone(), "focus"), cx, |_, cx| {
                cx.focus_handle().tab_stop(true)
            })
            .read(cx)
            .clone();
        let focus_visible = focus.is_focused(window) && window.last_input_was_keyboard();
        let theme = cx.theme();
        let ring = theme.ring;
        let (border, hover, muted, radius) = (
            theme.border,
            theme.list_hover,
            theme.muted_foreground,
            theme.radius_lg,
        );
        let well = TenonColors::of(theme).well;
        let tone_color = self.tone.color(theme);
        let (open, id) = (self.open, self.id.clone());
        let on_toggle = self.on_toggle;
        let header = h_flex()
            .id((id.clone(), "header"))
            .test_support()
            .role(Role::Button)
            .aria_label(self.title.clone())
            .aria_expanded(open)
            .w_full()
            .h(height::CONTROL)
            .px_2()
            .gap_2()
            .items_center()
            .cursor_pointer()
            .track_focus(&focus)
            .border_1()
            .border_color(gpui_kit::transparent_black())
            .when(focus_visible, |this| this.border_color(ring))
            .hover(move |style| style.bg(hover))
            .when_some(on_toggle, |this, handler| {
                let confirm = handler.clone();
                this.on_click(move |_, window, cx| handler(!open, window, cx))
                    // In a dialog, Enter is its confirm action: the focused header takes it.
                    .on_action(move |_: &Confirm, window, cx| confirm(!open, window, cx))
            })
            .child(
                Icon::new(if open { Ph::CaretDown } else { Ph::CaretRight })
                    .size(icon::BADGE)
                    .text_color(muted),
            )
            .when_some(self.icon, |this, glyph| {
                this.child(Icon::new(glyph).size(icon::DEFAULT).text_color(tone_color))
            })
            .child(div().text_sm().font_semibold().child(self.title))
            .when_some(self.count.filter(|count| *count > 0), |this, count| {
                this.child(CountPill::new(count).kind(CountKind::Tab))
            })
            .child(div().flex_1())
            .when_some(self.note, |this, note| {
                this.child(div().flex_none().text_xs().text_color(muted).child(note))
            })
            .when_some(self.copy, |this, copy| {
                let handler = copy.handler;
                this.child(
                    IconButton::new(
                        (id.clone(), "copy"),
                        if copy.copied { Ph::Check } else { Ph::Copy },
                        copy.label,
                    )
                    .stop_propagation()
                    .on_click(move |_, window, cx| handler(window, cx)),
                )
            });
        let (top, bottom) = match self.edge {
            FoldEdge::Only => (true, true),
            FoldEdge::First | FoldEdge::Middle => (true, false),
            FoldEdge::Last => (true, true),
        };
        let rounded_top = matches!(self.edge, FoldEdge::Only | FoldEdge::First);
        let rounded_bottom = matches!(self.edge, FoldEdge::Only | FoldEdge::Last);
        v_flex()
            .id(id)
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .bg(theme.background)
            .border_color(border)
            .border_x_1()
            .when(top, |this| this.border_t_1())
            .when(bottom, |this| this.border_b_1())
            .when(rounded_top, |this| this.rounded_t(radius))
            .when(rounded_bottom, |this| this.rounded_b(radius))
            .child(header)
            .when(open && !self.body.is_empty(), |this| {
                this.child(
                    v_flex()
                        .w_full()
                        .min_w_0()
                        .p_2p5()
                        .border_t_1()
                        .border_color(border)
                        .bg(well)
                        .children(self.body),
                )
            })
    }
}

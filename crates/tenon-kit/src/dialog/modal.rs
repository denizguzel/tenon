//! The large modal layout.

use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::ButtonVariants as _,
    dialog::{Dialog, DialogClose},
    h_flex,
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::{
    AnyElement, App, InteractiveElement as _, IntoElement, ParentElement, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled, Window, div,
    prelude::FluentBuilder as _,
};

use crate::foundations::text;
use crate::foundations::tokens::radius;
use crate::icons::Ph;
use crate::theme::zoomed;

/// The layout of a settings modal such as Preferences: a fixed 760 by 560 at 100% zoom
/// (smaller when the window is), rounded like a dialog, on the `sidebar` surface for the nav
/// and `popover` for the page. It never changes height between pages: the content scrolls.
///
/// ```text
/// +--------------------------------------------------+
/// | Title                     Changes apply at once [x]|  header, 40 px, hairline under it
/// |----------+---------------------------------------|
/// | [search] | Page title   hint                      |
/// | General  | Group                                  |
/// | Appearan | Row ..................... [control]    |  nav (never scrolls)  |  content
/// | ...      |                                        |  (scrolls)
/// | -------- |                                        |
/// | This repo|                                        |
/// |----------+---------------------------------------|
/// | (i) Tenon switches to Türkçe ... [Later] [Restart]|  optional strip
/// +--------------------------------------------------+
/// ```
///
/// The pieces: a [`crate::navigation::SettingsNav`] for [`Self::nav`] (with a
/// [`crate::controls::SearchField`] in it), a [`crate::setting::SettingsPage`] per page as
/// the content, and a [`crate::feedback::Banner`] with
/// [`crate::feedback::BannerPlacement::DialogBottom`] for the strip.
///
/// Open it with [`Self::configure`], which strips gpui-kit's padding and close button, then
/// give the shell to the dialog as its only child:
///
/// ```ignore
/// window.open_dialog(cx, |dialog, _, cx| {
///     ModalShell::configure(dialog, cx).child(
///         ModalShell::new("Preferences", "Close").nav(nav).child(page),
///     )
/// });
/// ```
///
/// Children are the scrolling content.
#[derive(IntoElement)]
pub struct ModalShell {
    title: SharedString,
    close_label: SharedString,
    hint: Option<SharedString>,
    nav: Option<AnyElement>,
    strip: Option<AnyElement>,
    children: Vec<AnyElement>,
    height: f32,
    closable: bool,
    scroll_key: u64,
}

impl ModalShell {
    /// A shell titled `title`; `close_label` is the close button's tooltip and accessible
    /// label.
    pub fn new(title: impl Into<SharedString>, close_label: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            close_label: close_label.into(),
            hint: None,
            nav: None,
            strip: None,
            children: Vec::new(),
            height: Self::HEIGHT,
            closable: true,
            scroll_key: 0,
        }
    }

    /// The shell's width at 100% zoom.
    pub const WIDTH: f32 = 760.;
    /// The shell's height at 100% zoom.
    pub const HEIGHT: f32 = 560.;

    /// Sets what `open_dialog` needs to show a shell: no padding and no close button of its
    /// own (the shell has one), and the shell's width (at the window's zoom).
    pub fn configure(dialog: Dialog, cx: &App) -> Dialog {
        dialog.p_0().close_button(false).w(zoomed(Self::WIDTH, cx))
    }

    /// A muted line at the end of the header, before the close button ("Changes apply at
    /// once").
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// The navigation on the left, a [`crate::navigation::SettingsNav`].
    pub fn nav(mut self, nav: impl IntoElement) -> Self {
        self.nav = Some(nav.into_any_element());
        self
    }

    /// The strip under the content, edge to edge, for what needs attention whatever the page
    /// (a pending restart): a [`crate::feedback::Banner`] placed
    /// [`crate::feedback::BannerPlacement::DialogBottom`], which draws its own hairline and
    /// tint. Leave it out when there is nothing to say.
    pub fn strip(mut self, strip: impl IntoElement) -> Self {
        self.strip = Some(strip.into_any_element());
        self
    }

    /// Which page the content is: when it changes, the content starts at its top again
    /// rather than where the page before it was scrolled to.
    pub fn scroll_key(mut self, key: u64) -> Self {
        self.scroll_key = key;
        self
    }

    /// The shell's height at 100% zoom (560 by default); the gallery shrinks it.
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    /// Whether the header has a close button (`true` by default). Off for the gallery,
    /// where there is no dialog to close.
    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }
}

impl ParentElement for ModalShell {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for ModalShell {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (border, muted) = (theme.border, theme.muted_foreground);
        let close_label = self.close_label;
        v_flex()
            .id("modal-shell")
            .role(Role::Group)
            .aria_label(self.title.clone())
            .w_full()
            .h(zoomed(self.height, cx))
            .max_h_full()
            .overflow_hidden()
            .rounded(radius::inner(theme.radius_lg))
            .bg(theme.popover)
            .child(
                h_flex()
                    .flex_none()
                    .items_center()
                    .gap_3()
                    .h_10()
                    .pl_4()
                    .pr_2()
                    .border_b_1()
                    .border_color(border)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(text::title(self.title)),
                    )
                    .when_some(self.hint, |this, hint| {
                        this.child(div().flex_none().text_xs().text_color(muted).child(hint))
                    })
                    .when(self.closable, |this| {
                        this.child(div().flex_none().child(DialogClose::new().trigger(
                            move |button| {
                                button
                                    .ghost()
                                    .small()
                                    .icon(Icon::new(Ph::X))
                                    .tooltip(close_label.clone())
                                    .accessibility_label(close_label.clone())
                            },
                        )))
                    }),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .children(self.nav)
                    .child(
                        div().flex_1().min_w_0().h_full().child(
                            v_flex()
                                .id("modal-shell-content")
                                .size_full()
                                .overflow_y_scrollbar()
                                .id(("modal-shell-scroll", self.scroll_key))
                                .px_2p5()
                                .pb_4()
                                .children(self.children),
                        ),
                    ),
            )
            .when_some(self.strip, |this, strip| {
                this.child(div().flex_none().w_full().child(strip))
            })
    }
}

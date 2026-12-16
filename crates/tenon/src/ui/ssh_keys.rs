//! File > Configure SSH keys: the public keys of Windows and of each WSL distribution in
//! use, a Copy button for each, and making a new key. Git in a WSL repository signs in
//! with the distribution's keys, so the place of the active repository is shown first.

use gpui_kit::component::{
    ActiveTheme as _, Icon, WindowExt as _, h_flex, input::InputState, v_flex,
};
use gpui_kit::{
    App, AppContext as _, ClickEvent, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Task, Window, div, prelude::FluentBuilder as _,
};
use tenon_kit::controls::{ActionButton, Link, Segment, Segmented};
use tenon_kit::dialog::DialogFooter;
use tenon_kit::feedback::{Callout, Kind, Spinner};
use tenon_kit::form::{FormRow, TextInput};
use tenon_kit::foundations::text;

use super::icons::Ph;
use crate::i18n::fl;
use crate::ssh::{Key, Place};

/// Where a new key's page on the hosting service is; only GitHub has a direct link.
const GITHUB_NEW_KEY: &str = "https://github.com/settings/ssh/new";

enum Keys {
    Loading,
    Ready(Vec<Key>),
    Failed(String),
}

struct SshKeys {
    places: Vec<Place>,
    selected: usize,
    keys: Keys,
    /// The comment of a new key, usually an email address.
    comment: Entity<InputState>,
    generating: bool,
    _task: Task<()>,
}

pub(super) fn open(
    distros: Vec<String>,
    active: Option<String>,
    window: &mut Window,
    cx: &mut App,
) {
    let mut places = vec![Place::Windows];
    places.extend(distros.into_iter().map(Place::Wsl));
    let selected = active
        .and_then(|distro| {
            places
                .iter()
                .position(|place| *place == Place::Wsl(distro.clone()))
        })
        .unwrap_or(0);
    let comment =
        cx.new(|cx| InputState::new(window, cx).placeholder(fl!("ssh-comment-placeholder")));
    let view = cx.new(|cx| {
        let mut view = SshKeys {
            places,
            selected,
            keys: Keys::Loading,
            comment,
            generating: false,
            _task: Task::ready(()),
        };
        view.load(cx);
        view
    });
    window.open_dialog(cx, move |dialog, _, cx| {
        dialog
            .title(super::dialogs::heading_with(
                Ph::Key,
                fl!("ssh-title"),
                Some(crate::i18n::fl_os!("ssh-hint", "ssh-hint-macos", "ssh-hint-linux").into()),
                cx,
            ))
            .w(super::dialogs::wide_width(cx))
            .child(view.clone())
            .footer(DialogFooter::close(fl!("dialog-close")).primary(true))
    });
}

fn place_name(place: &Place) -> String {
    match place {
        Place::Windows => {
            crate::i18n::fl_os!(
                "ssh-place-windows",
                "ssh-place-windows-macos",
                "ssh-place-windows-linux"
            )
        }
        Place::Wsl(distro) => distro.clone(),
    }
}

impl SshKeys {
    fn place(&self) -> Place {
        self.places[self.selected].clone()
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.keys = Keys::Loading;
        let place = self.place();
        let selected = self.selected;
        self._task = cx.spawn(async move |this, cx| {
            let keys = cx
                .background_spawn(async move { crate::ssh::list(&place) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.selected == selected {
                    this.keys = match keys {
                        Ok(keys) => Keys::Ready(keys),
                        Err(error) => Keys::Failed(error.to_string()),
                    };
                    cx.notify();
                }
            });
        });
        cx.notify();
    }

    fn select(&mut self, ix: usize, cx: &mut Context<Self>) {
        if ix != self.selected && ix < self.places.len() {
            self.selected = ix;
            self.load(cx);
        }
    }

    fn generate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.generating {
            return;
        }
        self.generating = true;
        let place = self.place();
        let comment = self.comment.read(cx).value().trim().to_owned();
        let task = cx.background_spawn(async move { crate::ssh::generate(&place, &comment) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.generating = false;
                match result {
                    Ok(file) => window.push_notification(
                        super::toast::success(fl!("ssh-generated", file = file)),
                        cx,
                    ),
                    Err(error) => window.push_notification(
                        super::toast::error(error.to_string()).title(fl!("ssh-generate-failed")),
                        cx,
                    ),
                }
                this.load(cx);
            });
        })
        .detach();
        cx.notify();
    }
}

impl Render for SshKeys {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let entity = cx.entity();
        let tabs = Segmented::new(
            "ssh-places",
            self.places
                .iter()
                .map(|place| Segment::new(place_name(place))),
        )
        .small()
        .selected(self.selected)
        .on_change(move |ix, _, cx| entity.update(cx, |this, cx| this.select(ix, cx)));
        let list: gpui_kit::AnyElement = match &self.keys {
            Keys::Loading => h_flex()
                .h_16()
                .justify_center()
                .child(Spinner::new())
                .into_any_element(),
            Keys::Failed(error) => Callout::new(
                "ssh-list-failed",
                Kind::Danger,
                fl!("ssh-list-failed", error = error.as_str()),
            )
            .into_any_element(),
            Keys::Ready(keys) if keys.is_empty() => div()
                .p_3()
                .child(text::muted(fl!("ssh-no-keys"), cx))
                .into_any_element(),
            Keys::Ready(keys) => v_flex()
                .rounded(theme.radius_lg)
                .border_1()
                .border_color(theme.border)
                .children(keys.iter().enumerate().map(|(ix, key)| {
                    let public = key.public.clone();
                    h_flex()
                        .px_3()
                        .py_2()
                        .gap_3()
                        .items_center()
                        .when(ix > 0, |this| this.border_t_1().border_color(theme.border))
                        .child(
                            Icon::new(Ph::Key)
                                .size_4()
                                .text_color(theme.muted_foreground),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .child(text::label(key.file.clone()))
                                        .child(text::caption(key.kind.clone(), cx)),
                                )
                                .child(
                                    text::caption(
                                        if key.comment.is_empty() {
                                            SharedString::from(fl!("ssh-no-comment"))
                                        } else {
                                            key.comment.clone().into()
                                        },
                                        cx,
                                    )
                                    .truncate(),
                                ),
                        )
                        .child(
                            ActionButton::outline(("ssh-copy", ix), fl!("ssh-copy"))
                                .small()
                                .icon(Ph::Copy)
                                .on_click(move |_, window, cx| {
                                    super::copy_to_clipboard(public.clone(), window, cx)
                                }),
                        )
                }))
                .into_any_element(),
        };
        v_flex()
            .gap_4()
            .child(h_flex().child(tabs))
            .child(list)
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        FormRow::new(fl!("ssh-new-key")).child(
                            h_flex()
                                .gap_2()
                                .child(
                                    div().flex_1().child(
                                        TextInput::new(
                                            "ssh-comment",
                                            &self.comment,
                                            fl!("ssh-comment-placeholder"),
                                        )
                                        .small(),
                                    ),
                                )
                                .child(
                                    ActionButton::primary("ssh-generate", fl!("ssh-generate"))
                                        .small()
                                        .loading(self.generating)
                                        .on_click(cx.listener(
                                            |this, _: &ClickEvent, window, cx| {
                                                this.generate(window, cx)
                                            },
                                        )),
                                ),
                        ),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(fl!("ssh-add-hint"))
                            .child(
                                Link::new("ssh-github", fl!("ssh-open-github"))
                                    .on_click(|_, _, cx| cx.open_url(GITHUB_NEW_KEY)),
                            ),
                    ),
            )
    }
}

//! `Avatar`: an author's picture, or their initials on a color of their own.

use std::rc::Rc;

use crate::menu::ContextMenuExt as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, ImageSource, InteractiveElement as _, IntoElement,
    ParentElement as _, Rems, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, StyledImage as _, TestSupportExt as _, Window, div, img,
    prelude::FluentBuilder as _,
};

use crate::foundations::{Tint, px_rems};
use crate::menu::{Menu, MenuItem};
use crate::theme::TenonColors;

/// An avatar's corners as a share of its side: rounded squares, not circles.
const CORNER_SHARE: f32 = 0.3;
/// The initials' size as a share of the side.
const INITIALS_SHARE: f32 = 0.42;
/// The initials' share on the small sides of lists, where 42% is too small to read.
const SMALL_INITIALS_SHARE: f32 = 0.5;
/// The one letter's share on the smallest side, where two letters do not fit.
const XSMALL_INITIALS_SHARE: f32 = 0.6;

/// An avatar's side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AvatarSize {
    /// 14px: the author strip's chips.
    XSmall,
    /// 18px: commit rows.
    #[default]
    Small,
    /// 22px: an identity in a form or the welcome screen.
    Medium,
    /// 32px: the hover card, the preferences' preview.
    Large,
    /// 36px: the commit details.
    XLarge,
}

impl AvatarSize {
    pub const ALL: [AvatarSize; 5] = [
        AvatarSize::XSmall,
        AvatarSize::Small,
        AvatarSize::Medium,
        AvatarSize::Large,
        AvatarSize::XLarge,
    ];

    /// The side, zoomed with the window.
    pub fn side(self) -> Rems {
        px_rems(match self {
            AvatarSize::XSmall => 14.,
            AvatarSize::Small => 18.,
            AvatarSize::Medium => 22.,
            AvatarSize::Large => 32.,
            AvatarSize::XLarge => 36.,
        })
    }

    /// The initials' size as a share of the side: larger on the small sides, so they stay
    /// readable in lists.
    fn initials_share(self) -> f32 {
        match self {
            AvatarSize::XSmall => XSMALL_INITIALS_SHARE,
            AvatarSize::Small => SMALL_INITIALS_SHARE,
            AvatarSize::Medium | AvatarSize::Large | AvatarSize::XLarge => INITIALS_SHARE,
        }
    }

    /// How many letters fit: one on [`AvatarSize::XSmall`], two otherwise.
    fn letters(self) -> usize {
        match self {
            AvatarSize::XSmall => 1,
            _ => 2,
        }
    }
}

/// Up to two letters for an avatar without a picture: the first letters of the first and
/// last words of `name`, or the first letter of `email`, or `?`.
pub fn initials(name: &str, email: &str) -> String {
    let words: Vec<&str> = name
        .split(|c: char| c.is_whitespace() || c == '.' || c == '-' || c == '_')
        .filter(|word| word.chars().next().is_some_and(char::is_alphanumeric))
        .collect();
    let first = |word: &str| {
        word.chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_default()
    };
    match words.as_slice() {
        [] => email
            .chars()
            .find(|c| c.is_alphanumeric())
            .map_or_else(|| "?".to_owned(), |c| c.to_uppercase().to_string()),
        [only] => first(only),
        [head, .., last] => first(head) + &first(last),
    }
}

/// The color behind the initials for `seed` (an email): one of the lane colors, the same
/// for a seed every time (FNV-1a over its trimmed, lowercased bytes).
pub fn avatar_color_index(seed: &str) -> usize {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in seed.trim().to_lowercase().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    (hash % 8) as usize
}

type Handler = Rc<dyn Fn(&mut Window, &mut App)>;

/// Another generated picture on a click, and back to the first from a right click.
struct Shuffle {
    id: ElementId,
    label: SharedString,
    on_shuffle: Handler,
    reset: Option<(SharedString, SharedString, bool, Handler)>,
}

/// An author's avatar: the picture the app resolved (a file, a downloaded image), or the
/// initials in `primary_foreground` (white) on a color picked from the email while there
/// is none or it fails to load: the lane color itself in light mode, toned down
/// ([`Tint::Faded`] over the background) in dark mode, where the lane colors are too light
/// for white letters. Two letters, one on [`AvatarSize::XSmall`]. A rounded square
/// (`CORNER_SHARE` of its side). Network loading and caching stay in the app.
#[derive(IntoElement)]
pub struct Avatar {
    name: SharedString,
    email: SharedString,
    initials: Option<SharedString>,
    image: Option<ImageSource>,
    size: AvatarSize,
    quiet: bool,
    shuffle: Option<Shuffle>,
}

impl Avatar {
    /// The avatar of `name`, initials until [`Avatar::image`] gives a picture.
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            email: SharedString::default(),
            initials: None,
            image: None,
            size: AvatarSize::default(),
            quiet: false,
            shuffle: None,
        }
    }

    /// The email, which picks the initials' color (and the letter for an empty name).
    pub fn email(mut self, email: impl Into<SharedString>) -> Self {
        self.email = email.into();
        self
    }

    /// Initials to show instead of the ones taken from the name.
    pub fn initials(mut self, initials: impl Into<SharedString>) -> Self {
        self.initials = Some(initials.into());
        self
    }

    /// The picture, when the app has one; the initials show if it fails to load.
    pub fn image(mut self, image: impl Into<ImageSource>) -> Self {
        self.image = Some(image.into());
        self
    }

    /// The picture if there is one.
    pub fn image_opt(mut self, image: Option<impl Into<ImageSource>>) -> Self {
        self.image = image.map(Into::into);
        self
    }

    pub fn size(mut self, size: AvatarSize) -> Self {
        self.size = size;
        self
    }

    /// Shorthand for [`AvatarSize::XSmall`].
    pub fn xsmall(self) -> Self {
        self.size(AvatarSize::XSmall)
    }

    /// Shorthand for [`AvatarSize::Small`].
    pub fn small(self) -> Self {
        self.size(AvatarSize::Small)
    }

    /// Toned down to [`Tint::Quiet`], as in the commit list, so the faces do not outshine
    /// the messages.
    pub fn quiet(mut self, quiet: bool) -> Self {
        self.quiet = quiet;
        self
    }

    /// A click asks for another generated picture; `label` is the tooltip and accessible
    /// name ("Click for another picture").
    pub fn on_shuffle(
        mut self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        handler: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.shuffle = Some(Shuffle {
            id: id.into(),
            label: label.into(),
            on_shuffle: Rc::new(handler),
            reset: None,
        });
        self
    }

    /// With [`Avatar::on_shuffle`]: a right click opens a menu with `shuffle` (another
    /// picture) and `reset` (back to the first, off unless `shuffled`).
    pub fn on_reset(
        mut self,
        shuffle: impl Into<SharedString>,
        reset: impl Into<SharedString>,
        shuffled: bool,
        handler: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        if let Some(menu) = self.shuffle.as_mut() {
            menu.reset = Some((shuffle.into(), reset.into(), shuffled, Rc::new(handler)));
        }
        self
    }
}

impl RenderOnce for Avatar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let side = self.size.side().to_pixels(window.rem_size());
        let corner = side * CORNER_SHARE;
        let colors = TenonColors::get(cx);
        let theme = cx.theme();
        let base = colors.lane(avatar_color_index(if self.email.is_empty() {
            &self.name
        } else {
            &self.email
        }));
        // A solid fill under white letters, as the app draws them: a tint under letters in
        // the lane color was too faint to read at list size.
        let fill = if theme.is_dark() {
            theme.background.blend(Tint::Faded.of(base))
        } else {
            base
        };
        let text = theme.primary_foreground;
        let letters: SharedString = self
            .initials
            .unwrap_or_else(|| initials(&self.name, &self.email).into());
        let initials: SharedString = if letters.chars().count() > self.size.letters() {
            letters
                .chars()
                .take(self.size.letters())
                .collect::<String>()
                .into()
        } else {
            letters
        };
        let text_size = side * self.size.initials_share();
        let fallback = move || -> AnyElement {
            div()
                .flex_none()
                .size(side)
                .rounded(corner)
                .flex()
                .items_center()
                .justify_center()
                .bg(fill)
                .text_color(text)
                .text_size(text_size)
                .font_semibold()
                .child(initials.clone())
                .into_any_element()
        };
        let picture = match self.image {
            Some(source) => img(source)
                .flex_none()
                .size(side)
                .rounded(corner)
                .with_fallback(fallback)
                .into_any_element(),
            None => fallback(),
        };
        let picture = div()
            .flex_none()
            .when(self.quiet, |this| this.opacity(Tint::Quiet.alpha()))
            .child(picture);
        let Some(shuffle) = self.shuffle else {
            return picture.into_any_element();
        };
        let label = shuffle.label.clone();
        let on_shuffle = shuffle.on_shuffle.clone();
        let button = div()
            .id(shuffle.id)
            .flex_none()
            .test_support()
            .role(Role::Button)
            .aria_label(label.clone())
            .cursor_pointer()
            .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
            .on_click(move |_: &ClickEvent, window, cx| on_shuffle(window, cx))
            .child(picture);
        match shuffle.reset {
            None => button.into_any_element(),
            Some((again, back, shuffled, on_reset)) => {
                let on_shuffle = shuffle.on_shuffle;
                let menu = Menu::new()
                    .item(
                        MenuItem::new(again).on_click(move |_, window, cx| on_shuffle(window, cx)),
                    )
                    .item(
                        MenuItem::new(back)
                            .disabled(!shuffled)
                            .on_click(move |_, window, cx| on_reset(window, cx)),
                    );
                div()
                    .flex_none()
                    .child(button)
                    .context_menu(move |popup, window, cx| menu.build(popup, window, cx))
                    .into_any_element()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials_from_names() {
        assert_eq!(initials("Ada Lovelace", "ada@example.com"), "AL");
        assert_eq!(initials("Grace Brewster Hopper", ""), "GH");
        assert_eq!(initials("linus", ""), "L");
        assert_eq!(initials("first.last", ""), "FL");
        assert_eq!(initials("", "zed@example.com"), "Z");
        assert_eq!(initials("", ""), "?");
        assert_eq!(initials("çağrı öz", ""), "ÇÖ");
    }

    #[test]
    fn colors_are_stable_per_email() {
        let a = avatar_color_index("Someone@Example.com ");
        assert_eq!(a, avatar_color_index("someone@example.com"));
        assert!(a < 8);
        let spread: std::collections::HashSet<usize> = (0..64)
            .map(|n| avatar_color_index(&format!("user{n}@example.com")))
            .collect();
        assert!(spread.len() > 4, "emails spread over the palette");
    }

    #[test]
    fn sizes_grow() {
        let sides: Vec<f32> = AvatarSize::ALL.iter().map(|size| size.side().0).collect();
        assert!(sides.windows(2).all(|pair| pair[0] < pair[1]));
    }
}

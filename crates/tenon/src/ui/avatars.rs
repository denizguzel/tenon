//! Author avatars in the window: the Gravatar or generated picture when it is on disk,
//! otherwise the author's initials on a color of their own while it downloads (or for
//! good, offline, or with Gravatar off and the Initials style). Gravatar and the
//! generated style are separate preferences. Downloads run in the background once per
//! email, preferences and session; see `crate::avatar` for the
//! cache. Someone who does not like the generated picture an email gets can ask for
//! another ([`shuffle`]); that is remembered per email hash in the settings.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use gpui_kit::{
    AnyElement, App, Global, IntoElement, ParentElement as _, Pixels, Styled as _, div, hsla, img,
    prelude::*,
};

use crate::avatar::{self, AvatarStyle, Cached};

#[derive(Clone)]
enum Entry {
    /// Downloading; the picture shown until then, when the email had one (another
    /// generated picture was asked for).
    Loading(Option<PathBuf>),
    Ready(PathBuf),
    Failed,
}

#[derive(Default)]
struct Avatars {
    /// The preferences (Gravatar allowed, style) the entries are for; changing them
    /// starts over.
    sources: (bool, AvatarStyle),
    /// By email as written in the commit: its hash, the shuffles it was looked up with,
    /// and what was found.
    entries: HashMap<String, (String, u32, Entry)>,
}

impl Global for Avatars {}

/// How many times another generated avatar was asked for, by email hash; saved in the
/// settings.
#[derive(Clone, Default)]
pub(super) struct AvatarSeeds(pub(super) BTreeMap<String, u32>);

impl Global for AvatarSeeds {}

fn shuffles(hash: &str, cx: &App) -> u32 {
    cx.try_global::<AvatarSeeds>()
        .and_then(|seeds| seeds.0.get(hash).copied())
        .unwrap_or(0)
}

fn set_shuffles(email: &str, update: impl FnOnce(u32) -> u32, cx: &mut App) {
    let hash = avatar::email_hash(email);
    let mut seeds = cx.try_global::<AvatarSeeds>().cloned().unwrap_or_default();
    let next = update(seeds.0.get(&hash).copied().unwrap_or(0));
    if next == 0 {
        seeds.0.remove(&hash);
    } else {
        seeds.0.insert(hash, next);
    }
    cx.set_global(seeds);
    cx.refresh_windows();
}

/// Gives `email` another generated picture.
pub(super) fn shuffle(email: &str, cx: &mut App) {
    set_shuffles(email, |n| n.saturating_add(1), cx);
}

/// Goes back to the picture `email` was first given.
pub(super) fn reset(email: &str, cx: &mut App) {
    set_shuffles(email, |_| 0, cx);
}

/// Whether `email` has asked for another picture.
pub(super) fn shuffled(email: &str, cx: &App) -> bool {
    shuffles(&avatar::email_hash(email), cx) > 0
}

/// Whether `email` is shown with a generated picture, which [`shuffle`] can change (not
/// a Gravatar, not initials).
pub(super) fn generated(email: &str, cx: &App) -> bool {
    cx.try_global::<Avatars>()
        .and_then(|avatars| avatars.entries.get(email))
        .is_some_and(
            |(_, _, entry)| matches!(entry, Entry::Ready(path) if !avatar::is_gravatar(path)),
        )
}

/// A round avatar `size` across for the author `name` <`email`>.
pub(super) fn avatar(name: &str, email: &str, size: Pixels, cx: &mut App) -> AnyElement {
    let preferences = super::diff_settings::get(cx);
    let gravatar = preferences.gravatar;
    let (hash, entry) = lookup(email, gravatar, preferences.avatar_style, cx);
    let initials = avatar::initials(name, email);
    let hue = avatar::hue(&hash);
    let fallback = move || -> AnyElement {
        div()
            .flex_none()
            .size(size)
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(hsla(hue / 360., 0.45, 0.42, 1.))
            .text_color(hsla(0., 0., 1., 1.))
            .text_size(size * 0.42)
            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
            .child(initials.clone())
            .into_any_element()
    };
    match entry {
        Entry::Ready(path) | Entry::Loading(Some(path)) => img(path)
            .flex_none()
            .size(size)
            .rounded_full()
            .with_fallback(fallback)
            .into_any_element(),
        _ => fallback(),
    }
}

/// The hash and state for `email`, starting a download the first time it is asked for.
fn lookup(email: &str, gravatar: bool, style: AvatarStyle, cx: &mut App) -> (String, Entry) {
    let avatars = cx.default_global::<Avatars>();
    let sources = (gravatar, style);
    if avatars.sources != sources {
        *avatars = Avatars {
            sources,
            entries: HashMap::new(),
        };
    }
    let hash = avatar::email_hash(email);
    let shuffled = shuffles(&hash, cx);
    let shown = match cx.default_global::<Avatars>().entries.get(email) {
        Some((hash, n, entry)) if *n == shuffled => return (hash.clone(), entry.clone()),
        Some((_, _, Entry::Ready(path) | Entry::Loading(Some(path)))) => Some(path.clone()),
        _ => None,
    };
    let seed = avatar::seed(&hash, shuffled);
    let dir = avatar::cache_dir();
    let entry = match dir
        .as_deref()
        .and_then(|dir| avatar::cached(dir, &hash, &seed, gravatar, style))
    {
        Some(Cached::Picture(path)) => Entry::Ready(path),
        Some(Cached::Initials) => Entry::Failed,
        None if dir.is_some() => Entry::Loading(shown),
        None => Entry::Failed,
    };
    cx.default_global::<Avatars>()
        .entries
        .insert(email.to_owned(), (hash.clone(), shuffled, entry.clone()));
    if let (Entry::Loading(_), Some(dir)) = (&entry, dir) {
        let (email, task_hash) = (email.to_owned(), hash.clone());
        let task = cx
            .background_executor()
            .spawn(async move { avatar::download(&dir, &task_hash, &seed, gravatar, style) });
        cx.spawn(async move |cx| {
            let result = task.await;
            if let Err(error) = &result {
                tracing::debug!("avatar for {email}: {error}");
            }
            cx.update(|cx| {
                let entry = match result {
                    Ok(Cached::Picture(path)) => Entry::Ready(path),
                    Ok(Cached::Initials) | Err(_) => Entry::Failed,
                };
                let avatars = cx.default_global::<Avatars>();
                if avatars.sources == sources
                    && let Some((_, n, slot)) = avatars.entries.get_mut(&email)
                    && *n == shuffled
                {
                    *slot = entry;
                }
                cx.refresh_windows();
            });
        })
        .detach();
    }
    (hash, entry)
}

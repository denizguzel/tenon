//! Author avatars in the window: the Gravatar picture when it is on disk, otherwise the
//! author's initials on a color of their own while it downloads (or for good, offline or
//! with Gravatar turned off). Downloads run in the background once per email and
//! session; see `crate::avatar` for the cache.

use std::collections::HashMap;
use std::path::PathBuf;

use gpui_kit::{
    AnyElement, App, Global, IntoElement, ParentElement as _, Pixels, Styled as _, div, hsla, img,
    prelude::*,
};

use crate::avatar;

#[derive(Clone)]
enum Entry {
    Loading,
    Ready(PathBuf),
    Failed,
}

#[derive(Default)]
struct Avatars {
    /// By email as written in the commit.
    entries: HashMap<String, (String, Entry)>,
}

impl Global for Avatars {}

/// A round avatar `size` across for the author `name` <`email`>.
pub(super) fn avatar(name: &str, email: &str, size: Pixels, cx: &mut App) -> AnyElement {
    let gravatar = super::diff_settings::get(cx).gravatar;
    let (hash, entry) = lookup(email, gravatar, cx);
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
        Entry::Ready(path) if gravatar => img(path)
            .flex_none()
            .size(size)
            .rounded_full()
            .with_fallback(fallback)
            .into_any_element(),
        _ => fallback(),
    }
}

/// The hash and state for `email`, starting a download the first time it is asked for.
fn lookup(email: &str, gravatar: bool, cx: &mut App) -> (String, Entry) {
    if let Some(found) = cx
        .try_global::<Avatars>()
        .and_then(|avatars| avatars.entries.get(email))
    {
        return found.clone();
    }
    let hash = avatar::email_hash(email);
    if !gravatar {
        // Not remembered: turning Gravatar on later fetches it.
        return (hash, Entry::Failed);
    }
    let dir = avatar::cache_dir();
    let entry = match dir.as_deref().and_then(|dir| avatar::cached(dir, &hash)) {
        Some(path) => Entry::Ready(path),
        None if dir.is_some() => Entry::Loading,
        None => Entry::Failed,
    };
    cx.default_global::<Avatars>()
        .entries
        .insert(email.to_owned(), (hash.clone(), entry.clone()));
    if let (Entry::Loading, Some(dir)) = (&entry, dir) {
        let (email, task_hash) = (email.to_owned(), hash.clone());
        let task = cx
            .background_executor()
            .spawn(async move { avatar::download(&dir, &task_hash) });
        cx.spawn(async move |cx| {
            let result = task.await;
            if let Err(error) = &result {
                tracing::debug!("avatar for {email}: {error}");
            }
            cx.update(|cx| {
                let entry = match result {
                    Ok(path) => Entry::Ready(path),
                    Err(_) => Entry::Failed,
                };
                if let Some((_, slot)) = cx.default_global::<Avatars>().entries.get_mut(&email) {
                    *slot = entry;
                }
                cx.refresh_windows();
            });
        })
        .detach();
    }
    (hash, entry)
}

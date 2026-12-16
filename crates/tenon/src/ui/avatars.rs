//! Author avatars in the window: the Gravatar or generated picture when it is on disk,
//! otherwise the author's initials on a color of their own while it downloads (or for
//! good, offline, or with Gravatar off and the Initials style). Gravatar and the
//! generated style are separate preferences. Downloads run in the background once per
//! email, preferences and session; see `crate::avatar` for the
//! cache. Someone who does not like the generated picture an email gets can ask for
//! another ([`shuffle`]); that is remembered per email hash in the settings.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use gpui_kit::{AnyElement, App, Global, IntoElement, Pixels};
use tenon_kit::git::{Avatar, AvatarSize};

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
    /// The pictures shown before the preferences changed, kept on screen while the new
    /// ones download.
    previous: HashMap<String, PathBuf>,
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

/// A rounded-square avatar `size` across for the author `name` <`email`>.
pub(super) fn avatar(name: &str, email: &str, size: Pixels, cx: &mut App) -> AnyElement {
    let preferences = super::diff_settings::get(cx);
    let gravatar = preferences.gravatar;
    let (_, entry) = lookup(email, gravatar, preferences.avatar_style, cx);
    picture(name, email, entry, size, cx)
}

/// The picture file of `email`'s avatar when there is one (shown, or kept while another
/// downloads), for the kit's rows and cards, which draw the initials themselves.
pub(super) fn image(email: &str, cx: &mut App) -> Option<PathBuf> {
    let preferences = super::diff_settings::get(cx);
    let (_, entry) = lookup(email, preferences.gravatar, preferences.avatar_style, cx);
    entry_path(entry)
}

/// The picture an entry shows, if any.
fn entry_path(entry: Entry) -> Option<PathBuf> {
    match entry {
        Entry::Ready(path) | Entry::Loading(Some(path)) => Some(path),
        _ => None,
    }
}

/// Avatars for preferences not saved yet (the Preferences preview), by email, Gravatar
/// allowed, style and shuffles; kept apart so the window's avatars are not looked up again.
/// `last` is the picture each email showed last, kept on screen while another downloads.
#[derive(Default)]
struct Previews {
    entries: HashMap<(String, bool, AvatarStyle, u32), Entry>,
    last: HashMap<String, PathBuf>,
}

impl Global for Previews {}

/// `name` <`email`>'s avatar as it would look with `gravatar` and `style`, and whether it
/// is a generated picture that [`shuffle`] changes.
pub(super) fn preview(
    name: &str,
    email: &str,
    gravatar: bool,
    style: AvatarStyle,
    size: Pixels,
    cx: &mut App,
) -> (AnyElement, bool) {
    let hash = avatar::email_hash(email);
    let github = avatar::github_id(email);
    let shuffled = shuffles(&hash, cx);
    let key = (email.to_owned(), gravatar, style, shuffled);
    let entry = match cx.default_global::<Previews>().entries.get(&key) {
        Some(Entry::Loading(_)) => {
            Entry::Loading(cx.default_global::<Previews>().last.get(email).cloned())
        }
        Some(entry) => entry.clone(),
        None => {
            // While another picture downloads, the one shown before stays.
            let shown = cx.default_global::<Previews>().last.get(email).cloned();
            let (seed, dir, entry) = cached_entry(&hash, shuffled, gravatar, style, shown);
            cx.default_global::<Previews>()
                .entries
                .insert(key.clone(), entry.clone());
            if let (Entry::Loading(_), Some(dir)) = (&entry, dir) {
                let task_hash = hash.clone();
                let task = cx.background_executor().spawn(async move {
                    avatar::download(&dir, &task_hash, github, &seed, gravatar, style)
                });
                cx.spawn(async move |cx| {
                    let result = task.await;
                    cx.update(|cx| {
                        let entry = match result {
                            Ok(Cached::Picture(path)) => Entry::Ready(path),
                            Ok(Cached::Initials) | Err(_) => Entry::Failed,
                        };
                        cx.default_global::<Previews>().entries.insert(key, entry);
                        cx.refresh_windows();
                    });
                })
                .detach();
            }
            entry
        }
    };
    let previews = cx.default_global::<Previews>();
    match &entry {
        Entry::Ready(path) => {
            previews.last.insert(email.to_owned(), path.clone());
        }
        // Initials are what this choice shows; nothing to keep from before.
        Entry::Failed => {
            previews.last.remove(email);
        }
        Entry::Loading(_) => {}
    }
    let generated = style.dicebear().is_some()
        && match &entry {
            Entry::Ready(path) => !avatar::is_gravatar(path),
            Entry::Loading(_) => true,
            Entry::Failed => false,
        };
    (picture(name, email, entry, size, cx), generated)
}

/// The kit's [`Avatar`] for `entry`: its picture, or the initials on the email's color
/// while there is none.
fn picture(name: &str, email: &str, entry: Entry, size: Pixels, cx: &App) -> AnyElement {
    let path = entry_path(entry);
    Avatar::new(name.to_owned())
        .email(email.to_owned())
        .initials(avatar::initials(name, email))
        .image_opt(path)
        .size(avatar_size(size, cx))
        .into_any_element()
}

/// The kit's avatar size closest to `size`, which callers give zoomed.
fn avatar_size(size: Pixels, cx: &App) -> AvatarSize {
    let wanted = size.as_f32() / crate::ui::theme::zoom(cx);
    let off = |side: AvatarSize| (side.side().0 * tenon_kit::theme::UI_FONT_SIZE - wanted).abs();
    AvatarSize::ALL
        .into_iter()
        .min_by(|a, b| off(*a).total_cmp(&off(*b)))
        .unwrap_or_default()
}

/// The hash and state for `email`, starting a download the first time it is asked for.
/// The avatar of `hash` as the cache has it, with the seed and cache folder a download
/// needs; `Loading` (showing `shown` meanwhile) when it has to be downloaded.
fn cached_entry(
    hash: &str,
    shuffled: u32,
    gravatar: bool,
    style: AvatarStyle,
    shown: Option<PathBuf>,
) -> (String, Option<PathBuf>, Entry) {
    let seed = avatar::seed(hash, shuffled);
    let dir = avatar::cache_dir();
    let entry = match dir
        .as_deref()
        .and_then(|dir| avatar::cached(dir, hash, &seed, gravatar, style))
    {
        Some(Cached::Picture(path)) => Entry::Ready(path),
        Some(Cached::Initials) => Entry::Failed,
        None if dir.is_some() => Entry::Loading(shown),
        None => Entry::Failed,
    };
    (seed, dir, entry)
}

fn lookup(email: &str, gravatar: bool, style: AvatarStyle, cx: &mut App) -> (String, Entry) {
    let avatars = cx.default_global::<Avatars>();
    let sources = (gravatar, style);
    if avatars.sources != sources {
        let mut previous = std::mem::take(&mut avatars.previous);
        previous.extend(
            avatars
                .entries
                .drain()
                .filter_map(|(email, (_, _, entry))| match entry {
                    Entry::Ready(path) | Entry::Loading(Some(path)) => Some((email, path)),
                    _ => None,
                }),
        );
        *avatars = Avatars {
            sources,
            entries: HashMap::new(),
            previous,
        };
    }
    let hash = avatar::email_hash(email);
    let github = avatar::github_id(email);
    let shuffled = shuffles(&hash, cx);
    let shown = match cx.default_global::<Avatars>().entries.get(email) {
        Some((hash, n, entry)) if *n == shuffled => return (hash.clone(), entry.clone()),
        Some((_, _, Entry::Ready(path) | Entry::Loading(Some(path)))) => Some(path.clone()),
        _ => cx.default_global::<Avatars>().previous.get(email).cloned(),
    };
    let (seed, dir, entry) = cached_entry(&hash, shuffled, gravatar, style, shown);
    cx.default_global::<Avatars>()
        .entries
        .insert(email.to_owned(), (hash.clone(), shuffled, entry.clone()));
    if let (Entry::Loading(_), Some(dir)) = (&entry, dir) {
        let (email, task_hash) = (email.to_owned(), hash.clone());
        let task = cx.background_executor().spawn(async move {
            avatar::download(&dir, &task_hash, github, &seed, gravatar, style)
        });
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

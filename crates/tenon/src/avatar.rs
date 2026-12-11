//! Author avatars, cached on disk: the author's Gravatar picture, otherwise a generated
//! one from DiceBear in the style chosen in Preferences. Offline, with downloads turned
//! off or with the "Initials" style, the UI draws the author's initials on a color
//! derived from the email.
//!
//! Gravatar is asked for the SHA-256 of the trimmed, lowercased email with `d=404`, so
//! an address without a picture is a 404 (remembered like a download); DiceBear gets the
//! same hash as its seed, or `<hash>-<n>` once the user has asked for another picture
//! (see [`seed`]). Only that hash leaves the machine, except for GitHub's private
//! addresses (`<id>+<user>@users.noreply.github.com`): those name a public account id,
//! whose GitHub picture is asked for first.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use sha2::{Digest as _, Sha256};

/// Pixel size requested from Gravatar: sharp at the largest place an avatar is drawn
/// (the Commit tab) on a 2x screen.
const SIZE: u32 = 96;

/// How long a downloaded avatar is used before it is fetched again.
const MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// The key Gravatar knows an email by.
pub(crate) fn email_hash(email: &str) -> String {
    let digest = Sha256::digest(email.trim().to_lowercase().as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The account id in a GitHub private address (`12345+user@users.noreply.github.com`).
pub(crate) fn github_id(email: &str) -> Option<u64> {
    let email = email.trim().to_lowercase();
    let local = email.strip_suffix("@users.noreply.github.com")?;
    let (id, _) = local.split_once('+')?;
    id.parse().ok()
}

fn github_url(id: u64) -> String {
    format!("https://avatars.githubusercontent.com/u/{id}?s={SIZE}")
}

pub(crate) fn gravatar_url(hash: &str) -> String {
    format!("https://www.gravatar.com/avatar/{hash}?s={SIZE}&d=404")
}

/// The picture for authors without a Gravatar.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum AvatarStyle {
    /// Initials on a color, drawn locally; nothing is downloaded.
    Initials,
    #[default]
    Glass,
    Shapes,
    Rings,
    Identicon,
    Thumbs,
    NotionistsNeutral,
    LoreleiNeutral,
    BotttsNeutral,
    FunEmoji,
}

impl AvatarStyle {
    pub(crate) const ALL: [AvatarStyle; 10] = [
        AvatarStyle::Glass,
        AvatarStyle::Shapes,
        AvatarStyle::Rings,
        AvatarStyle::Identicon,
        AvatarStyle::Thumbs,
        AvatarStyle::NotionistsNeutral,
        AvatarStyle::LoreleiNeutral,
        AvatarStyle::BotttsNeutral,
        AvatarStyle::FunEmoji,
        AvatarStyle::Initials,
    ];

    /// DiceBear's name for the style; `None` for the local initials.
    pub(crate) fn dicebear(self) -> Option<&'static str> {
        Some(match self {
            AvatarStyle::Initials => return None,
            AvatarStyle::Glass => "glass",
            AvatarStyle::Shapes => "shapes",
            AvatarStyle::Rings => "rings",
            AvatarStyle::Identicon => "identicon",
            AvatarStyle::Thumbs => "thumbs",
            AvatarStyle::NotionistsNeutral => "notionists-neutral",
            AvatarStyle::LoreleiNeutral => "lorelei-neutral",
            AvatarStyle::BotttsNeutral => "bottts-neutral",
            AvatarStyle::FunEmoji => "fun-emoji",
        })
    }
}

/// DiceBear's seed for `hash` after `shuffles` requests for another picture.
pub(crate) fn seed(hash: &str, shuffles: u32) -> String {
    if shuffles == 0 {
        hash.to_owned()
    } else {
        format!("{hash}-{shuffles}")
    }
}

/// Whether `path` is a Gravatar picture rather than a generated one.
pub(crate) fn is_gravatar(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "gravatar")
}

pub(crate) fn dicebear_url(style: &str, hash: &str) -> String {
    format!("https://api.dicebear.com/9.x/{style}/png?seed={hash}&size={SIZE}")
}

/// Where avatars are kept: `%LOCALAPPDATA%\tenon\avatars` on Windows,
/// `$XDG_CACHE_HOME/tenon/avatars` (or `~/.cache`) elsewhere; with `TENON_CONFIG_DIR`
/// (development builds), `avatars` inside it.
pub(crate) fn cache_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("TENON_CONFIG_DIR").filter(|dir| !dir.is_empty()) {
        return Some(PathBuf::from(dir).join("avatars"));
    }
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
    };
    base.map(|base| base.join("tenon").join("avatars"))
}

fn fresh(path: &Path) -> bool {
    let Some(modified) = std::fs::metadata(path).and_then(|m| m.modified()).ok() else {
        return false;
    };
    let age = SystemTime::now()
        .duration_since(modified)
        .unwrap_or_default();
    age < MAX_AGE
}

fn gravatar_file(dir: &Path, hash: &str) -> PathBuf {
    dir.join(format!("{hash}.gravatar"))
}

/// Marks an email Gravatar has no picture for.
fn no_gravatar_file(dir: &Path, hash: &str) -> PathBuf {
    dir.join(format!("{hash}.no-gravatar"))
}

fn generated_file(dir: &Path, seed: &str, style: &str) -> PathBuf {
    dir.join(format!("{seed}.{style}"))
}

/// What the cache knows about `hash` in `dir`, if it is fresh enough.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Cached {
    /// A picture to show.
    Picture(PathBuf),
    /// No Gravatar, and the style draws initials locally.
    Initials,
}

/// `gravatar` says whether Gravatar may be asked; without it the style decides alone.
/// `seed` is DiceBear's (see [`seed`]).
pub(crate) fn cached(
    dir: &Path,
    hash: &str,
    seed: &str,
    gravatar: bool,
    style: AvatarStyle,
) -> Option<Cached> {
    if gravatar {
        let picture = gravatar_file(dir, hash);
        if fresh(&picture) {
            return Some(Cached::Picture(picture));
        }
        if !fresh(&no_gravatar_file(dir, hash)) {
            return None;
        }
    }
    match style.dicebear() {
        None => Some(Cached::Initials),
        Some(style) => {
            let generated = generated_file(dir, seed, style);
            fresh(&generated).then_some(Cached::Picture(generated))
        }
    }
}

/// Downloads the avatar for `hash` into `dir`: the GitHub picture of `github` (see
/// [`github_id`]) or the Gravatar picture when `gravatar` allows it and there is one,
/// otherwise the generated one in `style`. Blocking; call it off the UI thread.
pub(crate) fn download(
    dir: &Path,
    hash: &str,
    github: Option<u64>,
    seed: &str,
    gravatar: bool,
    style: AvatarStyle,
) -> Result<Cached, String> {
    if !gravatar && style.dicebear().is_none() {
        return Ok(Cached::Initials);
    }
    std::fs::create_dir_all(dir).map_err(|err| format!("{}: {err}", dir.display()))?;
    if gravatar
        && let Some(id) = github
        && let Ok(path) = save(&github_url(id), dir, &gravatar_file(dir, hash))
    {
        return Ok(Cached::Picture(path));
    }
    let no_gravatar = no_gravatar_file(dir, hash);
    if gravatar && !fresh(&no_gravatar) {
        match save(&gravatar_url(hash), dir, &gravatar_file(dir, hash)) {
            Ok(path) => return Ok(Cached::Picture(path)),
            // `curl --fail` reports the status: Gravatar has no picture for this email.
            Err(error) if error.contains("404") => {
                std::fs::write(&no_gravatar, b"")
                    .map_err(|err| format!("{}: {err}", no_gravatar.display()))?;
            }
            Err(error) => return Err(error),
        }
    }
    match style.dicebear() {
        None => Ok(Cached::Initials),
        Some(style) => save(
            &dicebear_url(style, seed),
            dir,
            &generated_file(dir, seed, style),
        )
        .map(Cached::Picture),
    }
}

/// Downloads `url` to `path`, through a temporary file so a reader never sees half an
/// image.
fn save(url: &str, dir: &Path, path: &Path) -> Result<PathBuf, String> {
    let partial = dir.join(format!(
        "{}.part",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("avatar")
    ));
    crate::net::fetch(url, Some(&partial), 15, 1_000_000, &["User-Agent: tenon"])?;
    std::fs::rename(&partial, path).map_err(|err| format!("{}: {err}", path.display()))?;
    Ok(path.to_owned())
}

/// Up to two letters for the fallback: the first letters of the first and last words of
/// the name, or the email's first letter.
pub(crate) fn initials(name: &str, email: &str) -> String {
    let words: Vec<&str> = name
        .split(|c: char| c.is_whitespace() || c == '.' || c == '-' || c == '_')
        .filter(|word| word.chars().next().is_some_and(char::is_alphanumeric))
        .collect();
    let first = |word: &str| word.chars().next().map(|c| c.to_uppercase().to_string());
    match words.as_slice() {
        [] => email
            .chars()
            .find(|c| c.is_alphanumeric())
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "?".to_owned()),
        [only] => first(only).unwrap_or_default(),
        [head, .., last] => first(head).unwrap_or_default() + &first(last).unwrap_or_default(),
    }
}

/// A hue in degrees for the fallback, the same for an email every time.
pub(crate) fn hue(hash: &str) -> f32 {
    let value = u32::from_str_radix(hash.get(..6).unwrap_or("0"), 16).unwrap_or(0);
    (value % 360) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_private_addresses_name_the_account() {
        assert_eq!(
            github_id("12345+octo@users.noreply.github.com"),
            Some(12345)
        );
        assert_eq!(github_id(" 7+A@Users.Noreply.GitHub.com "), Some(7));
        assert_eq!(github_id("octo@users.noreply.github.com"), None);
        assert_eq!(github_id("12345+octo@example.com"), None);
        assert_eq!(
            github_url(7),
            "https://avatars.githubusercontent.com/u/7?s=96"
        );
    }

    #[test]
    fn hashes_like_gravatar() {
        // Gravatar's documented example, with surrounding space and capitals.
        assert_eq!(
            email_hash("  MyEmailAddress@example.com "),
            "84059b07d4be67b806386c0aad8070a23f18836bbaae342275dc0a83414c32ee"
        );
        assert!(gravatar_url("ab").starts_with("https://www.gravatar.com/avatar/ab?"));
    }

    #[test]
    fn initials_from_names() {
        assert_eq!(initials("Ada Lovelace (ACME)", "x@y"), "AL");
        assert_eq!(initials("Ada Lovelace", "x@y"), "AL");
        assert_eq!(initials("ada", "x@y"), "A");
        assert_eq!(initials("", "bob@example.com"), "B");
        assert_eq!(initials("", ""), "?");
    }

    #[test]
    fn cache_freshness() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        assert!(cached(path, "abc", "abc", true, AvatarStyle::Glass).is_none());
        // Without Gravatar the style decides at once.
        assert_eq!(
            cached(path, "abc", "abc", false, AvatarStyle::Initials),
            Some(Cached::Initials)
        );
        // No Gravatar: the generated picture once it is there, or the local initials.
        std::fs::write(path.join("abc.no-gravatar"), b"").unwrap();
        assert!(cached(path, "abc", "abc", true, AvatarStyle::Glass).is_none());
        assert_eq!(
            cached(path, "abc", "abc", true, AvatarStyle::Initials),
            Some(Cached::Initials)
        );
        std::fs::write(path.join("abc.glass"), b"x").unwrap();
        assert_eq!(
            cached(path, "abc", "abc", true, AvatarStyle::Glass),
            Some(Cached::Picture(path.join("abc.glass")))
        );
        // A Gravatar wins over every style, but only while Gravatar is allowed.
        std::fs::write(path.join("abc.gravatar"), b"x").unwrap();
        assert_eq!(
            cached(path, "abc", "abc", true, AvatarStyle::Initials),
            Some(Cached::Picture(path.join("abc.gravatar")))
        );
        assert_eq!(
            cached(path, "abc", "abc", false, AvatarStyle::Glass),
            Some(Cached::Picture(path.join("abc.glass")))
        );
        assert_eq!(
            cached(path, "abc", "abc", false, AvatarStyle::Initials),
            Some(Cached::Initials)
        );
        assert!(
            dicebear_url("glass", "ab")
                .starts_with("https://api.dicebear.com/9.x/glass/png?seed=ab")
        );
        assert!((0.0..360.0).contains(&hue("ffffff")));
        // Another picture: a seed of its own, kept apart from the first one.
        assert_eq!(seed("abc", 0), "abc");
        assert_eq!(seed("abc", 2), "abc-2");
        std::fs::remove_file(path.join("abc.gravatar")).unwrap();
        assert!(cached(path, "abc", "abc-2", false, AvatarStyle::Glass).is_none());
        std::fs::write(path.join("abc-2.glass"), b"x").unwrap();
        assert_eq!(
            cached(path, "abc", "abc-2", true, AvatarStyle::Glass),
            Some(Cached::Picture(path.join("abc-2.glass")))
        );
        assert!(is_gravatar(Path::new("x/abc.gravatar")));
        assert!(!is_gravatar(Path::new("x/abc-2.glass")));
    }
}

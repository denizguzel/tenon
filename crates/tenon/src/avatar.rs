//! Author avatars from Gravatar, cached on disk; without one (offline, or Gravatar
//! turned off) the UI draws the author's initials on a color derived from the email.
//!
//! Gravatar is asked for the SHA-256 of the trimmed, lowercased email, with `d=identicon`
//! so every address gets a picture. Only that hash leaves the machine.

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

pub(crate) fn gravatar_url(hash: &str) -> String {
    format!("https://www.gravatar.com/avatar/{hash}?s={SIZE}&d=identicon")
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

/// The cached file for `hash` in `dir`, if it is there and fresh enough.
pub(crate) fn cached(dir: &Path, hash: &str) -> Option<PathBuf> {
    let path = dir.join(format!("{hash}.img"));
    let modified = std::fs::metadata(&path).ok()?.modified().ok()?;
    let age = SystemTime::now()
        .duration_since(modified)
        .unwrap_or_default();
    (age < MAX_AGE).then_some(path)
}

/// Downloads the avatar for `hash` into `dir`. Blocking; call it off the UI thread.
pub(crate) fn download(dir: &Path, hash: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|err| format!("{}: {err}", dir.display()))?;
    let path = dir.join(format!("{hash}.img"));
    // Into a temporary file first, so a reader never sees half an image.
    let partial = dir.join(format!("{hash}.part"));
    crate::net::fetch(
        &gravatar_url(hash),
        Some(&partial),
        15,
        1_000_000,
        &["User-Agent: tenon"],
    )?;
    std::fs::rename(&partial, &path).map_err(|err| format!("{}: {err}", path.display()))?;
    Ok(path)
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
        assert!(cached(dir.path(), "abc").is_none());
        std::fs::write(dir.path().join("abc.img"), b"x").unwrap();
        assert_eq!(cached(dir.path(), "abc"), Some(dir.path().join("abc.img")));
        assert!((0.0..360.0).contains(&hue("ffffff")));
    }
}

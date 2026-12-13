//! Markdown files in a diff: which paths are Markdown, and where the pictures a document
//! links to are, so its rendered preview can show them.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Larger documents are not rendered.
pub(crate) const MAX_RENDERED_BYTES: usize = 2 * 1024 * 1024;

/// Whether `path` is a Markdown document, by its extension.
pub(crate) fn is_markdown(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, extension)| {
        matches!(
            extension.to_ascii_lowercase().as_str(),
            "md" | "markdown" | "mdown" | "mkd" | "mdx"
        )
    })
}

/// Where a picture a document links to is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PictureLink {
    /// A web address or data URL, loaded as it is.
    Uri(String),
    /// A file in the repository's working tree.
    File(PathBuf),
}

/// Where `link` (a picture in the document at `file`, a path relative to the repository
/// at `root`) points. Relative links start from the document's folder, links starting
/// with `/` from the repository's root; neither can leave the repository.
pub(crate) fn picture_link(root: &str, file: &str, link: &str) -> Option<PictureLink> {
    let link = link.trim();
    if link.is_empty() {
        return None;
    }
    let scheme = link.split_once(':').is_some_and(|(scheme, _)| {
        scheme.len() > 1
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    });
    if scheme {
        return Some(PictureLink::Uri(link.to_owned()));
    }
    // Drop a `#fragment` or `?query`.
    let link = link.split(['#', '?']).next().unwrap_or_default();
    let mut parts: Vec<&str> = if link.starts_with('/') {
        Vec::new()
    } else {
        file.split('/')
            .collect::<Vec<_>>()
            .split_last()
            .map(|(_, folders)| folders.to_vec())
            .unwrap_or_default()
    };
    for part in link.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            // A drive (`C:`) would replace the root on Windows.
            part if part.contains(':') => return None,
            part => parts.push(part),
        }
    }
    if parts.is_empty() {
        return None;
    }
    let mut path = PathBuf::from(root);
    for part in parts {
        path.push(percent_decoded(part));
    }
    Some(PictureLink::File(path))
}

/// How long a downloaded picture is shown before it is fetched again.
const PICTURE_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// Larger pictures are not downloaded.
const PICTURE_MAX_BYTES: u64 = 10 * 1024 * 1024;

/// Where pictures from the web are kept: `pictures` next to the avatars.
fn pictures_dir() -> Option<PathBuf> {
    Some(crate::avatar::cache_dir()?.parent()?.join("pictures"))
}

/// The file a picture at `url` is kept in, inside `dir`.
pub(crate) fn picture_file(dir: &Path, url: &str) -> PathBuf {
    // FNV-1a: stable across builds, unlike the standard hasher.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in url.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    dir.join(format!("{hash:016x}"))
}

/// Downloads the picture at `url` (HTTPS only) into the cache, or finds it there.
/// Blocking; call it off the UI thread.
pub(crate) fn download_picture(url: &str) -> Result<PathBuf, String> {
    if !url.starts_with("https://") {
        return Err(format!("not an HTTPS address: {url}"));
    }
    let dir = pictures_dir().ok_or("no cache folder")?;
    let path = picture_file(&dir, url);
    let fresh = std::fs::metadata(&path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_some_and(|age| age < PICTURE_MAX_AGE);
    if fresh {
        return Ok(path);
    }
    std::fs::create_dir_all(&dir).map_err(|err| format!("{}: {err}", dir.display()))?;
    let partial = path.with_extension(format!("{}.part", std::process::id()));
    let fetched = crate::net::fetch(url, Some(&partial), 15, PICTURE_MAX_BYTES, &[])
        .and_then(|_| std::fs::rename(&partial, &path).map_err(|err| err.to_string()));
    if let Err(err) = fetched {
        let _ = std::fs::remove_file(&partial);
        // An older copy beats nothing, e.g. while offline.
        return if path.exists() { Ok(path) } else { Err(err) };
    }
    Ok(path)
}

/// `text` with `%20`-style escapes decoded (links to files with spaces in their names).
fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(hex) = text.get(i + 1..i + 3)
            && let Ok(byte) = u8::from_str_radix(hex, 16)
        {
            out.push(byte);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_extensions() {
        assert!(is_markdown("README.md"));
        assert!(is_markdown("docs/Guide.MARKDOWN"));
        assert!(!is_markdown("notes.txt"));
        assert!(!is_markdown("md"));
    }

    fn file(path: &str) -> Option<PictureLink> {
        Some(PictureLink::File(PathBuf::from(path)))
    }

    #[test]
    fn links_relative_to_the_document() {
        assert_eq!(
            picture_link("/repo", "docs/guide.md", "images/a.png"),
            file("/repo/docs/images/a.png")
        );
        assert_eq!(
            picture_link("/repo", "docs/guide.md", "./../logo.png#dark"),
            file("/repo/logo.png")
        );
        assert_eq!(
            picture_link("/repo", "README.md", "docs/my%20shot.png?raw=1"),
            file("/repo/docs/my shot.png")
        );
    }

    #[test]
    fn links_from_the_root() {
        assert_eq!(
            picture_link("/repo", "docs/guide.md", "/assets/a.svg"),
            file("/repo/assets/a.svg")
        );
    }

    #[test]
    fn links_cannot_leave_the_repository() {
        assert_eq!(picture_link("/repo", "README.md", "../secret.png"), None);
        assert_eq!(picture_link("/repo", "README.md", ""), None);
    }

    #[test]
    fn web_links_stay_as_they_are() {
        assert_eq!(
            picture_link("/repo", "README.md", "https://example.com/a.png"),
            Some(PictureLink::Uri("https://example.com/a.png".into()))
        );
        assert_eq!(
            picture_link("/repo", "README.md", "data:image/png;base64,AAAA"),
            Some(PictureLink::Uri("data:image/png;base64,AAAA".into()))
        );
    }

    #[test]
    fn pictures_are_kept_by_address() {
        let dir = Path::new("/cache");
        let a = picture_file(dir, "https://img.shields.io/a.svg");
        assert_eq!(a, picture_file(dir, "https://img.shields.io/a.svg"));
        assert_ne!(a, picture_file(dir, "https://img.shields.io/b.svg"));
        assert_eq!(a.parent(), Some(dir));
    }

    #[test]
    fn drive_paths_are_not_followed() {
        // `C:` is one letter, so not a scheme; a drive would leave the repository.
        assert_eq!(picture_link("/repo", "README.md", "C:/x.png"), None);
    }
}

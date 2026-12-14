//! Reading GitHub's list of releases: whether one is newer, the notes of every release
//! since the running one, which file is this platform's update, and the release's
//! checksums.

use std::collections::HashMap;
use std::io::{self, Read as _};
use std::path::Path;

use serde::Deserialize;
use sha2::{Digest as _, Sha256};

use super::REPO;
use super::version::{Version, is_newer};

/// The release's checksum file (`<sha256>  <file>` per line, as `sha256sum` writes it).
pub(super) const SUMS: &str = "SHA256SUMS";

/// A newer release than the running one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Available {
    /// The tag without its leading `v`, e.g. `0.3.0`.
    pub(crate) version: String,
    /// The release page.
    pub(crate) url: String,
    /// The notes of every release newer than the running one, newest first, so someone
    /// skipping versions sees everything that changed.
    pub(crate) notes: Vec<Notes>,
    /// What the in-app update needs; `None` when the release has no file for this
    /// platform (then the user is sent to the release page). On macOS a release is only
    /// offered once its file is there.
    pub(crate) download: Option<Download>,
}

/// One release's notes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Notes {
    /// The tag without its leading `v`.
    pub(crate) version: String,
    /// Markdown; never empty.
    pub(crate) text: String,
}

/// The files of an in-app update.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Download {
    /// The executable's file name in the release, its key in `SHA256SUMS`.
    pub(crate) name: String,
    pub(crate) asset_url: String,
    pub(crate) sums_url: String,
}

#[derive(Deserialize)]
struct RawAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct Raw {
    #[serde(default)]
    assets: Vec<RawAsset>,
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

/// The file a release publishes for this platform: the executable on Windows and Linux, the zipped
/// app bundle on macOS (one for both architectures). `None` where updating in place is
/// not offered, such as a macOS build that is not running from an app bundle.
pub(super) fn platform_name(version: &str) -> Option<String> {
    if cfg!(all(windows, target_arch = "x86_64")) {
        return Some(format!("tenon-{version}-windows-x64.exe"));
    }
    if cfg!(target_os = "macos") {
        let exe = std::env::current_exe().ok()?;
        super::app_bundle(&exe)?;
        return Some(format!("tenon-{version}-macos-universal.zip"));
    }
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Some(format!("tenon-{version}-linux-x64"));
    }
    None
}

/// Whether `url` is a page of this repository and holds only characters that are safe to
/// hand to the desktop's URL opener.
pub(crate) fn is_release_url(url: &str) -> bool {
    let prefix = format!("https://github.com/{REPO}/");
    url.strip_prefix(&prefix).is_some_and(|rest| {
        !rest.is_empty()
            && rest
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'-' | b'_'))
    })
}

/// Whether `url` is a file of this repository's releases.
fn is_download_url(url: &str) -> bool {
    let prefix = format!("https://github.com/{REPO}/releases/download/");
    url.strip_prefix(&prefix).is_some_and(|rest| {
        rest.matches('/').count() == 1
            && rest
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'-' | b'_' | b'+'))
    })
}

/// The newest release in `json` (GitHub's list of releases) that is newer than
/// `current`, with the notes of every release in between. Drafts, pre-releases and pages
/// outside the repository are ignored.
pub(super) fn decide(current: &str, json: &str) -> Result<Option<Available>, String> {
    // The macOS files join a release after the others (`release.yml` does not wait for
    // macOS runners), so until they are there the release is not offered on macOS.
    decide_for(current, json, platform_name, cfg!(target_os = "macos"))
}

/// `decide` with the platform's file name as a parameter, so tests do not depend on the
/// platform they run on. With `wait_for_file`, a release without this platform's file
/// and its checksums is skipped instead of offered through its page.
fn decide_for(
    current: &str,
    json: &str,
    asset_name: impl Fn(&str) -> Option<String>,
    wait_for_file: bool,
) -> Result<Option<Available>, String> {
    let raws: Vec<Raw> =
        serde_json::from_str(json).map_err(|err| format!("release answer: {err}"))?;
    let mut newer: Vec<(Version, Raw)> = raws
        .into_iter()
        .filter(|raw| {
            !raw.draft
                && !raw.prerelease
                && is_release_url(&raw.html_url)
                && is_newer(current, &raw.tag_name)
        })
        .filter_map(|raw| Some((Version::parse(&raw.tag_name)?, raw)))
        .filter(|(_, raw)| {
            !wait_for_file
                || asset_name(&version_of(&raw.tag_name))
                    .is_none_or(|name| download_of(raw, name).is_some())
        })
        .collect();
    newer.sort_by(|a, b| b.0.cmp(&a.0));
    let notes = newer
        .iter()
        .filter_map(|(_, raw)| {
            let text = raw.body.as_deref().unwrap_or_default().trim();
            (!text.is_empty()).then(|| Notes {
                version: version_of(&raw.tag_name),
                text: text.to_owned(),
            })
        })
        .collect();
    let Some((_, raw)) = newer.into_iter().next() else {
        return Ok(None);
    };
    let version = version_of(&raw.tag_name);
    let download = asset_name(&version).and_then(|name| download_of(&raw, name));
    Ok(Some(Available {
        version,
        url: raw.html_url,
        notes,
        download,
    }))
}

/// The release's file `name` and its checksums, when both are published here.
fn download_of(raw: &Raw, name: String) -> Option<Download> {
    let find = |name: &str| {
        raw.assets
            .iter()
            .find(|asset| asset.name == name && is_download_url(&asset.browser_download_url))
            .map(|asset| asset.browser_download_url.clone())
    };
    Some(Download {
        asset_url: find(&name)?,
        sums_url: find(SUMS)?,
        name,
    })
}

/// `v0.3.0` → `0.3.0`.
fn version_of(tag: &str) -> String {
    tag.trim_start_matches('v').to_owned()
}

/// File name → lowercase SHA-256, from the text of a `SHA256SUMS` file.
pub(super) fn parse_sums(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|line| {
            let (hash, name) = line.split_once(char::is_whitespace)?;
            let name = name.trim().trim_start_matches('*');
            let ok = hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit());
            (ok && !name.is_empty()).then(|| (name.to_owned(), hash.to_ascii_lowercase()))
        })
        .collect()
}

/// The SHA-256 of a file, as lowercase hex.
pub(super) fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://github.com/denizguzel/tenon/releases/tag/v0.3.0";
    const BASE: &str = "https://github.com/denizguzel/tenon/releases/download/v0.3.0";

    /// One release of GitHub's answer.
    fn release(tag: &str, url: &str, extra: &str) -> String {
        format!(r#"{{"tag_name":"{tag}","html_url":"{url}","body":" notes "{extra}}}"#)
    }

    /// GitHub's answer holding just that release.
    fn answer(tag: &str, url: &str, extra: &str) -> String {
        format!("[{}]", release(tag, url, extra))
    }

    fn notes(version: &str, text: &str) -> Notes {
        Notes {
            version: version.into(),
            text: text.into(),
        }
    }

    fn assets(names: &[&str]) -> String {
        let list: Vec<String> = names
            .iter()
            .map(|n| format!(r#"{{"name":"{n}","browser_download_url":"{BASE}/{n}"}}"#))
            .collect();
        format!(r#","assets":[{}]"#, list.join(","))
    }

    fn for_test(version: &str) -> Option<String> {
        Some(format!("tenon-{version}-test"))
    }

    #[test]
    fn a_newer_tag_is_available_with_its_notes() {
        let got = decide("0.2.0", &answer("v0.3.0", PAGE, "")).unwrap();
        assert_eq!(
            got,
            Some(Available {
                version: "0.3.0".into(),
                url: PAGE.into(),
                notes: vec![notes("0.3.0", "notes")],
                download: None,
            })
        );
    }

    #[test]
    fn every_release_since_the_running_one_brings_its_notes() {
        let page = |v: &str| format!("https://github.com/denizguzel/tenon/releases/tag/v{v}");
        let json = format!(
            "[{},{},{},{},{},{}]",
            release("v0.4.0", &page("0.4.0"), ""),
            release("v0.4.2", &page("0.4.2"), ""),
            r#"{"tag_name":"v0.4.1","html_url":"https://github.com/denizguzel/tenon/releases/tag/v0.4.1","body":"fixes"}"#,
            r#"{"tag_name":"v0.3.0","html_url":"https://github.com/denizguzel/tenon/releases/tag/v0.3.0","body":"  "}"#,
            release("v0.5.0", &page("0.5.0"), r#","prerelease":true"#),
            release("v0.2.1", &page("0.2.1"), ""),
        );
        let got = decide("0.2.1", &json).unwrap().unwrap();
        assert_eq!(got.version, "0.4.2");
        assert_eq!(got.url, page("0.4.2"));
        assert_eq!(
            got.notes,
            [
                notes("0.4.2", "notes"),
                notes("0.4.1", "fixes"),
                notes("0.4.0", "notes")
            ]
        );
        assert_eq!(decide("0.4.2", &json).unwrap(), None);
        assert_eq!(decide("0.2.0", "[]").unwrap(), None);
    }

    #[test]
    fn the_same_or_an_older_tag_is_not() {
        assert_eq!(decide("0.3.0", &answer("v0.3.0", PAGE, "")).unwrap(), None);
        assert_eq!(decide("0.4.0", &answer("v0.3.0", PAGE, "")).unwrap(), None);
    }

    #[test]
    fn drafts_and_prereleases_are_skipped() {
        let draft = answer("v0.3.0", PAGE, r#","draft":true"#);
        let pre = answer("v0.3.0", PAGE, r#","prerelease":true"#);
        assert_eq!(decide("0.2.0", &draft).unwrap(), None);
        assert_eq!(decide("0.2.0", &pre).unwrap(), None);
    }

    #[test]
    fn only_this_repositorys_pages_are_trusted() {
        for url in [
            "https://evil.example/denizguzel/tenon/releases",
            "http://github.com/denizguzel/tenon/releases",
            "https://github.com/denizguzel/tenon-evil/releases",
            "https://github.com/denizguzel/tenon/releases?x=1&y=2",
            "https://github.com/denizguzel/tenon/",
            "https://github.com/denizguzel/tenon/releases/tag/v1 & calc",
        ] {
            assert!(!is_release_url(url), "{url}");
            assert_eq!(decide("0.2.0", &answer("v9.0.0", url, "")).unwrap(), None);
        }
        assert!(is_release_url(PAGE));
    }

    #[test]
    fn broken_json_is_an_error() {
        assert!(decide("0.2.0", "{not json").is_err());
        assert!(decide("0.2.0", r#"{"message":"Not Found"}"#).is_err());
        assert!(decide("0.2.0", &release("v0.3.0", PAGE, "")).is_err());
    }

    #[test]
    fn the_platforms_file_and_the_checksums_make_an_in_app_update() {
        let json = answer(
            "v0.3.0",
            PAGE,
            &assets(&["tenon-0.3.0-test", "SHA256SUMS", "other"]),
        );
        let got = decide_for("0.2.0", &json, for_test, false)
            .unwrap()
            .unwrap();
        assert_eq!(
            got.download,
            Some(Download {
                name: "tenon-0.3.0-test".into(),
                asset_url: format!("{BASE}/tenon-0.3.0-test"),
                sums_url: format!("{BASE}/SHA256SUMS"),
            })
        );
    }

    #[test]
    fn without_the_file_or_the_checksums_it_falls_back_to_the_page() {
        for names in [
            &["SHA256SUMS"][..],
            &["tenon-0.3.0-test"][..],
            &["other"][..],
        ] {
            let json = answer("v0.3.0", PAGE, &assets(names));
            let got = decide_for("0.2.0", &json, for_test, false)
                .unwrap()
                .unwrap();
            assert_eq!(got.download, None, "{names:?}");
        }
    }

    #[test]
    fn waiting_for_the_file_skips_a_release_until_it_is_there() {
        let page = |v: &str| format!("https://github.com/denizguzel/tenon/releases/tag/v{v}");
        let with_file = |v: &str| {
            release(
                &format!("v{v}"),
                &page(v),
                &assets(&[&format!("tenon-{v}-test"), "SHA256SUMS"]),
            )
        };
        let without = release("v0.4.0", &page("0.4.0"), &assets(&["SHA256SUMS"]));
        let json = format!("[{without},{}]", with_file("0.3.0"));
        let got = decide_for("0.2.0", &json, for_test, true).unwrap().unwrap();
        assert_eq!(got.version, "0.3.0");
        assert_eq!(got.notes, [notes("0.3.0", "notes")]);
        assert!(got.download.is_some());

        assert_eq!(decide_for("0.3.0", &json, for_test, true).unwrap(), None);
        let json = format!("[{},{}]", with_file("0.4.0"), with_file("0.3.0"));
        let got = decide_for("0.3.0", &json, for_test, true).unwrap().unwrap();
        assert_eq!(got.version, "0.4.0");

        // Without a file name for this platform there is nothing to wait for.
        let got = decide_for("0.3.0", &format!("[{without}]"), |_| None, true).unwrap();
        assert_eq!(got.map(|a| a.version), Some("0.4.0".into()));
    }

    #[test]
    fn a_file_hosted_elsewhere_is_not_used() {
        let json = answer(
            "v0.3.0",
            PAGE,
            r#","assets":[{"name":"tenon-0.3.0-test","browser_download_url":"https://evil.example/x"},{"name":"SHA256SUMS","browser_download_url":"https://evil.example/s"}]"#,
        );
        let got = decide_for("0.2.0", &json, for_test, false)
            .unwrap()
            .unwrap();
        assert_eq!(got.download, None);
    }

    #[test]
    fn sums_files_are_parsed_in_text_and_binary_mode() {
        let hash = "a".repeat(64);
        let text = format!(
            "{hash}  tenon-0.3.0-windows-x64.exe\n{}  *other.zip\nnot a line\n",
            "B".repeat(64)
        );
        let sums = parse_sums(&text);
        assert_eq!(sums["tenon-0.3.0-windows-x64.exe"], hash);
        assert_eq!(sums["other.zip"], "b".repeat(64));
        assert_eq!(sums.len(), 2);
        assert!(parse_sums("abc  file\n").is_empty());
    }

    #[test]
    fn a_files_hash_is_computed() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("f");
        std::fs::write(&file, b"abc").unwrap();
        assert_eq!(
            sha256_file(&file).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}

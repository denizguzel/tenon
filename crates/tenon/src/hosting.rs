//! Web pages of a repository on its hosting service, from a remote URL.

/// The page of commit `sha` for a repository cloned from `remote`, or `None` when the URL
/// does not point at a web host (a local path, `file://`).
///
/// GitHub, Gitea and GitHub Enterprise use `/commit/<sha>`, GitLab `/-/commit/<sha>`,
/// bitbucket.org `/commits/<sha>`; Bitbucket Server (`/scm/` paths or SSH on port 7999)
/// `/projects/<P>/repos/<r>/commits/<sha>`. Unknown hosts get the GitHub form.
pub(crate) fn commit_url(remote: &str, sha: &str) -> Option<String> {
    let (base, kind) = page(remote)?;
    Some(match kind {
        Kind::GitLab => format!("{base}/-/commit/{sha}"),
        Kind::Bitbucket => format!("{base}/commits/{sha}"),
        Kind::Other => format!("{base}/commit/{sha}"),
    })
}

/// The home page of a repository cloned from `remote`; see [`commit_url`].
pub(crate) fn repo_url(remote: &str) -> Option<String> {
    page(remote).map(|(base, _)| base)
}

enum Kind {
    GitLab,
    /// bitbucket.org and Bitbucket Server, which share the commit path.
    Bitbucket,
    Other,
}

fn page(remote: &str) -> Option<(String, Kind)> {
    let (host, port, path) = split(remote)?;
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    if host.is_empty() || path.is_empty() {
        return None;
    }
    if let Some(rest) = path.strip_prefix("scm/").or(if port == Some("7999") {
        Some(path)
    } else {
        None
    }) {
        let (project, repo) = rest.split_once('/')?;
        let base = format!(
            "https://{host}/projects/{}/repos/{repo}",
            project.to_uppercase()
        );
        return Some((base, Kind::Bitbucket));
    }
    let base = format!("https://{host}/{path}");
    let kind = if host.contains("gitlab") {
        Kind::GitLab
    } else if host == "bitbucket.org" {
        Kind::Bitbucket
    } else {
        Kind::Other
    };
    Some((base, kind))
}

/// `(host, port, path)` of an `https://`, `http://`, `ssh://`, `git://` or scp-like
/// (`user@host:path`) URL.
fn split(remote: &str) -> Option<(&str, Option<&str>, &str)> {
    let remote = remote.trim();
    if let Some((scheme, rest)) = remote.split_once("://") {
        if !matches!(scheme, "https" | "http" | "ssh" | "git" | "git+ssh") {
            return None;
        }
        let (authority, path) = rest.split_once('/')?;
        let authority = authority.rsplit_once('@').map_or(authority, |(_, a)| a);
        let (host, port) = match authority.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        };
        return Some((host, port, path));
    }
    // scp-like: `[user@]host:path`, but not a Windows drive (`C:\...`) or a local path.
    let (authority, path) = remote.split_once(':')?;
    if authority.contains('/') || authority.contains('\\') || authority.len() < 2 {
        return None;
    }
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    Some((host, None, path))
}

#[cfg(test)]
mod tests {
    use super::{commit_url, repo_url};

    #[test]
    fn known_hosts() {
        let sha = "abc123";
        let cases = [
            (
                "https://github.com/o/r.git",
                "https://github.com/o/r/commit/abc123",
            ),
            (
                "git@github.com:o/r.git",
                "https://github.com/o/r/commit/abc123",
            ),
            (
                "ssh://git@github.com/o/r",
                "https://github.com/o/r/commit/abc123",
            ),
            (
                "git@gitlab.com:group/sub/r.git",
                "https://gitlab.com/group/sub/r/-/commit/abc123",
            ),
            (
                "https://user@bitbucket.org/team/r.git",
                "https://bitbucket.org/team/r/commits/abc123",
            ),
            (
                "https://bitbucket.example.com/scm/proj/r.git",
                "https://bitbucket.example.com/projects/PROJ/repos/r/commits/abc123",
            ),
            (
                "ssh://git@bitbucket.example.com:7999/proj/r.git",
                "https://bitbucket.example.com/projects/PROJ/repos/r/commits/abc123",
            ),
            (
                "https://git.example.com/o/r",
                "https://git.example.com/o/r/commit/abc123",
            ),
        ];
        for (remote, expected) in cases {
            assert_eq!(
                commit_url(remote, sha).as_deref(),
                Some(expected),
                "{remote}"
            );
        }
    }

    #[test]
    fn repository_pages() {
        let cases = [
            ("git@github.com:o/r.git", "https://github.com/o/r"),
            (
                "https://bitbucket.example.com/scm/proj/r.git",
                "https://bitbucket.example.com/projects/PROJ/repos/r",
            ),
        ];
        for (remote, expected) in cases {
            assert_eq!(repo_url(remote).as_deref(), Some(expected), "{remote}");
        }
        assert_eq!(repo_url("/tmp/repo.git"), None);
    }

    #[test]
    fn local_remotes_have_no_page() {
        for remote in [
            "/tmp/repo.git",
            "../repo",
            "file:///tmp/repo.git",
            r"C:\repos\r.git",
            "C:/repos/r.git",
        ] {
            assert_eq!(commit_url(remote, "abc"), None, "{remote}");
        }
    }
}

//! Web pages of a repository on its hosting service, from a remote URL. Well-known hosts
//! are recognized by name; the user maps other servers (a company GitLab or Bitbucket
//! Server) to their kind in Preferences > Integrations.

use serde::{Deserialize, Serialize};

/// Which web interface a server runs; it decides the shape of the page URLs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum ServiceKind {
    /// GitHub, GitHub Enterprise, Gitea and Forgejo.
    Github,
    Gitlab,
    /// bitbucket.org.
    Bitbucket,
    /// Bitbucket Server / Data Center.
    BitbucketServer,
}

impl ServiceKind {
    /// Every kind, in the order the preferences list them.
    pub(crate) const ALL: [ServiceKind; 4] = [
        ServiceKind::Github,
        ServiceKind::Gitlab,
        ServiceKind::Bitbucket,
        ServiceKind::BitbucketServer,
    ];
}

/// A server the user mapped to its kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct HostService {
    /// The host as it appears in remote URLs, optionally with `:port`; without a port it
    /// matches every port.
    pub(crate) host: String,
    pub(crate) kind: ServiceKind,
    /// Where its web pages live (`https://code.example.com/bitbucket`) when that differs
    /// from `https://<host>`.
    pub(crate) web: Option<String>,
}

impl HostService {
    /// A mapping from what the user typed: `host` may be a whole remote or web URL, from
    /// which the host (and a `:port`) is kept; `web` is optional. `None` without a host.
    pub(crate) fn new(host: &str, kind: ServiceKind, web: &str) -> Option<Self> {
        let host = host.trim();
        let host = host.split_once("://").map_or(host, |(_, rest)| rest);
        let host = host.split('/').next().unwrap_or_default();
        let host = host.rsplit_once('@').map_or(host, |(_, rest)| rest);
        // A pasted scp-like remote (`host:team/app.git`) keeps only the host; a numeric
        // `:port` stays.
        let host = match host.split_once(':') {
            Some((name, port)) if !port.chars().all(|c| c.is_ascii_digit()) => name,
            _ => host,
        };
        let web = web.trim().trim_end_matches('/');
        (!host.is_empty()).then(|| Self {
            host: host.to_owned(),
            kind,
            web: (!web.is_empty()).then(|| {
                if web.contains("://") {
                    web.to_owned()
                } else {
                    format!("https://{web}")
                }
            }),
        })
    }

    fn matches(&self, host: &str, port: Option<&str>) -> bool {
        match self.host.split_once(':') {
            Some((h, p)) => h.eq_ignore_ascii_case(host) && Some(p) == port,
            None => self.host.eq_ignore_ascii_case(host),
        }
    }
}

/// The page of commit `sha` for a repository cloned from `remote`, or `None` when the URL
/// does not point at a web host (a local path, `file://`).
///
/// GitHub-like hosts use `/commit/<sha>`, GitLab `/-/commit/<sha>`, bitbucket.org
/// `/commits/<sha>`, Bitbucket Server `/projects/<P>/repos/<r>/commits/<sha>`. Without a
/// mapping in `services`, hosts named `gitlab…` are GitLab, `/scm/` paths and SSH on port
/// 7999 Bitbucket Server, and other unknown hosts GitHub-like.
pub(crate) fn commit_url(remote: &str, sha: &str, services: &[HostService]) -> Option<String> {
    let (base, kind) = page(remote, services)?;
    Some(match kind {
        ServiceKind::Gitlab => format!("{base}/-/commit/{sha}"),
        ServiceKind::Bitbucket | ServiceKind::BitbucketServer => format!("{base}/commits/{sha}"),
        ServiceKind::Github => format!("{base}/commit/{sha}"),
    })
}

/// The page that opens a pull (merge) request from `branch` on the hosting service of
/// `remote`, into the repository's default branch; see [`commit_url`] for the hosts.
pub(crate) fn pull_request_url(
    remote: &str,
    branch: &str,
    services: &[HostService],
) -> Option<String> {
    let (base, kind) = page(remote, services)?;
    let branch = encode(branch);
    Some(match kind {
        ServiceKind::Gitlab => {
            format!("{base}/-/merge_requests/new?merge_request%5Bsource_branch%5D={branch}")
        }
        ServiceKind::Bitbucket => format!("{base}/pull-requests/new?source={branch}"),
        ServiceKind::BitbucketServer => {
            format!("{base}/pull-requests?create&sourceBranch=refs/heads/{branch}")
        }
        ServiceKind::Github => format!("{base}/compare/{branch}?expand=1"),
    })
}

/// `text` safe inside a URL path or query: everything but letters, digits and `-._~/`
/// percent-encoded.
fn encode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                (byte as char).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

/// The home page of a repository cloned from `remote`; see [`commit_url`].
pub(crate) fn repo_url(remote: &str, services: &[HostService]) -> Option<String> {
    page(remote, services).map(|(base, _)| base)
}

fn page(remote: &str, services: &[HostService]) -> Option<(String, ServiceKind)> {
    let (host, port, path) = split(remote)?;
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    if host.is_empty() || path.is_empty() {
        return None;
    }
    let service = services.iter().find(|service| service.matches(host, port));
    // Bitbucket Server clones over HTTP from `<context>/scm/<project>/<repo>`.
    let scm = match path.strip_prefix("scm/") {
        Some(rest) => Some(("", rest)),
        None => path.split_once("/scm/"),
    };
    let kind = match service {
        Some(service) => service.kind,
        None if scm.is_some() || port == Some("7999") => ServiceKind::BitbucketServer,
        None if host.contains("gitlab") => ServiceKind::Gitlab,
        None if host == "bitbucket.org" => ServiceKind::Bitbucket,
        None => ServiceKind::Github,
    };
    let web = |context: &str| match service.and_then(|service| service.web.as_deref()) {
        Some(web) => web.to_owned(),
        None if context.is_empty() => format!("https://{host}"),
        None => format!("https://{host}/{context}"),
    };
    if kind == ServiceKind::BitbucketServer {
        let (context, rest) = scm.unwrap_or(("", path));
        let (project, repo) = rest.split_once('/')?;
        let base = format!(
            "{}/projects/{}/repos/{repo}",
            web(context),
            project.to_uppercase()
        );
        return Some((base, kind));
    }
    Some((format!("{}/{path}", web("")), kind))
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
    use super::*;

    #[test]
    fn pull_request_pages() {
        let cases = [
            (
                "git@github.com:o/r.git",
                "https://github.com/o/r/compare/feature/x?expand=1",
            ),
            (
                "git@gitlab.com:g/r.git",
                "https://gitlab.com/g/r/-/merge_requests/new?merge_request%5Bsource_branch%5D=feature/x",
            ),
            (
                "https://bitbucket.org/team/r.git",
                "https://bitbucket.org/team/r/pull-requests/new?source=feature/x",
            ),
            (
                "https://bitbucket.example.com/scm/proj/r.git",
                "https://bitbucket.example.com/projects/PROJ/repos/r/pull-requests?create&sourceBranch=refs/heads/feature/x",
            ),
        ];
        for (remote, expected) in cases {
            assert_eq!(
                pull_request_url(remote, "feature/x", &[]).as_deref(),
                Some(expected),
                "{remote}"
            );
        }
        assert_eq!(
            pull_request_url("git@github.com:o/r.git", "fix #1", &[]).as_deref(),
            Some("https://github.com/o/r/compare/fix%20%231?expand=1")
        );
        assert_eq!(pull_request_url("/tmp/r.git", "main", &[]), None);
    }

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
                commit_url(remote, sha, &[]).as_deref(),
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
            assert_eq!(repo_url(remote, &[]).as_deref(), Some(expected), "{remote}");
        }
        assert_eq!(repo_url("/tmp/repo.git", &[]), None);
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
            assert_eq!(commit_url(remote, "abc", &[]), None, "{remote}");
        }
    }

    #[test]
    fn mapped_servers() {
        let services: Vec<HostService> = [
            ("git.example.com", ServiceKind::Gitlab, ""),
            (
                "ssh.example.com:7999",
                ServiceKind::BitbucketServer,
                "code.example.com/bitbucket/",
            ),
            ("https://forge.example.com/o/r", ServiceKind::Github, ""),
            ("  ", ServiceKind::Github, ""),
        ]
        .into_iter()
        .filter_map(|(host, kind, web)| HostService::new(host, kind, web))
        .collect();
        assert_eq!(services.len(), 3);
        assert_eq!(services[2].host, "forge.example.com");
        assert_eq!(
            services[1].web.as_deref(),
            Some("https://code.example.com/bitbucket")
        );
        assert_eq!(
            HostService::new("git@git.example.com:team/app.git", ServiceKind::Gitlab, "")
                .map(|s| s.host),
            Some("git.example.com".to_owned())
        );
        let cases = [
            (
                "git@git.example.com:team/app.git",
                "https://git.example.com/team/app/-/commit/abc",
            ),
            (
                "ssh://git@ssh.example.com:7999/proj/app.git",
                "https://code.example.com/bitbucket/projects/PROJ/repos/app/commits/abc",
            ),
            // Another port on that host is not the mapped server.
            (
                "ssh://git@ssh.example.com:22/proj/app.git",
                "https://ssh.example.com/proj/app/commit/abc",
            ),
            (
                "https://forge.example.com/o/r.git",
                "https://forge.example.com/o/r/commit/abc",
            ),
            // Without a mapping: a Bitbucket Server under a context path.
            (
                "https://code.example.com/bitbucket/scm/proj/app.git",
                "https://code.example.com/bitbucket/projects/PROJ/repos/app/commits/abc",
            ),
        ];
        for (remote, expected) in cases {
            assert_eq!(
                commit_url(remote, "abc", &services).as_deref(),
                Some(expected),
                "{remote}"
            );
        }
        assert_eq!(
            pull_request_url("git@git.example.com:team/app.git", "x", &services).as_deref(),
            Some(
                "https://git.example.com/team/app/-/merge_requests/new?merge_request%5Bsource_branch%5D=x"
            )
        );
    }
}

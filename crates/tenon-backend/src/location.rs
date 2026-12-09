//! Where a path points: this machine, or a WSL distribution seen from Windows.

/// The result of [`locate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    /// A path the local backend can open as is.
    Local(String),
    /// A path inside a WSL distribution, e.g. `\\wsl.localhost\Ubuntu\home\me\repo`.
    /// `path` is the Linux path (`/home/me/repo`).
    Wsl { distro: String, path: String },
}

/// UNC prefixes Windows uses for WSL file systems, longest first. Compared without regard
/// to case, after turning `/` into `\`.
const WSL_PREFIXES: [&str; 4] = [
    r"\\?\UNC\wsl.localhost\",
    r"\\?\UNC\wsl$\",
    r"\\wsl.localhost\",
    r"\\wsl$\",
];

/// Classifies `path`. Paths inside WSL must not be opened through the UNC share: Windows
/// cannot watch them (`ReadDirectoryChangesW` fails there) and every read crosses 9P.
pub fn locate(path: &str) -> Location {
    let normalized = path.replace('/', "\\");
    for prefix in WSL_PREFIXES {
        let Some(head) = normalized.get(..prefix.len()) else {
            continue;
        };
        if !head.eq_ignore_ascii_case(prefix) {
            continue;
        }
        let rest = &normalized[prefix.len()..];
        let mut parts = rest.split('\\').filter(|part| !part.is_empty());
        let Some(distro) = parts.next() else { break };
        let linux_path = format!("/{}", parts.collect::<Vec<_>>().join("/"));
        return Location::Wsl {
            distro: distro.to_owned(),
            path: linux_path,
        };
    }
    Location::Local(path.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wsl(distro: &str, path: &str) -> Location {
        Location::Wsl {
            distro: distro.into(),
            path: path.into(),
        }
    }

    #[test]
    fn wsl_paths() {
        assert_eq!(
            locate(r"\\wsl.localhost\Ubuntu\home\me\repo"),
            wsl("Ubuntu", "/home/me/repo")
        );
        assert_eq!(
            locate(r"\\wsl$\Ubuntu-24.04\home\me\"),
            wsl("Ubuntu-24.04", "/home/me")
        );
        assert_eq!(locate(r"\\WSL.LOCALHOST\Debian"), wsl("Debian", "/"));
        assert_eq!(
            locate(r"\\?\UNC\wsl.localhost\Ubuntu\srv"),
            wsl("Ubuntu", "/srv")
        );
        assert_eq!(
            locate("//wsl.localhost/Ubuntu/home/me"),
            wsl("Ubuntu", "/home/me")
        );
        assert_eq!(
            locate(r"\\wsl.localhost\Ubuntu\a\\b"),
            wsl("Ubuntu", "/a/b")
        );
    }

    #[test]
    fn local_paths() {
        for path in [
            r"C:\src\repo",
            "/home/me/repo",
            r"\\server\share\repo",
            r"\\wsl.localhost\",
            "ü",
        ] {
            assert_eq!(locate(path), Location::Local(path.into()), "{path}");
        }
    }
}

//! Path helpers for cloning: a repository's name from its URL, and joining a folder chosen
//! by the user with a name, in that folder's own path syntax (Windows or WSL UNC).

/// The directory name `git clone` would pick for `url`: its last path segment without
/// `.git`. Works for `https://host/a/b.git`, `git@host:a/b.git` and local paths.
pub(crate) fn repo_name_from_url(url: &str) -> Option<String> {
    let trimmed = url.trim().trim_end_matches(['/', '\\']);
    let last = trimmed.rsplit(['/', '\\', ':']).next()?;
    let name = last.strip_suffix(".git").unwrap_or(last);
    (!name.is_empty()).then(|| name.to_owned())
}

/// `folder` joined with `name`, using the separator `folder` already uses.
pub(crate) fn join(folder: &str, name: &str) -> String {
    let separator = if folder.contains('\\') { '\\' } else { '/' };
    let folder = folder.trim().trim_end_matches(['/', '\\']);
    format!("{folder}{separator}{name}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_urls() {
        assert_eq!(
            repo_name_from_url("https://github.com/me/tenon.git").as_deref(),
            Some("tenon")
        );
        assert_eq!(
            repo_name_from_url("git@github.com:me/tenon.git").as_deref(),
            Some("tenon")
        );
        assert_eq!(
            repo_name_from_url("https://example.com/repo/").as_deref(),
            Some("repo")
        );
        assert_eq!(repo_name_from_url("C:\\src\\lib").as_deref(), Some("lib"));
        assert_eq!(repo_name_from_url("host:x.git").as_deref(), Some("x"));
        assert_eq!(repo_name_from_url("  ").as_deref(), None);
        assert_eq!(repo_name_from_url(".git"), None);
    }

    #[test]
    fn joins_in_the_folder_syntax() {
        assert_eq!(join("C:\\src\\", "tenon"), "C:\\src\\tenon");
        assert_eq!(
            join("\\\\wsl.localhost\\Ubuntu\\home\\me", "tenon"),
            "\\\\wsl.localhost\\Ubuntu\\home\\me\\tenon"
        );
        assert_eq!(join("/home/me/", "tenon"), "/home/me/tenon");
    }
}

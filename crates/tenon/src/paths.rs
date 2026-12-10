//! Path helpers: a repository's name from its URL, joining a folder chosen by the user with
//! a name in that folder's own syntax (Windows or WSL UNC), and backend paths as the UI sees
//! them.

/// The directory name `git clone` would pick for `url`: its last path segment without
/// `.git`. Works for `https://host/a/b.git`, `git@host:a/b.git` and local paths.
pub(crate) fn repo_name_from_url(url: &str) -> Option<String> {
    let trimmed = url.trim().trim_end_matches(['/', '\\']);
    let last = trimmed.rsplit(['/', '\\', ':']).next()?;
    let name = last.strip_suffix(".git").unwrap_or(last);
    (!name.is_empty()).then(|| name.to_owned())
}

/// The path the UI opens for `backend_path`, a path reported by the backend: in WSL that
/// is a Linux path, reached from Windows through `\\wsl.localhost\<distro>`.
pub(crate) fn from_backend(distro: Option<&str>, backend_path: &str) -> String {
    match distro {
        Some(distro) => format!(
            "\\\\wsl.localhost\\{distro}{}",
            backend_path.replace('/', "\\")
        ),
        None => backend_path.to_owned(),
    }
}

/// `folder` joined with `name`, using the separator `folder` already uses.
pub(crate) fn join(folder: &str, name: &str) -> String {
    let separator = if folder.contains('\\') { '\\' } else { '/' };
    let folder = folder.trim().trim_end_matches(['/', '\\']);
    format!("{folder}{separator}{name}")
}

/// The highlighter's name for the language of `path` (as gpui-kit's diff detects it),
/// `"text"` when there is none. Only the file name counts; paths may come from another
/// platform.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn syntax_language(path: &str) -> &'static str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or("").to_lowercase();
    match name.as_str() {
        "makefile" | "gnumakefile" => return "make",
        "cmakelists.txt" => return "cmake",
        "cargo.lock" => return "toml",
        _ => {}
    }
    let Some((_, extension)) = name.rsplit_once('.') else {
        return "text";
    };
    match extension {
        "rs" => "rust",
        "toml" => "toml",
        "js" | "jsx" | "mjs" | "cjs" => "javascript",
        "ts" | "mts" | "cts" => "typescript",
        "tsx" => "tsx",
        "json" | "jsonc" => "json",
        "md" | "mdx" => "markdown",
        "yaml" | "yml" => "yaml",
        "py" | "pyi" => "python",
        "go" => "go",
        "c" | "h" => "c",
        "cc" | "cpp" | "cxx" | "hpp" | "hxx" => "cpp",
        "cs" => "csharp",
        "java" => "java",
        "kt" | "kts" => "kotlin",
        "swift" => "swift",
        "rb" => "ruby",
        "php" | "phtml" => "php",
        "lua" => "lua",
        "sh" | "bash" => "bash",
        "sql" => "sql",
        "html" | "htm" => "html",
        "css" | "scss" => "css",
        "scala" => "scala",
        "zig" => "zig",
        "proto" => "proto",
        "graphql" | "gql" => "graphql",
        "ex" | "exs" => "elixir",
        "svelte" => "svelte",
        "astro" => "astro",
        "erb" => "erb",
        "ejs" => "ejs",
        "cmake" => "cmake",
        "diff" | "patch" => "diff",
        _ => "text",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn syntax_languages_come_from_the_file_name() {
        assert_eq!(syntax_language("crates/tenon/src/main.rs"), "rust");
        assert_eq!(syntax_language(r"C:\\src\\App.TSX"), "tsx");
        assert_eq!(syntax_language("Makefile"), "make");
        assert_eq!(syntax_language("Cargo.lock"), "toml");
        assert_eq!(syntax_language("a.dir/README"), "text");
        assert_eq!(syntax_language("yarn.lock"), "text");
    }

    #[test]
    fn backend_paths() {
        assert_eq!(
            from_backend(Some("Ubuntu"), "/home/me/tenon-feature"),
            r"\\wsl.localhost\Ubuntu\home\me\tenon-feature"
        );
        assert_eq!(from_backend(None, r"C:\src\x"), r"C:\src\x");
    }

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

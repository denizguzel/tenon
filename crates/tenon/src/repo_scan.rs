//! Finding repositories in the source folders (Preferences > General) and laying them out
//! as a tree of the folders between, for the Start page. GPUI-free.

use std::path::Path;

/// How many folders deep repositories are looked for below a source folder.
pub(crate) const DEPTH: usize = 3;

/// Folders never looked into: dependencies and build output, which are large and never
/// hold repositories of their own.
const SKIPPED: [&str; 4] = ["node_modules", "target", "vendor", "build"];

/// The repositories in `folder` and the folders below it, up to `depth` levels, not
/// looking inside repositories or hidden folders. Sorted case-insensitively by path.
pub(crate) fn scan(folder: &str, depth: usize) -> Vec<String> {
    let mut found = Vec::new();
    walk(Path::new(folder), depth, &mut found);
    found.sort_by_key(|path| path.to_lowercase());
    found
}

fn walk(dir: &Path, depth: usize, found: &mut Vec<String>) {
    if depth == 0 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || SKIPPED.contains(&name.as_ref()) {
            continue;
        }
        let path = entry.path();
        if path.join(".git").exists() {
            found.push(path.display().to_string());
        } else {
            walk(&path, depth - 1, found);
        }
    }
}

/// A row of a source folder's tree: a folder between it and its repositories, or a
/// repository. `depth` counts from the source folder's children.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Row {
    Folder { name: String, depth: usize },
    Repo { path: String, depth: usize },
}

/// `repos` (inside `root`, as [`scan`] returns them) as a tree: each folder once, before
/// what it holds.
pub(crate) fn tree(root: &str, repos: &[String]) -> Vec<Row> {
    let root = root.trim_end_matches(['/', '\\']);
    let mut rows = Vec::new();
    let mut open: Vec<String> = Vec::new();
    for path in repos {
        let relative = path
            .get(root.len()..)
            .unwrap_or(path)
            .trim_start_matches(['/', '\\']);
        let mut parts: Vec<&str> = relative.split(['/', '\\']).collect();
        parts.pop();
        let shared = open
            .iter()
            .zip(&parts)
            .take_while(|(a, b)| a.as_str() == **b)
            .count();
        open.truncate(shared);
        for (depth, part) in parts.iter().enumerate().skip(shared) {
            rows.push(Row::Folder {
                name: (*part).to_owned(),
                depth,
            });
            open.push((*part).to_owned());
        }
        rows.push(Row::Repo {
            path: path.clone(),
            depth: parts.len(),
        });
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_nested_repositories_without_entering_them() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for repo in [
            "a",
            "group/b",
            "group/deeper/c",
            "a/inner",
            "node_modules/x",
            ".hidden/y",
        ] {
            std::fs::create_dir_all(root.join(repo).join(".git")).unwrap();
        }
        std::fs::create_dir_all(root.join("one/two/three/too-deep/.git")).unwrap();
        let found = scan(&root.display().to_string(), DEPTH);
        let relative: Vec<String> = found
            .iter()
            .map(|path| {
                Path::new(path)
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        assert_eq!(relative, ["a", "group/b", "group/deeper/c"]);
    }

    #[test]
    fn lays_repositories_out_under_their_folders() {
        let repos: Vec<String> = [
            "/src/a",
            "/src/group/b",
            "/src/group/deeper/c",
            "/src/group/d",
            "/src/z",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let folder = |name: &str, depth| Row::Folder {
            name: name.into(),
            depth,
        };
        let repo = |path: &str, depth| Row::Repo {
            path: path.into(),
            depth,
        };
        assert_eq!(
            tree("/src/", &repos),
            [
                repo("/src/a", 0),
                folder("group", 0),
                repo("/src/group/b", 1),
                folder("deeper", 1),
                repo("/src/group/deeper/c", 2),
                repo("/src/group/d", 1),
                repo("/src/z", 0),
            ]
        );
    }
}

#![cfg_attr(not(windows), allow(dead_code))]

//! Branch names with `/` shown as folders in the sidebar: `feature/login` is
//! `login` inside a `feature` folder. GPUI-free.

use std::collections::BTreeMap;

/// One sidebar row.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum TreeRow<'a, T> {
    Folder {
        /// Unique across sections: `<key_prefix>:<folder path>`.
        key: String,
        name: &'a str,
        depth: usize,
        expanded: bool,
        /// Items anywhere below the folder.
        count: usize,
    },
    Item {
        item: &'a T,
        /// The last segment of the name.
        label: &'a str,
        depth: usize,
    },
}

/// The rows for `items`, folders first at every level, each group in the order given.
/// Children of collapsed folders are left out; with `expand_all` (e.g. while filtering)
/// every folder is open.
pub(crate) fn rows<'a, T>(
    items: &[&'a T],
    name: impl Fn(&'a T) -> &'a str,
    key_prefix: &str,
    depth: usize,
    expand_all: bool,
    is_expanded: impl Fn(&str) -> bool,
) -> Vec<TreeRow<'a, T>> {
    let entries = items.iter().map(|item| (name(item), *item)).collect();
    let mut out = Vec::new();
    let options = Options {
        key_prefix,
        expand_all,
        is_expanded: &is_expanded,
    };
    build(entries, "", depth, &options, &mut out);
    out
}

/// The keys of the folders `name` is inside, outermost first: `a/b/c` is in `a` and `a/b`.
pub(crate) fn folder_keys(key_prefix: &str, name: &str) -> Vec<String> {
    let segments: Vec<&str> = name.split('/').collect();
    (1..segments.len())
        .map(|end| format!("{key_prefix}:{}", segments[..end].join("/")))
        .collect()
}

struct Options<'p> {
    key_prefix: &'p str,
    expand_all: bool,
    is_expanded: &'p dyn Fn(&str) -> bool,
}

fn build<'a, T>(
    entries: Vec<(&'a str, &'a T)>,
    prefix: &str,
    depth: usize,
    options: &Options<'_>,
    out: &mut Vec<TreeRow<'a, T>>,
) {
    let mut folders: BTreeMap<&'a str, Vec<(&'a str, &'a T)>> = BTreeMap::new();
    let mut leaves = Vec::new();
    for (rest, item) in entries {
        match rest.split_once('/') {
            Some((head, tail)) if !head.is_empty() && !tail.is_empty() => {
                folders.entry(head).or_default().push((tail, item));
            }
            _ => leaves.push((rest, item)),
        }
    }
    for (folder, children) in folders {
        let path = if prefix.is_empty() {
            folder.to_owned()
        } else {
            format!("{prefix}/{folder}")
        };
        let key = format!("{}:{path}", options.key_prefix);
        let expanded = options.expand_all || (options.is_expanded)(&key);
        out.push(TreeRow::Folder {
            key,
            name: folder,
            depth,
            expanded,
            count: children.len(),
        });
        if expanded {
            build(children, &path, depth + 1, options, out);
        }
    }
    for (label, item) in leaves {
        out.push(TreeRow::Item { item, label, depth });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(names: &[&str], expand_all: bool, open: &[&str]) -> Vec<String> {
        let items: Vec<&&str> = names.iter().collect();
        rows(&items, |n| n, "b", 1, expand_all, |key| open.contains(&key))
            .into_iter()
            .map(|row| match row {
                TreeRow::Folder {
                    key,
                    name,
                    depth,
                    expanded,
                    count,
                } => format!(
                    "{depth}{}{name}/ ({count}) {key}",
                    if expanded { "-" } else { "+" }
                ),
                TreeRow::Item { label, depth, .. } => format!("{depth} {label}"),
            })
            .collect()
    }

    #[test]
    fn keys_of_the_enclosing_folders() {
        assert_eq!(folder_keys("b", "a/b/c"), ["b:a", "b:a/b"]);
        assert!(folder_keys("b", "main").is_empty());
    }

    const NAMES: [&str; 5] = ["ag/fix/a", "ag/index", "main", "topic/", "zed"];

    #[test]
    fn folders_start_collapsed() {
        assert_eq!(
            render(&NAMES, false, &[]),
            ["1+ag/ (2) b:ag", "1 main", "1 topic/", "1 zed"]
        );
    }

    #[test]
    fn open_folders_show_their_children() {
        assert_eq!(
            render(&NAMES, false, &["b:ag"]),
            [
                "1-ag/ (2) b:ag",
                "2+fix/ (1) b:ag/fix",
                "2 index",
                "1 main",
                "1 topic/",
                "1 zed"
            ]
        );
        assert_eq!(
            render(&NAMES, true, &[]),
            [
                "1-ag/ (2) b:ag",
                "2-fix/ (1) b:ag/fix",
                "3 a",
                "2 index",
                "1 main",
                "1 topic/",
                "1 zed"
            ]
        );
    }
}

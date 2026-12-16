//! GPUI-free tree logic: folders from paths, what is visible, keyboard moves and the
//! selection of several rows. Components in this area draw what these functions decide.

use std::collections::{BTreeMap, HashSet};

/// One line of a tree built from paths, in display order (folders before files at every
/// level; files in the order given).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathLine {
    Folder {
        /// What the row shows: one folder, or a chain joined by `/` when compacted.
        name: String,
        /// The (last) folder's path, `a/b`; unique, so it is the expansion key.
        path: String,
        depth: usize,
        /// Files anywhere below.
        leaves: usize,
    },
    Leaf {
        /// The entry's position in the input.
        index: usize,
        /// The last segment of the path (the whole text when it ends in `/`).
        name: String,
        depth: usize,
    },
}

impl PathLine {
    pub fn depth(&self) -> usize {
        match self {
            PathLine::Folder { depth, .. } | PathLine::Leaf { depth, .. } => *depth,
        }
    }
}

#[derive(Default)]
struct Node {
    folders: BTreeMap<String, Node>,
    leaves: Vec<(usize, String)>,
    total: usize,
}

/// The lines of the tree `paths` make. With `compact`, a folder whose only child is a folder
/// is joined with it (`crates/tenon`), as editors do.
pub fn path_tree<'a>(paths: impl IntoIterator<Item = &'a str>, compact: bool) -> Vec<PathLine> {
    let mut root = Node::default();
    for (index, path) in paths.into_iter().enumerate() {
        let mut node = &mut root;
        let mut rest = path;
        loop {
            node.total += 1;
            match rest.split_once('/') {
                Some((head, tail)) if !head.is_empty() && !tail.is_empty() => {
                    node = node.folders.entry(head.to_owned()).or_default();
                    rest = tail;
                }
                _ => {
                    node.leaves.push((index, rest.to_owned()));
                    break;
                }
            }
        }
    }
    let mut out = Vec::new();
    emit(&root, "", 0, compact, &mut out);
    out
}

fn emit(node: &Node, prefix: &str, depth: usize, compact: bool, out: &mut Vec<PathLine>) {
    for (name, child) in &node.folders {
        let (mut name, mut path, mut child) = (name.clone(), join(prefix, name), child);
        while compact
            && child.leaves.is_empty()
            && child.folders.len() == 1
            && let Some((next, node)) = child.folders.iter().next()
        {
            name = format!("{name}/{next}");
            path = join(&path, next);
            child = node;
        }
        out.push(PathLine::Folder {
            name,
            path: path.clone(),
            depth,
            leaves: child.total,
        });
        emit(child, &path, depth + 1, compact, out);
    }
    for (index, name) in &node.leaves {
        out.push(PathLine::Leaf {
            index: *index,
            name: name.clone(),
            depth,
        });
    }
}

fn join(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_owned()
    } else {
        format!("{prefix}/{name}")
    }
}

/// The indexes of the lines that show: everything except what is inside a folder for which
/// `collapsed(path)` is true.
pub fn visible_lines(lines: &[PathLine], collapsed: impl Fn(&str) -> bool) -> Vec<usize> {
    let mut out = Vec::with_capacity(lines.len());
    let mut hiding: Option<usize> = None;
    for (ix, line) in lines.iter().enumerate() {
        if let Some(depth) = hiding {
            if line.depth() > depth {
                continue;
            }
            hiding = None;
        }
        if let PathLine::Folder { path, depth, .. } = line
            && collapsed(path)
        {
            hiding = Some(*depth);
        }
        out.push(ix);
    }
    out
}

/// The lines inside the folder at `ix`: the range after it, until a line as shallow as it.
pub fn subtree(lines: &[PathLine], ix: usize) -> std::ops::Range<usize> {
    let Some(line) = lines.get(ix) else {
        return ix..ix;
    };
    let depth = line.depth();
    let end = (ix + 1..lines.len())
        .find(|&j| lines[j].depth() <= depth)
        .unwrap_or(lines.len());
    ix + 1..end
}

/// The paths of the folders `path` is inside, outermost first: `a/b/c` is in `a` and `a/b`.
pub fn ancestors(path: &str) -> Vec<String> {
    let segments: Vec<&str> = path.split('/').collect();
    (1..segments.len())
        .map(|end| segments[..end].join("/"))
        .collect()
}

/// Which folders are open, by key. Folders start closed.
#[derive(Debug, Default, Clone)]
pub struct Expansion {
    open: HashSet<String>,
}

impl Expansion {
    pub fn is_open(&self, key: &str) -> bool {
        self.open.contains(key)
    }

    /// Opens or closes `key`; returns whether it is open now.
    pub fn toggle(&mut self, key: &str) -> bool {
        if self.open.remove(key) {
            false
        } else {
            self.open.insert(key.to_owned());
            true
        }
    }

    pub fn set(&mut self, key: &str, open: bool) {
        if open {
            self.open.insert(key.to_owned());
        } else {
            self.open.remove(key);
        }
    }

    /// Opens every key (to reveal a row inside folders).
    pub fn open_all(&mut self, keys: impl IntoIterator<Item = String>) {
        self.open.extend(keys);
    }

    pub fn clear(&mut self) {
        self.open.clear();
    }
}

/// A visible row as the keyboard sees it: how deep it is (section headers at 0) and, for a
/// row that opens and closes, whether it is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NavRow {
    pub depth: usize,
    pub expanded: Option<bool>,
}

/// What Left or Right does on a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavMove {
    /// Close the row (Left on an open one).
    Collapse,
    /// Open the row (Right on a closed one).
    Expand,
    /// Move the cursor to this row: Left to the parent, Right to the first child.
    Select(usize),
    Stay,
}

/// The row `delta` rows from `current`, stopping at the first and the last; the first row
/// when there is no cursor yet.
pub fn nav_step(len: usize, current: Option<usize>, delta: isize) -> Option<usize> {
    let last = len.checked_sub(1)?;
    Some(current.map_or(0, |ix| ix.min(last).saturating_add_signed(delta).min(last)))
}

/// The row `ix` is inside: the nearest row above it that is less deep.
pub fn nav_parent(rows: &[NavRow], ix: usize) -> Option<usize> {
    let depth = rows.get(ix)?.depth;
    rows[..ix].iter().rposition(|row| row.depth < depth)
}

/// Left: an open row closes, anything else moves to its parent.
pub fn nav_left(rows: &[NavRow], ix: usize) -> NavMove {
    match rows.get(ix) {
        Some(NavRow {
            expanded: Some(true),
            ..
        }) => NavMove::Collapse,
        Some(_) => nav_parent(rows, ix).map_or(NavMove::Stay, NavMove::Select),
        None => NavMove::Stay,
    }
}

/// Right: a closed row opens, an open one moves to its first child.
pub fn nav_right(rows: &[NavRow], ix: usize) -> NavMove {
    match rows.get(ix) {
        Some(NavRow {
            expanded: Some(false),
            ..
        }) => NavMove::Expand,
        Some(NavRow {
            expanded: Some(true),
            depth,
        }) if rows.get(ix + 1).is_some_and(|next| next.depth > *depth) => NavMove::Select(ix + 1),
        _ => NavMove::Stay,
    }
}

/// The picked rows, in the order they were picked, and the one a Shift click extends from.
#[derive(Debug, Clone)]
pub struct RowSelection<K> {
    picked: Vec<K>,
    anchor: Option<K>,
}

impl<K> Default for RowSelection<K> {
    fn default() -> Self {
        Self {
            picked: Vec::new(),
            anchor: None,
        }
    }
}

impl<K: Clone + PartialEq> RowSelection<K> {
    pub fn picked(&self) -> &[K] {
        &self.picked
    }

    pub fn len(&self) -> usize {
        self.picked.len()
    }

    pub fn is_empty(&self) -> bool {
        self.picked.is_empty()
    }

    /// Whether more than one row is picked: bulk actions show then.
    pub fn is_multiple(&self) -> bool {
        self.picked.len() > 1
    }

    pub fn contains(&self, key: &K) -> bool {
        self.picked.contains(key)
    }

    /// A plain click: only this one.
    pub fn click(&mut self, key: K) {
        self.picked = vec![key.clone()];
        self.anchor = Some(key);
    }

    /// A Ctrl (Cmd) click: adds it, or takes it out again.
    pub fn toggle(&mut self, key: K) {
        if let Some(ix) = self.picked.iter().position(|p| *p == key) {
            self.picked.remove(ix);
        } else {
            self.picked.push(key.clone());
        }
        self.anchor = Some(key);
    }

    /// A Shift click: every row from the anchor to `to`, in the list's `order`. Without an
    /// anchor (or one no longer shown) it is a plain click.
    pub fn extend(&mut self, order: &[K], to: K) {
        let from = self
            .anchor
            .as_ref()
            .and_then(|anchor| order.iter().position(|p| p == anchor));
        let (Some(from), Some(to_ix)) = (from, order.iter().position(|p| *p == to)) else {
            self.click(to);
            return;
        };
        let (start, end) = (from.min(to_ix), from.max(to_ix));
        self.picked = order[start..=end].to_vec();
    }

    /// Every row of `order` (Ctrl+A).
    pub fn select_all(&mut self, order: &[K]) {
        self.picked = order.to_vec();
        self.anchor = order.first().cloned();
    }

    /// Replaces the selection.
    pub fn set(&mut self, picked: Vec<K>) {
        self.anchor = picked.first().cloned();
        self.picked = picked;
    }

    pub fn clear(&mut self) {
        self.picked.clear();
        self.anchor = None;
    }

    /// Drops rows that are gone (deleted, or a refresh no longer lists them).
    pub fn retain(&mut self, keep: impl Fn(&K) -> bool) {
        self.picked.retain(|key| keep(key));
        if self
            .anchor
            .as_ref()
            .is_some_and(|anchor| !self.picked.contains(anchor))
        {
            self.anchor = self.picked.first().cloned();
        }
    }
}

/// Whether a section header shows its count: a closed section always says how much it
/// holds, an open one only when the user asked for counts (`always`); an empty one never.
pub fn shows_count(count: usize, collapsed: bool, always: bool) -> bool {
    count > 0 && (collapsed || always)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn describe(lines: &[PathLine]) -> Vec<String> {
        lines
            .iter()
            .map(|line| match line {
                PathLine::Folder {
                    name,
                    path,
                    depth,
                    leaves,
                } => format!("{depth}{name}/ ({leaves}) {path}"),
                PathLine::Leaf { name, depth, index } => format!("{depth} {name} #{index}"),
            })
            .collect()
    }

    #[test]
    fn folders_come_first_and_files_keep_their_order() {
        let lines = path_tree(["z.rs", "src/b.rs", "src/a.rs", "a.rs"], false);
        assert_eq!(
            describe(&lines),
            [
                "0src/ (2) src",
                "1 b.rs #1",
                "1 a.rs #2",
                "0 z.rs #0",
                "0 a.rs #3"
            ]
        );
    }

    #[test]
    fn single_child_folders_join_when_compacted() {
        let paths = ["crates/tenon/src/a.rs", "crates/tenon/src/b.rs", "x.md"];
        assert_eq!(
            describe(&path_tree(paths, true)),
            [
                "0crates/tenon/src/ (2) crates/tenon/src",
                "1 a.rs #0",
                "1 b.rs #1",
                "0 x.md #2"
            ]
        );
        assert_eq!(path_tree(paths, false).len(), 6);
        // A folder with a file of its own stays apart from its only subfolder.
        let lines = path_tree(["a/f", "a/b/g"], true);
        assert_eq!(
            describe(&lines),
            ["0a/ (2) a", "1b/ (1) a/b", "2 g #1", "1 f #0"]
        );
    }

    #[test]
    fn odd_names_stay_leaves() {
        let lines = path_tree(["topic/", "/x", "main"], false);
        assert!(lines.iter().all(|l| matches!(l, PathLine::Leaf { .. })));
    }

    #[test]
    fn collapsed_folders_hide_their_subtree() {
        let lines = path_tree(["a/b/c", "a/d", "e"], false);
        let all = visible_lines(&lines, |_| false);
        assert_eq!(all.len(), lines.len());
        let hidden = visible_lines(&lines, |path| path == "a");
        assert_eq!(hidden, [0, 4]);
        let inner = visible_lines(&lines, |path| path == "a/b");
        assert_eq!(inner, [0, 1, 3, 4]);
        assert_eq!(subtree(&lines, 0), 1..4);
        assert_eq!(subtree(&lines, 1), 2..3);
        assert_eq!(subtree(&lines, 9), 9..9);
    }

    #[test]
    fn ancestors_of_a_path() {
        assert_eq!(ancestors("a/b/c"), ["a", "a/b"]);
        assert!(ancestors("main").is_empty());
    }

    #[test]
    fn expansion_toggles() {
        let mut open = Expansion::default();
        assert!(!open.is_open("a"));
        assert!(open.toggle("a"));
        assert!(open.is_open("a"));
        assert!(!open.toggle("a"));
        open.open_all(ancestors("x/y/z"));
        assert!(open.is_open("x") && open.is_open("x/y"));
        open.set("x", false);
        assert!(!open.is_open("x"));
    }

    fn nav(rows: &[(usize, Option<bool>)]) -> Vec<NavRow> {
        rows.iter()
            .map(|&(depth, expanded)| NavRow { depth, expanded })
            .collect()
    }

    #[test]
    fn keyboard_steps() {
        assert_eq!(nav_step(0, None, 1), None);
        assert_eq!(nav_step(3, None, 1), Some(0));
        assert_eq!(nav_step(3, Some(0), 1), Some(1));
        assert_eq!(nav_step(3, Some(2), 1), Some(2));
        assert_eq!(nav_step(3, Some(1), -5), Some(0));
        assert_eq!(nav_step(3, Some(9), 0), Some(2));
    }

    #[test]
    fn keyboard_left_and_right() {
        let rows = nav(&[
            (0, Some(true)),
            (1, None),
            (1, Some(true)),
            (2, None),
            (0, Some(false)),
            (0, None),
        ]);
        assert_eq!(nav_parent(&rows, 3), Some(2));
        assert_eq!(nav_parent(&rows, 4), None);
        assert_eq!(nav_left(&rows, 3), NavMove::Select(2));
        assert_eq!(nav_left(&rows, 2), NavMove::Collapse);
        assert_eq!(nav_left(&rows, 4), NavMove::Stay);
        assert_eq!(nav_right(&rows, 0), NavMove::Select(1));
        assert_eq!(nav_right(&rows, 4), NavMove::Expand);
        assert_eq!(nav_right(&rows, 3), NavMove::Stay);
        let rows = nav(&[(1, Some(true)), (1, None)]);
        assert_eq!(nav_right(&rows, 0), NavMove::Stay);
    }

    #[test]
    fn clicks_toggle_and_extend() {
        let order = ["a", "b", "c", "d"];
        let mut selection = RowSelection::default();
        selection.click("b");
        selection.toggle("d");
        assert_eq!(selection.len(), 2);
        assert!(selection.is_multiple());
        selection.extend(&order, "a");
        assert_eq!(selection.picked(), &order[..]);
        selection.extend(&order, "c");
        assert_eq!(selection.picked(), &order[2..]);
        selection.toggle("c");
        assert_eq!(selection.picked(), &["d"]);
        selection.clear();
        selection.extend(&order, "a");
        assert_eq!(selection.picked(), &["a"]);
        selection.select_all(&order);
        assert_eq!(selection.len(), 4);
        selection.retain(|k| *k != "a");
        assert_eq!(selection.picked(), &["b", "c", "d"]);
        selection.set(vec!["c"]);
        assert!(selection.contains(&"c") && !selection.is_empty());
    }

    #[test]
    fn counts_show_on_closed_sections() {
        assert!(shows_count(3, true, false));
        assert!(!shows_count(3, false, false));
        assert!(shows_count(3, false, true));
        assert!(!shows_count(0, true, true));
    }
}

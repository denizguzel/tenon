//! Selecting rows, clicking and keyboard handling in the file lists, and the actions on
//! files (stage, unstage, discard, open).

use std::collections::BTreeSet;

use gpui_kit::{App, ClickEvent, Context, KeyDownEvent, ScrollStrategy, Window};
use tenon_model::Operation;

use super::LocalChangesView;
use crate::changes::Section;
use crate::i18n::fl;
use crate::ui::dialogs;

impl LocalChangesView {
    /// Makes `path` the only selected file, clearing the other list's selection.
    pub(super) fn select_only(&mut self, section: Section, path: &str) {
        let other = match section {
            Section::Unstaged => Section::Staged,
            Section::Staged => Section::Unstaged,
        };
        self.list_mut(other).selected.clear();
        self.list_mut(other).folders.clear();
        let list = self.list_mut(section);
        let ix = list.index_of(path);
        list.selected.clear();
        list.folders.clear();
        list.selected.insert(path.to_owned());
        list.anchor = ix;
        if let Some(ix) = ix {
            list.scroll
                .scroll_to_item(list.line_of(ix), ScrollStrategy::Nearest);
            self.cursor = Some((section, path.to_owned(), ix));
        }
    }

    pub(super) fn row_clicked(
        &mut self,
        section: Section,
        path: &str,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_list(section, window, cx);
        let modifiers = event.modifiers();
        let Some(ix) = self.list(section).index_of(path) else {
            return;
        };
        let row = (section, path.to_owned());
        let repeated = self.last_click.as_ref() == Some(&row);
        self.last_click = Some(row);
        // Only the second click of a double click on the same row stages: a third click, or
        // a second one on a file that moved under the mouse, is a plain click.
        if event.click_count() == 2 && repeated && !modifiers.secondary(cx) && !modifiers.shift {
            self.select_only(section, path);
            self.toggle_stage(section, vec![path.to_owned()], window, cx);
            return;
        }
        let other = match section {
            Section::Unstaged => Section::Staged,
            Section::Staged => Section::Unstaged,
        };
        self.list_mut(other).selected.clear();
        self.list_mut(other).folders.clear();
        if modifiers.shift
            && let Some(anchor) = self.list(section).anchor
        {
            let list = self.list_mut(section);
            list.folders.clear();
            let (from, to) = (anchor.min(ix), anchor.max(ix));
            list.selected = list.rows[from..=to]
                .iter()
                .map(|row| row.path.clone())
                .collect();
        } else if modifiers.secondary(cx) {
            let list = self.list_mut(section);
            if !list.selected.remove(path) {
                list.selected.insert(path.to_owned());
            }
            list.anchor = Some(ix);
        } else {
            self.select_only(section, path);
        }
        self.cursor = Some((section, path.to_owned(), ix));
        self.load_diff(cx);
        cx.notify();
    }

    /// The keys go to the list that was clicked, and its menu shows them.
    pub(super) fn focus_list(&self, section: Section, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.list(section).focus.clone();
        focus.focus(window, cx);
    }

    pub(super) fn row_right_clicked(
        &mut self,
        section: Section,
        path: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_list(section, window, cx);
        if !self.list(section).selected.contains(path) {
            self.select_only(section, path);
            self.load_diff(cx);
            cx.notify();
        }
    }

    /// A click on a folder of the tree selects every file inside it (Ctrl adds them to the
    /// selection or takes them out, Shift extends it); a double click stages them.
    pub(super) fn folder_clicked(
        &mut self,
        section: Section,
        folder: &str,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_list(section, window, cx);
        let modifiers = event.modifiers();
        let row = (section, format!("{folder}/"));
        let repeated = self.last_click.as_ref() == Some(&row);
        self.last_click = Some(row);
        let files = self.list(section).folder_files(folder);
        let Some((first, last)) = self.list(section).folder_span(folder) else {
            return;
        };
        if event.click_count() == 2 && repeated && !modifiers.secondary(cx) && !modifiers.shift {
            self.toggle_stage(section, files, window, cx);
            return;
        }
        let other = match section {
            Section::Unstaged => Section::Staged,
            Section::Staged => Section::Unstaged,
        };
        self.list_mut(other).selected.clear();
        self.list_mut(other).folders.clear();
        let list = self.list_mut(section);
        if modifiers.shift
            && let Some(anchor) = list.anchor
        {
            list.folders.clear();
            let (from, to) = (anchor.min(first), anchor.max(last));
            list.selected = list.rows[from..=to]
                .iter()
                .map(|row| row.path.clone())
                .collect();
        } else if modifiers.secondary(cx) {
            if list.folders.remove(folder) {
                for path in &files {
                    list.selected.remove(path);
                }
            } else {
                list.selected.extend(files.iter().cloned());
                list.folders.insert(folder.to_owned());
            }
            list.anchor = Some(first);
        } else {
            list.selected = files.iter().cloned().collect();
            list.folders = BTreeSet::from([folder.to_owned()]);
            list.anchor = Some(first);
        }
        // The diff shows the folder's first file.
        self.cursor = Some((section, files[0].clone(), first));
        self.load_diff(cx);
        cx.notify();
    }

    pub(super) fn folder_right_clicked(
        &mut self,
        section: Section,
        folder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_list(section, window, cx);
        let list = self.list(section);
        let files = list.folder_files(folder);
        if list.folders.contains(folder) && files.iter().all(|path| list.selected.contains(path)) {
            return;
        }
        let Some((first, _)) = list.folder_span(folder) else {
            return;
        };
        let other = match section {
            Section::Unstaged => Section::Staged,
            Section::Staged => Section::Unstaged,
        };
        self.list_mut(other).selected.clear();
        self.list_mut(other).folders.clear();
        let list = self.list_mut(section);
        list.selected = files.iter().cloned().collect();
        list.folders = BTreeSet::from([folder.to_owned()]);
        list.anchor = Some(first);
        self.cursor = Some((section, files[0].clone(), first));
        self.load_diff(cx);
        cx.notify();
    }

    /// The files of the section that are selected, in the order shown.
    pub(super) fn selected_files(&self, section: Section) -> Vec<String> {
        let list = self.list(section);
        list.rows
            .iter()
            .filter(|row| list.selected.contains(&row.path))
            .map(|row| row.path.clone())
            .collect()
    }

    /// The files an action on `path` applies to: the selection if it contains `path`.
    pub(super) fn targets(&self, section: Section, path: &str) -> Vec<String> {
        let list = self.list(section);
        if list.selected.contains(path) {
            list.rows
                .iter()
                .filter(|row| list.selected.contains(&row.path))
                .map(|row| row.path.clone())
                .collect()
        } else {
            vec![path.to_owned()]
        }
    }

    pub(super) fn key_down(
        &mut self,
        section: Section,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keystroke = &event.keystroke;
        let len = self.list(section).rows.len();
        let current = self
            .cursor
            .as_ref()
            .filter(|(cursor_section, _, _)| *cursor_section == section)
            .map(|(_, _, ix)| *ix);
        match keystroke.key.as_str() {
            "down" | "up" if len > 0 => {
                let ix = match (keystroke.key.as_str(), current) {
                    ("down", Some(ix)) => (ix + 1).min(len - 1),
                    ("up", Some(ix)) => ix.saturating_sub(1),
                    _ => 0,
                };
                let path = self.list(section).rows[ix].path.clone();
                if keystroke.modifiers.shift {
                    let anchor = self.list(section).anchor.unwrap_or(ix);
                    let list = self.list_mut(section);
                    list.folders.clear();
                    let (from, to) = (anchor.min(ix), anchor.max(ix));
                    list.selected = list.rows[from..=to]
                        .iter()
                        .map(|row| row.path.clone())
                        .collect();
                    list.scroll
                        .scroll_to_item(list.line_of(ix), ScrollStrategy::Nearest);
                    self.cursor = Some((section, path, ix));
                } else {
                    self.select_only(section, &path);
                }
                self.load_diff(cx);
                cx.notify();
            }
            "enter" | "space" => {
                let paths = self.selected_files(section);
                self.toggle_stage(section, paths, window, cx);
            }
            "a" if keystroke.modifiers.secondary(cx) => {
                let list = self.list_mut(section);
                list.selected = list.rows.iter().map(|row| row.path.clone()).collect();
                cx.notify();
            }
            _ => {}
        }
    }

    /// Stages the files of the unstaged list, or unstages those of the staged one.
    pub(super) fn toggle_stage(
        &mut self,
        section: Section,
        paths: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        let operation = match section {
            Section::Unstaged => Operation::Stage { paths },
            Section::Staged => Operation::Unstage { paths },
        };
        self.repo.run(operation, window, cx).detach();
    }

    /// The pane header's buttons: every file in `section`, or the selected ones.
    pub(super) fn stage_from_header(
        &mut self,
        section: Section,
        all: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let paths = if all {
            self.list(section)
                .rows
                .iter()
                .map(|row| row.path.clone())
                .collect()
        } else {
            self.selected_files(section)
        };
        if !paths.is_empty() {
            self.toggle_stage(section, paths, window, cx);
        }
    }

    /// Asks to discard the files selected in the Unstaged list. Files in conflict are left
    /// out, as their menu has no Discard either: git refuses to restore them.
    pub(super) fn discard_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut paths = self.selected_files(Section::Unstaged);
        paths.retain(|path| !self.conflicted_paths().any(|conflicted| conflicted == path));
        if !paths.is_empty() {
            self.discard_files(paths, window, cx);
        }
    }

    pub(super) fn discard_files(
        &mut self,
        paths: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let repo = self.repo.clone();
        dialogs::confirm(
            window,
            cx,
            fl!("changes-discard-title"),
            fl!("changes-discard-description", count = paths.len()),
            fl!("changes-discard-ok"),
            true,
            move |window, cx| {
                repo.run(
                    Operation::Discard {
                        paths: paths.clone(),
                    },
                    window,
                    cx,
                )
                .detach();
            },
        );
    }

    pub(super) fn full_path(&self, path: &str) -> String {
        let root = self.repo.path.trim_end_matches(['\\', '/']);
        let separator = if root.contains('\\') { '\\' } else { '/' };
        let relative = path.replace('/', &separator.to_string());
        format!("{root}{separator}{relative}")
    }

    /// Opens the file with its default application.
    pub(super) fn open_file(&self, path: &str, window: &mut Window, cx: &mut App) {
        let full = self.full_path(path);
        crate::ui::launch(&mut crate::os::open_path(&full), window, cx);
    }

    pub(super) fn show_in_explorer(&self, path: &str, window: &mut Window, cx: &mut App) {
        let full = self.full_path(path);
        crate::ui::launch(&mut crate::os::reveal_path(&full), window, cx);
    }
}

//! Tab bookkeeping: closing, moving, grouping and activating tabs.

use gpui_kit::{Context, Window};

use crate::i18n::fl;
use crate::ui::dialogs;

use super::{Tab, Workspace};

impl Workspace {
    pub(super) fn close(&mut self, ix: usize, cx: &mut Context<Self>) {
        if ix >= self.tabs.len() {
            return;
        }
        let tab = self.tabs.remove(ix);
        if !tab.path.is_empty() {
            self.closed.push(tab.path);
        }
        if self.active > ix || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        self.save(cx);
        cx.notify();
    }

    /// Closes every tab but the one with `key` (`right_only`: only those to its right),
    /// except pinned ones.
    pub(super) fn close_others(&mut self, key: u64, right_only: bool, cx: &mut Context<Self>) {
        let Some(keep) = self.tabs.iter().position(|tab| tab.key == key) else {
            return;
        };
        let active_key = self.tabs.get(self.active).map(|tab| tab.key);
        let pinned: Vec<bool> = self
            .tabs
            .iter()
            .map(|tab| is_pinned(&tab.path, cx))
            .collect();
        let mut ix = 0;
        let mut closed = Vec::new();
        self.tabs.retain(|tab| {
            // Pinned tabs stay open.
            let stays = ix == keep || (right_only && ix < keep) || pinned[ix];
            ix += 1;
            if !stays && !tab.path.is_empty() {
                closed.push(tab.path.clone());
            }
            stays
        });
        self.closed.extend(closed);
        self.active = active_key
            .and_then(|active| self.tabs.iter().position(|tab| tab.key == active))
            .unwrap_or_else(|| self.tabs.iter().position(|tab| tab.key == key).unwrap_or(0));
        self.save(cx);
        cx.notify();
    }

    /// Closes the tabs whose repository could not be opened (a folder that is gone or no
    /// longer a repository).
    pub(super) fn close_unopened(&mut self, cx: &mut Context<Self>) {
        let active_key = self.tabs.get(self.active).map(|tab| tab.key);
        let mut closed = Vec::new();
        self.tabs.retain(|tab| {
            let failed = matches!(tab.state, super::TabState::Failed(_));
            if failed && !tab.path.is_empty() {
                closed.push(tab.path.clone());
            }
            !failed
        });
        self.closed.extend(closed);
        self.active = active_key
            .and_then(|active| self.tabs.iter().position(|tab| tab.key == active))
            .unwrap_or_else(|| self.active.min(self.tabs.len().saturating_sub(1)));
        self.save(cx);
        cx.notify();
    }

    /// Pins or unpins the tab `key`: a pinned tab moves to the start of the strip, after
    /// the other pinned ones (see [`Self::arrange_groups`]).
    pub(super) fn toggle_pin(&mut self, key: u64, cx: &mut Context<Self>) {
        let Some(path) = self
            .tabs
            .iter()
            .find(|tab| tab.key == key && !tab.path.is_empty())
            .map(|tab| tab.path.clone())
        else {
            return;
        };
        crate::ui::update_repo_label(&path, cx, |label| label.pinned = !label.pinned);
        cx.notify();
    }

    /// Moves the tab `key` to `to`, keeping the same tab active; the order is saved.
    pub(super) fn move_tab(&mut self, key: u64, to: usize, cx: &mut Context<Self>) {
        let Some(from) = self.tabs.iter().position(|tab| tab.key == key) else {
            return;
        };
        if from == to || to >= self.tabs.len() {
            return;
        }
        let active = self.tabs.get(self.active).map(|tab| tab.key);
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        if let Some(active) = active {
            self.active = self
                .tabs
                .iter()
                .position(|tab| tab.key == active)
                .unwrap_or(0);
        }
        // A tab dropped among another group's tabs goes back next to its own group.
        self.arrange_groups(cx);
        self.save(cx);
        cx.notify();
    }

    /// A tab dropped on the tab at `to` moves there and joins the target's group, or leaves
    /// its own when dropped on an ungrouped tab. (Between groups is a chip's edge.)
    pub(super) fn drop_tab(&mut self, key: u64, to: usize, cx: &mut Context<Self>) {
        let Some(from) = self.tabs.iter().position(|tab| tab.key == key) else {
            return;
        };
        let Some(target) = self.tabs.get(to) else {
            return;
        };
        let group = tab_group(&self.tabs[from].path, cx);
        let target_group = tab_group(&target.path, cx);
        let path = self.tabs[from].path.clone();
        if !path.is_empty() && group != target_group {
            // Dropped at a place inside the group: it stays there rather than going to
            // the group's end like a tab added from the menu.
            self.known_groups.insert(key, target_group.clone());
            crate::ui::update_repo_label(&path, cx, |label| label.group = target_group);
        }
        self.move_tab(key, to, cx);
    }

    /// Moves the tabs of the group `name` next to the tab at `to` (see
    /// [`crate::tab_groups::move_block`]); `on_chip`: dropped on that tab's group chip.
    pub(super) fn move_group(
        &mut self,
        name: &str,
        to: usize,
        on_chip: bool,
        cx: &mut Context<Self>,
    ) {
        let groups = self.tab_groups(cx);
        let Some(start) = groups.iter().position(|g| g.as_deref() == Some(name)) else {
            return;
        };
        let end = groups
            .iter()
            .rposition(|g| g.as_deref() == Some(name))
            .map_or(start + 1, |last| last + 1);
        let order = crate::tab_groups::move_block(&groups, start..end, to, on_chip);
        self.reorder(&order, cx);
    }

    pub(super) fn tab_groups(&self, cx: &gpui_kit::App) -> Vec<Option<String>> {
        self.tabs
            .iter()
            .map(|tab| tab_group(&tab.path, cx))
            .collect()
    }

    /// Puts the tabs in `order` (old indices in their new order), keeping the active tab.
    /// Puts the tabs in `order` (old indices, one per tab), keeping the active tab active.
    pub(super) fn apply_order(&mut self, order: &[usize]) {
        let active = self.tabs.get(self.active).map(|tab| tab.key);
        let mut tabs: Vec<Option<Tab>> = std::mem::take(&mut self.tabs)
            .into_iter()
            .map(Some)
            .collect();
        self.tabs = order.iter().filter_map(|&ix| tabs[ix].take()).collect();
        self.active = active
            .and_then(|key| self.tabs.iter().position(|tab| tab.key == key))
            .unwrap_or(0);
    }

    pub(super) fn reorder(&mut self, order: &[usize], cx: &mut Context<Self>) {
        if order.len() != self.tabs.len() || order.iter().enumerate().all(|(ix, &o)| ix == o) {
            return;
        }
        self.apply_order(order);
        self.save(cx);
        cx.notify();
    }

    /// The tabs of the group `name`, as a range (they are kept together).
    pub(super) fn group_range(
        &self,
        name: &str,
        cx: &gpui_kit::App,
    ) -> Option<std::ops::Range<usize>> {
        let groups = self.tab_groups(cx);
        let start = groups.iter().position(|g| g.as_deref() == Some(name))?;
        let end = groups.iter().rposition(|g| g.as_deref() == Some(name))?;
        Some(start..end + 1)
    }

    /// A tab dropped on an edge of the chip of the group `name`: it goes right before (or
    /// after) the group, out of any group.
    pub(super) fn place_tab_beside(
        &mut self,
        key: u64,
        name: &str,
        before: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(from) = self.tabs.iter().position(|tab| tab.key == key) else {
            return;
        };
        let Some(target) = self.group_range(name, cx) else {
            return;
        };
        let path = self.tabs[from].path.clone();
        let order = crate::tab_groups::place_block(self.tabs.len(), from..from + 1, target, before);
        self.reorder(&order, cx);
        if !path.is_empty() && tab_group(&path, cx).is_some() {
            // Leaving its group; the label change rearranges the strip afterwards.
            crate::ui::update_repo_label(&path, cx, |label| label.group = None);
        }
    }

    /// A group dropped on an edge of another group's chip goes right before (or after) it.
    pub(super) fn place_group_beside(
        &mut self,
        name: &str,
        other: &str,
        before: bool,
        cx: &mut Context<Self>,
    ) {
        let (Some(block), Some(target)) = (self.group_range(name, cx), self.group_range(other, cx))
        else {
            return;
        };
        let order = crate::tab_groups::place_block(self.tabs.len(), block, target, before);
        self.reorder(&order, cx);
    }

    /// A tab dropped on the chip of the group `name` joins it.
    pub(super) fn join_group(&mut self, key: u64, name: &str, cx: &mut Context<Self>) {
        let Some(path) = self
            .tabs
            .iter()
            .find(|tab| tab.key == key && !tab.path.is_empty())
            .map(|tab| tab.path.clone())
        else {
            return;
        };
        let group = Some(name.to_owned());
        crate::ui::update_repo_label(&path, cx, |label| label.group = group);
        cx.notify();
    }

    /// Keeps every group's tabs next to each other and the pinned tabs first, gives groups
    /// new to the tab strip a color of their own and forgets the state of groups that no
    /// longer exist.
    pub(super) fn arrange_groups(&mut self, cx: &mut Context<Self>) {
        let groups: Vec<Option<String>> = self
            .tabs
            .iter()
            .map(|tab| tab_group(&tab.path, cx))
            .collect();
        // Tabs that joined their group since the last arrangement go to its end instead of
        // pulling the group to where they were.
        let newcomers: Vec<bool> = self
            .tabs
            .iter()
            .zip(&groups)
            .map(|(tab, group)| {
                group.is_some()
                    && self
                        .known_groups
                        .get(&tab.key)
                        .is_some_and(|known| known != group)
            })
            .collect();
        self.known_groups = self
            .tabs
            .iter()
            .zip(&groups)
            .map(|(tab, group)| (tab.key, group.clone()))
            .collect();
        let mut order = crate::tab_groups::clustered(&groups, &newcomers);
        // Pinned tabs lead the strip, in their order.
        let pinned: Vec<bool> = self
            .tabs
            .iter()
            .map(|tab| is_pinned(&tab.path, cx))
            .collect();
        order.sort_by_key(|&ix| !pinned[ix]);
        if order.iter().enumerate().any(|(ix, &from)| ix != from) {
            self.apply_order(&order);
        }
        let known = crate::ui::repo_groups(cx);
        self.settings
            .tab_groups
            .retain(|name, _| known.contains(name));
        for group in groups.into_iter().flatten() {
            if !self.settings.tab_groups.contains_key(&group) {
                let used: Vec<_> = self
                    .settings
                    .tab_groups
                    .values()
                    .filter_map(|group| group.color)
                    .collect();
                let color = crate::tab_groups::free_color(&used);
                self.settings.tab_groups.insert(
                    group,
                    crate::settings::TabGroup {
                        color: Some(color),
                        collapsed: false,
                    },
                );
            }
        }
    }

    /// Collapses or expands the group `name`. Collapsing it moves away from its active tab
    /// when there is a tab outside the group to go to.
    pub(super) fn toggle_group(&mut self, name: &str, cx: &mut Context<Self>) {
        let collapse = !self
            .settings
            .tab_groups
            .get(name)
            .is_some_and(|group| group.collapsed);
        self.settings
            .tab_groups
            .entry(name.to_owned())
            .or_default()
            .collapsed = collapse;
        // The tabs that come or go must not scroll the strip away from the group's chip.
        self.follow_active_tab = false;
        // Move away to the nearest tab that stays visible (ungrouped or in an expanded
        // group), to the right first; a tab in another collapsed group would pop up beside
        // that group's chip.
        let tab_groups = &self.settings.tab_groups;
        let visible = |tab: &Tab| match tab_group(&tab.path, cx) {
            None => true,
            Some(group) => group != name && !tab_groups.get(&group).is_some_and(|g| g.collapsed),
        };
        let in_group = |tab: &Tab| tab_group(&tab.path, cx).as_deref() == Some(name);
        if collapse && self.tabs.get(self.active).is_some_and(in_group) {
            let outside = (self.active + 1..self.tabs.len())
                .chain((0..self.active).rev())
                .find(|&ix| visible(&self.tabs[ix]));
            if let Some(ix) = outside {
                self.active = ix;
            }
        }
        self.save(cx);
        cx.notify();
    }

    pub(super) fn set_group_color(
        &mut self,
        name: &str,
        color: Option<crate::settings::LabelColor>,
        cx: &mut Context<Self>,
    ) {
        self.settings
            .tab_groups
            .entry(name.to_owned())
            .or_default()
            .color = color;
        self.save(cx);
        cx.notify();
    }

    /// Asks for a new name for the group `name`; its repositories and look move along.
    pub(super) fn ask_to_rename_group(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let workspace = cx.entity();
        dialogs::prompt(
            window,
            cx,
            fl!("tab-group-rename-title"),
            Some(fl!("tab-group-rename-description")),
            name.clone(),
            fl!("tab-group-rename-ok"),
            move |new_name, _, cx| {
                if new_name == name {
                    return;
                }
                workspace.update(cx, |this, _| {
                    if let Some(group) = this.settings.tab_groups.remove(&name) {
                        this.settings
                            .tab_groups
                            .entry(new_name.clone())
                            .or_insert(group);
                    }
                });
                crate::ui::regroup_repos(&name, Some(new_name), cx);
            },
        );
    }

    /// Closes every tab in the group `name`.
    pub(super) fn close_group(&mut self, name: &str, cx: &mut Context<Self>) {
        let groups: Vec<Option<String>> = self
            .tabs
            .iter()
            .map(|tab| tab_group(&tab.path, cx))
            .collect();
        let active_key = self.tabs.get(self.active).map(|tab| tab.key);
        let mut ix = 0;
        let mut closed = Vec::new();
        self.tabs.retain(|tab| {
            let stays = groups[ix].as_deref() != Some(name);
            ix += 1;
            if !stays {
                closed.push(tab.path.clone());
            }
            stays
        });
        self.closed.extend(closed);
        self.active = active_key
            .and_then(|key| self.tabs.iter().position(|tab| tab.key == key))
            .unwrap_or(0);
        self.save(cx);
        cx.notify();
    }

    /// Carries out what a command line asked for (`tenon group add`, `tenon close`…): works
    /// out the outcome with [`crate::control::apply`] and brings the tabs in line with it.
    pub(in crate::ui) fn carry_out(
        &mut self,
        command: &crate::control::Command,
        cx: &mut Context<Self>,
    ) -> crate::handoff::Outcome {
        self.record_tabs();
        let mut next = self.settings.clone();
        crate::control::apply(&mut next, command)?;
        if *command != crate::control::Command::List {
            for (name, group) in &next.tab_groups {
                let now = self.settings.tab_groups.get(name);
                if now.is_some_and(|now| now.collapsed != group.collapsed) {
                    // Also leaves the active tab when it is about to be hidden.
                    self.toggle_group(name, cx);
                }
            }
            self.settings.tab_groups = next.tab_groups;
            self.settings.repo_labels = next.repo_labels.clone();
            cx.set_global(crate::ui::RepoLabels(next.repo_labels));
            for path in &next.open_tabs {
                self.open(path.clone(), false, cx);
            }
            while let Some(ix) = self
                .tabs
                .iter()
                .position(|tab| !tab.path.is_empty() && !next.open_tabs.contains(&tab.path))
            {
                self.close(ix, cx);
            }
            self.arrange_groups(cx);
            self.save(cx);
            cx.notify();
        }
        self.record_tabs();
        Ok(crate::control::state(&self.settings, true))
    }

    pub(super) fn activate(&mut self, ix: usize, cx: &mut Context<Self>) {
        if ix < self.tabs.len() && ix != self.active {
            self.active = ix;
            self.save(cx);
            cx.notify();
        }
    }
}

/// The group of the repository at `path` (none for the Start page, and none for a
/// pinned tab, which stays out of the groups).
pub(super) fn tab_group(path: &str, cx: &gpui_kit::App) -> Option<String> {
    if path.is_empty() {
        return None;
    }
    let label = crate::ui::repo_label(path, cx);
    if label.pinned { None } else { label.group }
}

/// Whether the tab of the repository at `path` is pinned.
pub(super) fn is_pinned(path: &str, cx: &gpui_kit::App) -> bool {
    !path.is_empty() && crate::ui::repo_label(path, cx).pinned
}

//! `Menu` and `MenuItem`: a builder layer over gpui-kit's `PopupMenu`, so call sites stop
//! repeating `PopupMenuItem::new(..).icon(..).checked(..).on_click(..)` chains.

use std::rc::Rc;

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Action, AnyElement, App, ClickEvent, Context, IntoElement as _, ParentElement as _, Rems,
    SharedString, Styled as _, Window, div,
};

use crate::foundations::{Kbd, Tint};
use crate::icons::Ph;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type ElementBuilder = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// One row of a menu: a label with an optional icon, a shortcut hint, a check, and a
/// danger or disabled look. A menu gives every item an icon or none (docs/DESIGN.md).
#[derive(Clone)]
pub struct MenuItem {
    label: SharedString,
    icon: Option<Ph>,
    shortcut: Option<SharedString>,
    action: Option<Rc<Box<dyn Action>>>,
    checked: bool,
    disabled: bool,
    reason: Option<SharedString>,
    danger: bool,
    element: Option<ElementBuilder>,
    on_click: Option<ClickHandler>,
}

impl MenuItem {
    /// An item with the label (sentence case: "New branch…").
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            shortcut: None,
            action: None,
            checked: false,
            disabled: false,
            reason: None,
            danger: false,
            element: None,
            on_click: None,
        }
    }

    /// A destructive item (Delete, Discard): `danger` text. Put it last, after a separator.
    pub fn danger(label: impl Into<SharedString>) -> Self {
        let mut item = Self::new(label);
        item.danger = true;
        item
    }

    /// An item drawn by `builder` (a row with toggles in it); `label` is its accessible
    /// name. Clicking it closes the menu like any item unless the builder stops the click.
    pub fn element(
        label: impl Into<SharedString>,
        builder: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        let mut item = Self::new(label);
        item.element = Some(Rc::new(builder));
        item
    }

    /// The icon before the label.
    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A shortcut hint at the end, written for the platform ("Ctrl+Shift+M"), drawn as
    /// [`Kbd`] key caps.
    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    /// The action the item runs; the menu shows its key binding.
    pub fn action(mut self, action: Box<dyn Action>) -> Self {
        self.action = Some(Rc::new(action));
        self
    }

    /// A check mark: a toggle that is on, or the picked value of a group.
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// Greyed out and not clickable.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Disabled, with the reason written at the end ("No upstream"). Needs no other call.
    pub fn disabled_because(mut self, reason: impl Into<SharedString>) -> Self {
        self.disabled = true;
        self.reason = Some(reason.into());
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    /// The label, also the item's accessible name.
    pub fn label(&self) -> &SharedString {
        &self.label
    }

    /// Whether the item needs a custom element: key caps or a reason cannot be drawn by
    /// gpui-kit's plain item.
    fn needs_element(&self) -> bool {
        self.element.is_some() || self.shortcut.is_some() || self.reason.is_some()
    }

    fn to_popup(&self) -> PopupMenuItem {
        let mut item = if self.needs_element() {
            let accessible = match &self.reason {
                Some(reason) => SharedString::from(format!("{}, {reason}", self.label)),
                None => self.label.clone(),
            };
            PopupMenuItem::element(self.element_builder()).accessibility_label(accessible)
        } else {
            PopupMenuItem::new(self.label.clone())
        };
        if let Some(icon) = self.icon {
            item = item.icon(Icon::from(icon));
        }
        item = item.checked(self.checked).disabled(self.disabled);
        if self.danger && self.element.is_none() && !self.needs_element() {
            item = item.danger();
        }
        if let Some(action) = &self.action {
            item = item.action(action.boxed_clone());
        }
        if let Some(handler) = self.on_click.clone() {
            item = item.on_click(move |event, window, cx| handler(event, window, cx));
        }
        item
    }

    /// The row's content for items drawn by hand: the label (or the caller's element), then
    /// the reason or the key caps pushed to the end.
    fn element_builder(&self) -> impl Fn(&mut Window, &mut App) -> AnyElement + 'static {
        let (label, shortcut, reason, danger, element) = (
            self.label.clone(),
            self.shortcut.clone(),
            self.reason.clone(),
            self.danger,
            self.element.clone(),
        );
        move |window, cx| {
            if let Some(element) = &element {
                return element(window, cx);
            }
            let theme = cx.theme();
            let (muted, danger_color) = (theme.muted_foreground, theme.danger);
            h_flex()
                .w_full()
                .gap_4()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .when(danger, |this| this.text_color(danger_color))
                        .child(label.clone()),
                )
                .when_some(reason.clone(), |this, reason| {
                    this.child(
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(Tint::Faded.of(muted))
                            .child(reason),
                    )
                })
                .when_some(shortcut.clone(), |this, shortcut| {
                    this.child(Kbd::new(&shortcut))
                })
                .into_any_element()
        }
    }
}

/// One entry of a [`Menu`].
#[derive(Clone)]
enum Entry {
    Item(MenuItem),
    Separator,
    Section(SharedString),
    Submenu {
        label: SharedString,
        icon: Option<Ph>,
        menu: Rc<Menu>,
    },
}

impl Entry {
    fn is_separator(&self) -> bool {
        matches!(self, Entry::Separator)
    }
}

/// A menu as data: items, separators, section labels and submenus, built once and turned
/// into a gpui-kit `PopupMenu` by [`Menu::build`], inside a context menu's or a dropdown's
/// builder closure (which runs on every open, so `Menu` is `Clone`).
///
/// ```ignore
/// button.dropdown_menu(move |popup, window, cx| menu.build(popup, window, cx))
/// ```
#[derive(Clone, Default)]
pub struct Menu {
    entries: Vec<Entry>,
    min_width: Option<Rems>,
    max_width: Option<Rems>,
    max_height: Option<Rems>,
    scrollable: bool,
}

impl FluentBuilder for Menu {}

impl Menu {
    pub fn new() -> Self {
        Self::default()
    }

    /// The menu is at least this wide ([`crate::foundations::tokens::width::MENU`] for most).
    pub fn min_width(mut self, width: Rems) -> Self {
        self.min_width = Some(width);
        self
    }

    /// The menu is at most this wide; longer labels are cut.
    pub fn max_width(mut self, width: Rems) -> Self {
        self.max_width = Some(width);
        self
    }

    /// The menu is at most this tall; with [`Menu::scrollable`] the rest scrolls.
    pub fn max_height(mut self, height: Rems) -> Self {
        self.max_height = Some(height);
        self
    }

    /// A long menu (a list of branches) scrolls inside its [`Menu::max_height`] instead of
    /// growing with its items.
    pub fn scrollable(mut self, scrollable: bool) -> Self {
        self.scrollable = scrollable;
        self
    }

    pub fn item(mut self, item: MenuItem) -> Self {
        self.entries.push(Entry::Item(item));
        self
    }

    /// Adds the entries of `other` after this menu's own, so a shared part (a Color submenu)
    /// joins a menu without a builder in between. `other`'s size options are dropped.
    pub fn append(mut self, other: Menu) -> Self {
        self.entries.extend(other.entries);
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.entries.extend(items.into_iter().map(Entry::Item));
        self
    }

    pub fn separator(mut self) -> Self {
        self.entries.push(Entry::Separator);
        self
    }

    /// A small non-interactive heading over the items that follow ("Pull options").
    pub fn section(mut self, label: impl Into<SharedString>) -> Self {
        self.entries.push(Entry::Section(label.into()));
        self
    }

    /// An item that opens `menu` beside it. `menu` is a kit [`Menu`] like any other: its
    /// own size options, submenus and separators apply.
    pub fn submenu(mut self, label: impl Into<SharedString>, menu: Menu) -> Self {
        self.entries.push(Entry::Submenu {
            label: label.into(),
            icon: None,
            menu: Rc::new(menu),
        });
        self
    }

    /// Like [`Menu::submenu`], with an icon before the label.
    pub fn submenu_with_icon(
        mut self,
        icon: Ph,
        label: impl Into<SharedString>,
        menu: Menu,
    ) -> Self {
        self.entries.push(Entry::Submenu {
            label: label.into(),
            icon: Some(icon),
            menu: Rc::new(menu),
        });
        self
    }

    /// One item per label, the one at `current` checked; `on_pick` gets the index. For a
    /// value chosen from a few (a sort order, a target branch).
    pub fn radio_group(
        mut self,
        labels: impl IntoIterator<Item = impl Into<SharedString>>,
        current: impl Into<Option<usize>>,
        on_pick: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        let current = current.into();
        let on_pick = Rc::new(on_pick);
        for (index, label) in labels.into_iter().enumerate() {
            let on_pick = on_pick.clone();
            self = self.item(
                MenuItem::new(label)
                    .checked(current == Some(index))
                    .on_click(move |_, window, cx| on_pick(index, window, cx)),
            );
        }
        self
    }

    /// How many entries (items, separators, sections, submenus) the menu has.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the menu has no entry that can be picked.
    pub fn is_empty(&self) -> bool {
        !self
            .entries
            .iter()
            .any(|entry| matches!(entry, Entry::Item(_) | Entry::Submenu { .. }))
    }

    /// Drops the separators a conditional item leaves behind: at the start, at the end and
    /// doubled; a section label with nothing under it goes too.
    pub fn tidy(mut self) -> Self {
        self.entries = tidy_entries(self.entries);
        self
    }

    /// Fills `popup` with the entries (tidied first). The builder closure of
    /// `dropdown_menu`, `context_menu` and the like calls this.
    pub fn build(
        &self,
        mut popup: PopupMenu,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        if let Some(width) = self.min_width {
            popup = popup.min_w(width.to_pixels(window.rem_size()));
        }
        if let Some(width) = self.max_width {
            popup = popup.max_w(width.to_pixels(window.rem_size()));
        }
        if let Some(height) = self.max_height {
            popup = popup.max_h(height.to_pixels(window.rem_size()));
        }
        if self.scrollable {
            popup = popup.scrollable(true);
        }
        for entry in tidy_entries(self.entries.clone()) {
            popup = match entry {
                Entry::Item(item) => popup.item(item.to_popup()),
                Entry::Separator => popup.separator(),
                Entry::Section(label) => popup.label(label),
                // A submenu is built by the same `Menu::build`, so it keeps its own size
                // options.
                Entry::Submenu { label, icon, menu } => popup.submenu_with_icon(
                    icon.map(Icon::from),
                    label,
                    window,
                    cx,
                    move |p, w, cx| menu.build(p, w, cx),
                ),
            };
        }
        popup
    }
}

/// See [`Menu::tidy`].
fn tidy_entries(entries: Vec<Entry>) -> Vec<Entry> {
    let mut tidy: Vec<Entry> = Vec::with_capacity(entries.len());
    for entry in entries {
        match entry {
            Entry::Separator => {
                // Not first, not after another separator, not right after a section label.
                if tidy
                    .last()
                    .is_some_and(|last| !last.is_separator() && !matches!(last, Entry::Section(_)))
                {
                    tidy.push(entry);
                }
            }
            Entry::Section(_) => {
                // A label replaces a label that has nothing under it.
                if matches!(tidy.last(), Some(Entry::Section(_))) {
                    tidy.pop();
                }
                tidy.push(entry);
            }
            other => tidy.push(other),
        }
    }
    while tidy
        .last()
        .is_some_and(|last| last.is_separator() || matches!(last, Entry::Section(_)))
    {
        tidy.pop();
    }
    tidy
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(menu: &Menu) -> String {
        tidy_entries(menu.entries.clone())
            .iter()
            .map(|entry| match entry {
                Entry::Item(_) => 'i',
                Entry::Separator => '-',
                Entry::Section(_) => 's',
                Entry::Submenu { .. } => '>',
            })
            .collect()
    }

    #[test]
    fn tidy_drops_stray_separators() {
        let menu = Menu::new()
            .separator()
            .item(MenuItem::new("A"))
            .separator()
            .separator()
            .item(MenuItem::new("B"))
            .separator();
        assert_eq!(kinds(&menu), "i-i");
    }

    #[test]
    fn tidy_drops_empty_sections() {
        let menu = Menu::new()
            .section("One")
            .section("Two")
            .item(MenuItem::new("A"))
            .separator()
            .section("Three");
        assert_eq!(kinds(&menu), "si");
        let menu = Menu::new()
            .item(MenuItem::new("A"))
            .section("X")
            .separator();
        assert_eq!(kinds(&menu), "i");
    }

    #[test]
    fn emptiness_ignores_separators_and_labels() {
        assert!(Menu::new().is_empty());
        assert!(Menu::new().separator().section("Only a label").is_empty());
        assert!(!Menu::new().item(MenuItem::new("A")).is_empty());
        assert!(!Menu::new().submenu("More", Menu::new()).is_empty());
    }

    #[test]
    fn element_items_are_for_shortcuts_and_reasons_only() {
        assert!(
            !MenuItem::new("Plain")
                .icon(Ph::X)
                .checked(true)
                .needs_element()
        );
        assert!(MenuItem::new("Fetch").shortcut("Ctrl+F").needs_element());
        assert!(
            MenuItem::new("Pull")
                .disabled_because("No upstream")
                .needs_element()
        );
        assert!(
            MenuItem::new("Pull")
                .disabled_because("No upstream")
                .disabled
        );
        assert!(!MenuItem::danger("Delete").needs_element());
    }

    #[test]
    fn radio_group_checks_the_current_one() {
        let menu = Menu::new().radio_group(["A", "B", "C"], 1, |_, _, _| {});
        let checked: Vec<bool> = menu
            .entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Item(item) => Some(item.checked),
                _ => None,
            })
            .collect();
        assert_eq!(checked, [false, true, false]);
    }
}

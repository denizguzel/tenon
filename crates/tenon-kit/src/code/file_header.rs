//! A file's header above its diff, the `+n −m` counts, and where a sticky header sits.

use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, Window, div, prelude::FluentBuilder as _,
};

use crate::chrome::ToolbarSeparator;
use crate::controls::IconButton;
use crate::foundations::tokens::{height, icon};
use crate::foundations::{FileStatus, StatusLetter};
use crate::icons::Ph;
use crate::theme::TenonColors;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A file's changed line counts: `+12` in the added color, `−3` in the deleted color, in
/// `text_xs`. A zero side is left out unless both are zero.
#[derive(Debug, Clone, Copy, IntoElement)]
pub struct DiffStats {
    added: usize,
    removed: usize,
}

impl DiffStats {
    pub fn new(added: usize, removed: usize) -> Self {
        Self { added, removed }
    }
}

/// The texts [`DiffStats`] shows: `+n` and `−m` (a real minus sign), each `None` when it
/// is zero and the other is not.
pub fn stat_texts(added: usize, removed: usize) -> (Option<String>, Option<String>) {
    let both_zero = added == 0 && removed == 0;
    (
        (added > 0 || both_zero).then(|| format!("+{added}")),
        (removed > 0 || both_zero).then(|| format!("\u{2212}{removed}")),
    )
}

impl RenderOnce for DiffStats {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = TenonColors::get(cx);
        let (added, removed) = stat_texts(self.added, self.removed);
        h_flex()
            .flex_none()
            .gap_1()
            .text_xs()
            .children(added.map(|text| div().text_color(colors.added).child(text)))
            .children(removed.map(|text| div().text_color(colors.deleted).child(text)))
    }
}

/// The bar above a file's diff: an optional fold caret, the status letter, the path with
/// its folder muted and its name strong (a rename shows `old → new`), the line counts, a
/// note (Binary, Mode changed) and the actions at the end, in groups split by hairlines.
/// [`FileHeader::on_copy`] puts a small copy button right after the path.
///
/// `h_7` like a pane header, `background`, a hairline below. In a diff of several files the
/// header of the file at the top is pinned there ([`FileHeader::pinned`], placed with
/// [`sticky_header`]).
#[derive(IntoElement)]
pub struct FileHeader {
    id: ElementId,
    path: SharedString,
    old_path: Option<SharedString>,
    status: Option<FileStatus>,
    stats: Option<(usize, usize)>,
    note: Option<SharedString>,
    collapsed: Option<bool>,
    pinned: bool,
    bare: bool,
    groups: Vec<AnyElement>,
    on_toggle: Option<ClickHandler>,
    on_copy: Option<(SharedString, ClickHandler)>,
}

impl FileHeader {
    /// `path` relative to the repository, with `/` between folders.
    pub fn new(id: impl Into<ElementId>, path: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            path: path.into(),
            old_path: None,
            status: None,
            stats: None,
            note: None,
            collapsed: None,
            pinned: false,
            bare: false,
            groups: Vec::new(),
            on_toggle: None,
            on_copy: None,
        }
    }

    /// The path before a rename or copy; shown as `old → new` when it differs.
    pub fn old_path(mut self, old_path: impl Into<SharedString>) -> Self {
        self.old_path = Some(old_path.into());
        self
    }

    /// The status letter before the path.
    pub fn status(mut self, status: FileStatus) -> Self {
        self.status = Some(status);
        self
    }

    /// The added and removed line counts after the path.
    pub fn stats(mut self, added: usize, removed: usize) -> Self {
        self.stats = Some((added, removed));
        self
    }

    /// A muted word after the counts ("Binary", "Mode changed", "Added").
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// Shows a fold caret; `collapsed` turns it right. The whole header toggles.
    pub fn collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = Some(collapsed);
        self
    }

    /// Drawn pinned at the top of a scrolled diff (the same look, over the content).
    pub fn pinned(mut self, pinned: bool) -> Self {
        self.pinned = pinned;
        self
    }

    /// Only the content, without the frame: no height, background, hairline or caret, for a
    /// host that draws the shell itself (gpui-kit's `Diff::render_header` keeps its own
    /// height, hairline and chevron). The row is clickable with [`FileHeader::on_toggle`].
    pub fn bare(mut self, bare: bool) -> Self {
        self.bare = bare;
        self
    }

    /// A group of actions at the end (buttons, a segmented switch); groups are split by a
    /// hairline.
    pub fn action_group(mut self, group: impl IntoElement) -> Self {
        self.groups.push(group.into_any_element());
        self
    }

    /// A small copy button right after the path; `label` is its tooltip ("Copy path").
    /// Its click does not fold the file.
    pub fn on_copy(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_copy = Some((label.into(), Rc::new(handler)));
        self
    }

    /// A click on the header folds or unfolds the file. Implies a caret.
    pub fn on_toggle(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.collapsed.get_or_insert(false);
        self.on_toggle = Some(Rc::new(handler));
        self
    }
}

/// The parts a header shows of `path`: the folder with its trailing `/` (empty at the top)
/// and the file name.
pub fn path_parts(path: &str) -> (&str, &str) {
    match path.trim_end_matches('/').rfind(['/', '\\']) {
        Some(ix) => path.split_at(ix + 1),
        None => ("", path),
    }
}

/// The text of a header's path: `old → new` for a rename, the path otherwise. Also the
/// accessible label.
pub fn header_label(path: &str, old_path: Option<&str>) -> String {
    match old_path {
        Some(old) if old != path => format!("{old} \u{2192} {path}"),
        _ => path.to_owned(),
    }
}

fn path_element(path: &str, cx: &App) -> AnyElement {
    let (folder, name) = path_parts(path);
    // A long folder shrinks with an ellipsis; the name stays whole.
    h_flex()
        .min_w_0()
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_color(cx.theme().muted_foreground)
                .child(folder.to_owned()),
        )
        .child(
            div()
                .flex_none()
                .whitespace_nowrap()
                .font_medium()
                .child(name.to_owned()),
        )
        .into_any_element()
}

impl RenderOnce for FileHeader {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (border, muted, hover) = (theme.border, theme.muted_foreground, theme.list_hover);
        let label = header_label(&self.path, self.old_path.as_deref());
        let renamed = self
            .old_path
            .as_ref()
            .filter(|old| **old != self.path)
            .cloned();
        let bare = self.bare;
        let groups = self.groups.len();
        let copy = self.on_copy.map(|(label, handler)| {
            IconButton::new(
                ElementId::Name(format!("{}-copy", self.id).into()),
                Ph::Copy,
                label,
            )
            .icon_color(muted)
            .stop_propagation()
            .on_click(move |event, window, cx| handler(event, window, cx))
        });
        let mut actions = h_flex().flex_none().gap_1();
        for (ix, group) in self.groups.into_iter().enumerate() {
            if ix > 0 {
                actions = actions.child(ToolbarSeparator);
            }
            actions = actions.child(h_flex().gap_0p5().child(group));
        }
        h_flex()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .aria_label(label)
            .w_full()
            .min_w_0()
            .text_sm()
            .when(!bare, |this| {
                this.flex_none()
                    .h(height::PANE_HEADER)
                    .px_2()
                    .gap_1p5()
                    .bg(theme.background)
                    .border_b_1()
                    .border_color(border)
            })
            .when(bare, |this| this.gap_2())
            .when(self.pinned && !bare, |this| this.occlude())
            .when_some(self.collapsed.filter(|_| !bare), |this, collapsed| {
                this.child(
                    Icon::new(if collapsed {
                        Ph::CaretRight
                    } else {
                        Ph::CaretDown
                    })
                    .size(icon::SMALL)
                    .flex_none()
                    .text_color(muted),
                )
            })
            .when_some(self.status, |this, status| {
                this.child(StatusLetter::new(status))
            })
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .gap_1()
                    .when_some(renamed, |this, old| {
                        this.child(div().min_w_0().truncate().text_color(muted).child(old))
                            .child(div().flex_none().text_color(muted).child("\u{2192}"))
                    })
                    .child(path_element(&self.path, cx))
                    .children(copy)
                    .when_some(self.stats, |this, (added, removed)| {
                        this.child(DiffStats::new(added, removed))
                    })
                    .when_some(self.note, |this, note| {
                        this.child(div().flex_none().text_xs().text_color(muted).child(note))
                    }),
            )
            .when(groups > 0, |this| this.child(actions))
            .when_some(self.on_toggle, |this, handler| {
                this.cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .on_click(move |event, window, cx| {
                        // A pinned copy lies over the header itself; only one may toggle.
                        cx.stop_propagation();
                        handler(event, window, cx);
                    })
            })
    }
}

/// Where the pinned header of a scrolled diff of several files goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StickyHeader {
    /// The file whose header is pinned.
    pub file: usize,
    /// How far up it is pushed (0 or less) by the next file's header coming in from below.
    pub offset: f32,
}

/// The header to pin at the top of a diff scrolled to `scroll_top`, given where each
/// file's header starts (`starts`, ascending, in the same unit) and a header's `height`:
/// the last file whose header has scrolled out of view, pushed up while the next header
/// approaches. `None` while the first header is fully in view.
pub fn sticky_header(starts: &[f32], height: f32, scroll_top: f32) -> Option<StickyHeader> {
    let file = starts.iter().rposition(|start| *start <= scroll_top)?;
    if scroll_top <= starts[file] {
        // The header itself is at the top: nothing to pin over it.
        return None;
    }
    let offset = starts
        .get(file + 1)
        .map_or(0., |next| (next - scroll_top - height).min(0.));
    Some(StickyHeader { file, offset })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_folder_and_name() {
        assert_eq!(
            path_parts("crates/tenon/src/main.rs"),
            ("crates/tenon/src/", "main.rs")
        );
        assert_eq!(path_parts("README.md"), ("", "README.md"));
        assert_eq!(path_parts("docs/"), ("", "docs/"));
    }

    #[test]
    fn labels_renames() {
        assert_eq!(header_label("b.rs", Some("a.rs")), "a.rs \u{2192} b.rs");
        assert_eq!(header_label("b.rs", Some("b.rs")), "b.rs");
        assert_eq!(header_label("b.rs", None), "b.rs");
    }

    #[test]
    fn stat_texts_leave_out_zero_sides() {
        assert_eq!(
            stat_texts(3, 1),
            (Some(String::from("+3")), Some(String::from("\u{2212}1")))
        );
        assert_eq!(stat_texts(3, 0), (Some(String::from("+3")), None));
        assert_eq!(stat_texts(0, 2), (None, Some(String::from("\u{2212}2"))));
        assert_eq!(
            stat_texts(0, 0),
            (Some(String::from("+0")), Some(String::from("\u{2212}0")))
        );
    }

    #[test]
    fn pins_the_header_scrolled_past() {
        let starts = [0., 100., 300.];
        assert_eq!(sticky_header(&starts, 20., 0.), None);
        assert_eq!(
            sticky_header(&starts, 20., 50.),
            Some(StickyHeader {
                file: 0,
                offset: 0.
            })
        );
        // The next header is 10 below the top: the pinned one is pushed up by 10.
        assert_eq!(
            sticky_header(&starts, 20., 90.),
            Some(StickyHeader {
                file: 0,
                offset: -10.
            })
        );
        assert_eq!(sticky_header(&starts, 20., 100.), None);
        assert_eq!(
            sticky_header(&starts, 20., 400.),
            Some(StickyHeader {
                file: 2,
                offset: 0.
            })
        );
        assert_eq!(sticky_header(&[], 20., 10.), None);
    }
}

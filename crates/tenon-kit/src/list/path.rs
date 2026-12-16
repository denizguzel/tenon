//! A path row: icon, path, place chip and a remove button.

use std::rc::Rc;

use super::ClickHandler;
use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement as _, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};

use crate::controls::IconButton;
use crate::foundations::tokens::icon;
use crate::foundations::{Badge, Tone};
use crate::icons::Ph;

/// Where the path lives, shown as a muted [`Badge`]: a platform logo and a name ("Windows",
/// "Ubuntu").
#[derive(Debug, Clone)]
pub struct Place {
    pub logo: Ph,
    pub name: SharedString,
}

impl Place {
    pub fn new(logo: Ph, name: impl Into<SharedString>) -> Self {
        Self {
            logo,
            name: name.into(),
        }
    }
}

/// How a path too long for its row is cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PathTruncation {
    /// The start is cut, the last folder or file name always stays visible.
    #[default]
    Middle,
    /// The end is cut.
    End,
}

/// Splits `path` before its last component (and the separator in front of it), so the head
/// can shrink with an ellipsis while the tail stays whole: `C:\a\b\c` gives `C:\a\b` and
/// `\c`. Both `/` and `\` separate; a trailing separator belongs to the last component. A
/// path without a separator is all tail.
pub fn split_path(path: &str) -> (&str, &str) {
    let trimmed = path.trim_end_matches(['/', '\\']);
    match trimmed.rfind(['/', '\\']) {
        // `/name` or `C:\name`: nothing worth shrinking in front.
        Some(0) | None => ("", path),
        Some(ix) if trimmed[..ix].ends_with(':') => ("", path),
        Some(ix) => path.split_at(ix),
    }
}

/// The path text: a mono line cut by `truncation` (see [`PathTruncation`]).
pub(crate) fn path_text(path: SharedString, truncation: PathTruncation, cx: &App) -> AnyElement {
    let mono = cx.theme().mono_font_family.clone();
    let line = h_flex().flex_1().min_w_0().font_family(mono).text_sm();
    match truncation {
        PathTruncation::End => line
            .child(div().min_w_0().truncate().child(path))
            .into_any_element(),
        PathTruncation::Middle => {
            let (head, tail) = split_path(&path);
            let (head, tail) = (head.to_string(), tail.to_string());
            line.child(div().min_w_0().truncate().child(head))
                .child(div().flex_none().whitespace_nowrap().child(tail))
                .into_any_element()
        }
    }
}

/// A folder in a list (source folders): a leading icon, the path in mono (cut in the middle
/// by default), a [`Place`] badge and a remove [`IconButton`].
#[derive(IntoElement)]
pub struct PathRow {
    id: ElementId,
    path: SharedString,
    icon: Ph,
    place: Option<Place>,
    truncation: PathTruncation,
    bordered: bool,
    remove: Option<(SharedString, ClickHandler)>,
}

impl PathRow {
    pub fn new(id: impl Into<ElementId>, path: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            path: path.into(),
            icon: Ph::Folder,
            place: None,
            truncation: PathTruncation::Middle,
            bordered: false,
            remove: None,
        }
    }

    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = icon;
        self
    }

    pub fn place(mut self, place: Place) -> Self {
        self.place = Some(place);
        self
    }

    pub fn truncation(mut self, truncation: PathTruncation) -> Self {
        self.truncation = truncation;
        self
    }

    /// A hairline above the row, for the second row on in a list between hairlines.
    pub fn border_top(mut self, bordered: bool) -> Self {
        self.bordered = bordered;
        self
    }

    /// Shows the remove button; `label` is its tooltip and accessible label.
    pub fn on_remove(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.remove = Some((label.into(), Rc::new(handler)));
        self
    }
}

impl RenderOnce for PathRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let remove_id = (self.id.clone(), "remove");
        h_flex()
            .id(self.id)
            .test_support()
            .role(Role::ListItem)
            .aria_label(self.path.clone())
            .w_full()
            .h_8()
            .pl_3()
            .pr_1()
            .gap_2()
            .when(self.bordered, |this| {
                this.border_t_1().border_color(theme.border)
            })
            .child(
                Icon::new(self.icon)
                    .size(icon::DEFAULT)
                    .flex_none()
                    .text_color(theme.muted_foreground),
            )
            .child(path_text(self.path, self.truncation, cx))
            .when_some(self.place, |this, place| {
                this.child(Badge::new(place.name).icon(place.logo).tone(Tone::Muted))
            })
            .when_some(self.remove, |this, (label, handler)| {
                this.child(
                    IconButton::new(remove_id, Ph::X, label)
                        .on_click(move |event, window, cx| handler(event, window, cx)),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::split_path;

    #[test]
    fn splits_before_the_last_component() {
        assert_eq!(
            split_path(r"C:\Users\me\project"),
            (r"C:\Users\me", r"\project")
        );
        assert_eq!(split_path("/home/me/project"), ("/home/me", "/project"));
        assert_eq!(split_path("/home/me/project/"), ("/home/me", "/project/"));
    }

    #[test]
    fn short_paths_are_all_tail() {
        assert_eq!(split_path("project"), ("", "project"));
        assert_eq!(split_path("/home"), ("", "/home"));
        assert_eq!(split_path(r"C:\repo"), ("", r"C:\repo"));
        assert_eq!(split_path(""), ("", ""));
        assert_eq!(split_path("/"), ("", "/"));
    }

    #[test]
    fn mixed_separators_and_unc() {
        assert_eq!(
            split_path(r"\\wsl.localhost\Ubuntu\home\me\repo"),
            (r"\\wsl.localhost\Ubuntu\home\me", r"\repo")
        );
        assert_eq!(split_path(r"C:\a/b"), (r"C:\a", "/b"));
    }
}

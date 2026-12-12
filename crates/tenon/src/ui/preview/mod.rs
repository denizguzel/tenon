//! Previews of changed files, next to or instead of their text diff: pictures (compared in
//! several ways), rendered Markdown, data files key by key, CSV/TSV tables, lockfiles package by
//! package, and what git knows about a file (mode, link target, submodule, Git LFS). [`diff`] loads a file's diff and its preview in one
//! background task; the diff panes keep the preview as a [`PreviewView`] and show it with
//! [`with_diff`] (a text file) or [`alone`] (a binary file).
//!
//! Text files with a preview get a switch above their diff: the changes, the preview of
//! the new version, or the previews of both versions. The choice is a diff setting shared
//! by every kind of preview.

mod binary;
mod data;
mod git_file;
mod image;
mod lockfile;
mod markdown;
mod notebook;
mod table;

pub(crate) use image::ImageView;

use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, Entity, ImageFormat, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div,
};
use tenon_backend::Backend;
use tenon_model::{DiffContent, DiffOptions, DiffTarget, FileDiff, RepoId};

use super::diff_settings;
use crate::settings::PreviewMode;

/// What a file's preview loaded, on the background thread.
pub(crate) enum Preview {
    Image(image::ImagePreview),
    Markdown(markdown::MarkdownPreview),
    Data(data::DataPreview),
    Table(table::TablePreview),
    Lockfile(lockfile::LockfilePreview),
    Notebook(notebook::NotebookPreview),
    Git(git_file::GitPreview),
    Binary(Box<binary::BinaryPreview>),
}

/// A preview on screen.
#[derive(Clone)]
pub(crate) enum PreviewView {
    Image(Entity<ImageView>),
    Markdown(Rc<markdown::MarkdownView>),
    Data(Rc<data::DataView>),
    Table(Rc<table::TableView>),
    Lockfile(Rc<lockfile::LockfileView>),
    Notebook(Rc<notebook::NotebookView>),
    Git(Rc<git_file::GitPreview>),
    Binary(Rc<binary::BinaryView>),
}

/// The kinds of files with a preview.
enum Kind {
    Image,
    Markdown,
    Data(crate::preview::data::Format),
    Table(char),
    Lockfile(crate::preview::lockfile::Kind),
    Notebook,
    Binary,
}

/// The diff of `target`, and its preview when the file has one. Runs on a background
/// thread.
pub(crate) fn diff(
    backend: &dyn Backend,
    repo: RepoId,
    target: DiffTarget,
    options: DiffOptions,
) -> tenon_model::Result<(FileDiff, Option<Preview>)> {
    let diff = backend.diff(repo, target.clone(), options)?;
    let path = diff.path.as_str();
    let facts = match &diff.content {
        DiffContent::Text { patch } => crate::preview::git_file::facts(patch),
        _ => Default::default(),
    };
    // A picture kept in Git LFS: its diff is the pointer's, its sides the picture.
    let lfs_picture = facts.lfs.is_some() && image::format(path).is_some();
    let kind = match &diff.content {
        // A link or a submodule is not the file its name suggests.
        _ if facts.link.is_some() || facts.submodule.is_some() => None,
        DiffContent::Binary if image::format(path).is_some() => Some(Kind::Image),
        DiffContent::Binary => Some(Kind::Binary),
        DiffContent::Text { .. } if lfs_picture => Some(Kind::Image),
        DiffContent::Text { .. } if image::format(path) == Some(ImageFormat::Svg) => {
            Some(Kind::Image)
        }
        DiffContent::Text { .. } if crate::preview::notebook::is_notebook(path) => {
            Some(Kind::Notebook)
        }
        DiffContent::Text { .. } if crate::preview::markdown::is_markdown(path) => {
            Some(Kind::Markdown)
        }
        DiffContent::Text { .. } => crate::preview::lockfile::kind(path)
            .map(Kind::Lockfile)
            .or_else(|| crate::preview::data::format(path).map(Kind::Data))
            .or_else(|| crate::preview::table::delimiter(path).map(Kind::Table)),
        _ => None,
    };
    let preview = kind.and_then(|kind| {
        let mut sides = backend
            .diff_sides(repo, target, diff.old_path.clone())
            .ok()?;
        if lfs_picture {
            // A pointer whose object is not downloaded is no picture.
            let not_pointer = |bytes: &Vec<u8>| {
                bytes.len() > 1024
                    || crate::preview::git_file::lfs_pointer(&String::from_utf8_lossy(bytes))
                        .is_none()
            };
            sides.old = sides.old.filter(not_pointer);
            sides.new = sides.new.filter(not_pointer);
        }
        match kind {
            Kind::Image => image::load(&diff, sides).map(Preview::Image),
            Kind::Markdown => markdown::load(&diff, sides).map(Preview::Markdown),
            Kind::Data(format) => data::load(&diff, format, sides).map(Preview::Data),
            Kind::Table(delimiter) => table::load(&diff, delimiter, sides).map(Preview::Table),
            Kind::Lockfile(kind) => lockfile::load(&diff, kind, sides).map(Preview::Lockfile),
            Kind::Notebook => notebook::load(&diff, sides).map(Preview::Notebook),
            Kind::Binary => {
                binary::load(&diff, sides).map(|preview| Preview::Binary(Box::new(preview)))
            }
        }
    });
    // Otherwise, what git says about the file (its mode, link target, submodule, LFS).
    let preview =
        preview.or_else(|| git_file::load(backend, repo, &diff.path, facts).map(Preview::Git));
    Ok((diff, preview))
}

impl Preview {
    /// The view for this preview of a file in the repository at `root` (as opened).
    /// `current`, the preview on screen, is kept when it is of the same kind, so a refresh
    /// keeps its zoom and handles.
    pub(crate) fn into_view(
        self,
        root: &str,
        current: Option<&PreviewView>,
        cx: &mut App,
    ) -> PreviewView {
        match (self, current) {
            (Preview::Image(preview), Some(PreviewView::Image(view))) => {
                view.update(cx, |view, cx| view.set_preview(preview, cx));
                PreviewView::Image(view.clone())
            }
            (Preview::Image(preview), _) => PreviewView::Image(preview.into_view(cx)),
            (Preview::Markdown(preview), current) => {
                let previous = match current {
                    Some(PreviewView::Markdown(view)) => Some(view.as_ref()),
                    _ => None,
                };
                PreviewView::Markdown(Rc::new(markdown::MarkdownView::new(
                    preview, root, previous,
                )))
            }
            (Preview::Data(preview), current) => {
                let previous = match current {
                    Some(PreviewView::Data(view)) => Some(view.as_ref()),
                    _ => None,
                };
                PreviewView::Data(Rc::new(data::DataView::new(preview, previous)))
            }
            (Preview::Table(preview), current) => {
                let previous = match current {
                    Some(PreviewView::Table(view)) => Some(view.as_ref()),
                    _ => None,
                };
                PreviewView::Table(Rc::new(table::TableView::new(preview, previous)))
            }
            (Preview::Git(preview), _) => PreviewView::Git(Rc::new(preview)),
            (Preview::Binary(preview), current) => {
                let previous = match current {
                    Some(PreviewView::Binary(view)) => Some(view.as_ref()),
                    _ => None,
                };
                PreviewView::Binary(Rc::new(binary::BinaryView::new(*preview, previous)))
            }
            (Preview::Notebook(preview), current) => {
                let previous = match current {
                    Some(PreviewView::Notebook(view)) => Some(view.as_ref()),
                    _ => None,
                };
                PreviewView::Notebook(Rc::new(notebook::NotebookView::new(preview, previous)))
            }
            (Preview::Lockfile(preview), current) => {
                let previous = match current {
                    Some(PreviewView::Lockfile(view)) => Some(view.as_ref()),
                    _ => None,
                };
                PreviewView::Lockfile(Rc::new(lockfile::LockfileView::new(preview, previous)))
            }
        }
    }
}

/// `diff` (a text diff) with its file's preview, if it has one.
pub(crate) fn with_diff(
    preview: Option<&PreviewView>,
    diff: impl IntoElement,
    cx: &App,
) -> AnyElement {
    let diff = diff.into_any_element();
    match preview {
        None => diff,
        // A picture with a text diff: an SVG's pictures over its text; one kept in Git LFS
        // is shown instead of its pointer.
        Some(PreviewView::Image(view)) if view.read(cx).is_svg() => {
            image::with_band(view, diff, cx)
        }
        Some(PreviewView::Image(view)) => view.clone().into_any_element(),
        Some(PreviewView::Git(preview)) => git_file::with_diff(preview, diff, cx),
        // Binary files have no text diff.
        Some(PreviewView::Binary(_)) => diff,
        Some(PreviewView::Markdown(preview)) => markdown::with_diff(preview, diff, cx),
        Some(PreviewView::Data(view)) => data::with_diff(view, diff, cx),
        Some(PreviewView::Table(view)) => table::with_diff(view, diff, cx),
        Some(PreviewView::Lockfile(view)) => lockfile::with_diff(view, diff, cx),
        Some(PreviewView::Notebook(view)) => notebook::with_diff(view, diff, cx),
    }
}

/// A binary file's preview, shown instead of its diff.
pub(crate) fn alone(preview: &PreviewView, cx: &App) -> AnyElement {
    match preview {
        PreviewView::Image(view) => view.clone().into_any_element(),
        PreviewView::Binary(view) => binary::render(view, cx),
        // The others are text: they always come with a diff.
        PreviewView::Markdown(_)
        | PreviewView::Data(_)
        | PreviewView::Table(_)
        | PreviewView::Lockfile(_)
        | PreviewView::Notebook(_)
        | PreviewView::Git(_) => div().into_any_element(),
    }
}

/// The mode a text preview is shown in: the setting, with Before and after falling back to
/// the preview when the file has only one version.
fn mode(both: bool, cx: &App) -> PreviewMode {
    match diff_settings::get(cx).preview_mode {
        PreviewMode::BeforeAfter if !both => PreviewMode::Preview,
        mode => mode,
    }
}

/// A text preview's pane: the switch between `modes` (the changes and the previews, with
/// their labels) over `body`.
fn pane(
    mode: PreviewMode,
    modes: &[(PreviewMode, String)],
    body: AnyElement,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let switch = super::style::segmented(cx)
        .h(gpui_kit::rems(1.625))
        .children(modes.iter().map(|(each, label)| {
            let each = *each;
            super::style::segment(
                div()
                    .id(match each {
                        PreviewMode::Changes => "preview-mode-changes",
                        PreviewMode::Preview => "preview-mode-preview",
                        PreviewMode::BeforeAfter => "preview-mode-before-after",
                    })
                    .flex()
                    .items_center()
                    .on_click(move |_, _, cx| {
                        diff_settings::update(cx, |preferences| {
                            preferences.preview_mode = each;
                        });
                    }),
                each == mode,
                cx,
            )
            .text_xs()
            .px_2()
            .child(label.clone())
        }));
    v_flex()
        .size_full()
        .min_h_0()
        .child(
            h_flex()
                .flex_none()
                .px_3()
                .py_1()
                .border_b_1()
                .border_color(theme.border)
                .child(switch),
        )
        .child(v_flex().flex_1().min_h_0().size_full().child(body))
        .into_any_element()
}

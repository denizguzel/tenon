//! The splits between panes that are worth keeping (History's list and details, the
//! commit beside its diff, Local Changes' files beside the diff): a drag sets the size
//! for every repository tab and the workspace saves it. Other splits keep their default.

use gpui_kit::{App, Pixels, Window};

use crate::settings::PaneSizes;

/// The sizes in use; set from the settings at start.
pub(super) struct Sizes(pub(super) PaneSizes);

impl gpui_kit::Global for Sizes {}

#[derive(Debug, Clone, Copy)]
pub(super) enum Pane {
    HistoryList,
    HistoryCommit,
    ChangesFiles,
}

fn slot(sizes: &mut PaneSizes, pane: Pane) -> &mut Option<f32> {
    match pane {
        Pane::HistoryList => &mut sizes.history_list,
        Pane::HistoryCommit => &mut sizes.history_commit,
        Pane::ChangesFiles => &mut sizes.changes_files,
    }
}

pub(super) fn sizes(cx: &App) -> PaneSizes {
    cx.try_global::<Sizes>()
        .map(|sizes| sizes.0)
        .unwrap_or_default()
}

/// The size of the first panel of `pane`'s split: the one last dragged to, otherwise
/// `default` (pixels at 100% zoom), zoomed.
pub(super) fn size(pane: Pane, default: f32, cx: &App) -> Pixels {
    let mut sizes = sizes(cx);
    let saved = *slot(&mut sizes, pane);
    super::theme::zoomed(saved.unwrap_or(default), cx)
}

/// For the kit's `Split::on_resize` with `SplitSize::Pixels`: keeps the first panel's size.
pub(super) fn remember_split(
    pane: Pane,
) -> impl Fn(tenon_kit::layout::SplitSize, &mut Window, &mut App) {
    move |size, _, cx| {
        if let tenon_kit::layout::SplitSize::Pixels(px) = size {
            keep(pane, gpui_kit::px(px), cx);
        }
    }
}

/// Keeps `first` (window pixels) as `pane`'s size, unzoomed.
fn keep(pane: Pane, first: Pixels, cx: &mut App) {
    let size = first.as_f32() / super::theme::zoom(cx);
    let mut sizes = sizes(cx);
    let kept = slot(&mut sizes, pane);
    if kept.is_some_and(|kept| (kept - size).abs() < 0.5) {
        return;
    }
    *kept = Some(size.round());
    cx.set_global(Sizes(sizes));
}

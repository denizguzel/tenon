//! Binary files without a picture: a card saying what the file is and how its size
//! changed, with what is inside an archive, a font's letters, how long a recording is
//! and how it is encoded, and the bytes themselves side by side.

use std::borrow::Cow;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::{ActiveTheme as _, h_flex, scroll::Scrollbar, v_flex};
use gpui_kit::{
    AnyElement, App, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, UniformListScrollHandle, div,
    prelude::FluentBuilder as _, px, rems, uniform_list,
};
use tenon_model::{DiffSides, FileDiff};

use super::data::{Kind as LineKind, Line, change_list};
use crate::i18n::fl;
use crate::preview::binary::{self, EntryChange, FontInfo, Kind, PdfInfo};
use crate::preview::media::{self, Container, MediaInfo};
use crate::ui::theme::TenonColors;

/// Bytes per hex row.
const ROW_BYTES: usize = 16;

/// Files with more hex rows than this show only the rows that differ at first.
const LONG_HEX_ROWS: usize = 64;

/// What a binary file is, worked out on the background thread.
pub(crate) struct BinaryPreview {
    path: String,
    old: Option<Arc<Vec<u8>>>,
    new: Option<Arc<Vec<u8>>>,
    kind: Kind,
    pdf: Option<(Option<PdfInfo>, Option<PdfInfo>)>,
    font: Option<FontInfo>,
    /// The old side's font facts, when the file was a font before and after.
    old_font: Option<FontInfo>,
    entries: Option<Entries>,
    media: Option<Media>,
    /// The hex rows whose bytes differ between the versions.
    changed_rows: Arc<Vec<usize>>,
}

/// An audio or video file's headers, read from each version that is one.
struct Media {
    container: Container,
    old: Option<MediaInfo>,
    new: Option<MediaInfo>,
}

impl Media {
    fn latest(&self) -> Option<&MediaInfo> {
        self.new.as_ref().or(self.old.as_ref())
    }
}

/// An archive's changed files, and how many were added, changed and removed.
struct Entries {
    lines: Arc<Vec<Line>>,
    counts: (usize, usize, usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Contents,
    Sample,
    Hex,
}

/// A binary preview on screen; a refresh of the same file keeps the tab and scrolling.
pub(crate) struct BinaryView {
    preview: BinaryPreview,
    tab: Rc<Cell<Option<Tab>>>,
    only_changed: Rc<Cell<Option<bool>>>,
    entries_scroll: UniformListScrollHandle,
    hex_scroll: UniformListScrollHandle,
    /// Whether the font was handed to the text system (and took it), once it was.
    font_added: Rc<Cell<Option<bool>>>,
}

impl BinaryView {
    pub(super) fn new(preview: BinaryPreview, previous: Option<&BinaryView>) -> Self {
        match previous.filter(|previous| previous.preview.path == preview.path) {
            Some(previous) => Self {
                preview,
                tab: Rc::clone(&previous.tab),
                only_changed: Rc::clone(&previous.only_changed),
                entries_scroll: previous.entries_scroll.clone(),
                hex_scroll: previous.hex_scroll.clone(),
                font_added: Rc::clone(&previous.font_added),
            },
            None => Self {
                preview,
                tab: Rc::default(),
                only_changed: Rc::default(),
                entries_scroll: UniformListScrollHandle::new(),
                hex_scroll: UniformListScrollHandle::new(),
                font_added: Rc::default(),
            },
        }
    }

    fn tabs(&self) -> Vec<Tab> {
        let mut tabs = Vec::new();
        if self.preview.entries.is_some() {
            tabs.push(Tab::Contents);
        }
        if self.preview.font.is_some() {
            tabs.push(Tab::Sample);
        }
        if self.preview.old.is_some() || self.preview.new.is_some() {
            tabs.push(Tab::Hex);
        }
        tabs
    }

    fn only_changed(&self) -> bool {
        let rows = self.rows();
        self.only_changed.get().unwrap_or(
            rows > LONG_HEX_ROWS
                && !self.preview.changed_rows.is_empty()
                && self.preview.old.is_some()
                && self.preview.new.is_some(),
        )
    }

    fn rows(&self) -> usize {
        let len = |side: &Option<Arc<Vec<u8>>>| side.as_ref().map_or(0, |bytes| bytes.len());
        len(&self.preview.old)
            .max(len(&self.preview.new))
            .div_ceil(ROW_BYTES)
    }
}

/// Reads what the two versions of `diff`'s file are. Runs on a background thread.
pub(super) fn load(diff: &FileDiff, sides: DiffSides) -> Option<BinaryPreview> {
    let old = sides.old.map(Arc::new);
    let new = sides.new.map(Arc::new);
    let latest = new.as_ref().or(old.as_ref())?;
    let kind = binary::kind(latest);
    let pdf = (kind == Kind::Pdf).then(|| {
        let info = |side: &Option<Arc<Vec<u8>>>| {
            side.as_ref()
                .filter(|bytes| binary::kind(bytes) == Kind::Pdf)
                .map(|bytes| binary::pdf_info(bytes))
        };
        (info(&old), info(&new))
    });
    let font = (kind == Kind::Font)
        .then(|| binary::font_info(latest))
        .flatten();
    let old_font = font
        .as_ref()
        .and(new.as_ref())
        .and(old.as_ref())
        .and_then(|bytes| binary::font_info(bytes));
    let entries = {
        let list = |side: &Option<Arc<Vec<u8>>>| match side {
            Some(bytes) => binary::entries(binary::kind(bytes), bytes),
            None => Some(Vec::new()),
        };
        match (list(&old), list(&new)) {
            (Some(before), Some(after)) if !(before.is_empty() && after.is_empty()) => {
                let mut counts = (0, 0, 0);
                let lines = binary::entry_changes(&before, &after)
                    .into_iter()
                    .map(|change| match change {
                        EntryChange::Added { name, size } => {
                            counts.0 += 1;
                            line(LineKind::Added, name, None, Some(size))
                        }
                        EntryChange::Changed { name, old, new } => {
                            counts.1 += 1;
                            line(LineKind::Changed, name, Some(old), Some(new))
                        }
                        EntryChange::Removed { name, size } => {
                            counts.2 += 1;
                            line(LineKind::Removed, name, Some(size), None)
                        }
                    })
                    .collect();
                Some(Entries {
                    lines: Arc::new(lines),
                    counts,
                })
            }
            _ => None,
        }
    };
    let media = media::container(latest).map(|container| {
        let info = |side: &Option<Arc<Vec<u8>>>| {
            side.as_ref()
                .filter(|bytes| media::container(bytes) == Some(container))
                .map(|bytes| media::info(container, bytes))
        };
        Media {
            container,
            old: info(&old),
            new: info(&new),
        }
    });
    let changed_rows = match (&old, &new) {
        (Some(old), Some(new)) => {
            let rows = old.len().max(new.len()).div_ceil(ROW_BYTES);
            (0..rows)
                .filter(|row| {
                    let range = row * ROW_BYTES..(row + 1) * ROW_BYTES;
                    old.get(range.start..range.end.min(old.len()))
                        != new.get(range.start..range.end.min(new.len()))
                })
                .collect()
        }
        _ => Vec::new(),
    };
    Some(BinaryPreview {
        path: diff.path.clone(),
        old,
        new,
        kind,
        pdf,
        font,
        old_font,
        entries,
        media,
        changed_rows: Arc::new(changed_rows),
    })
}

fn line(kind: LineKind, name: String, old: Option<u64>, new: Option<u64>) -> Line {
    let size = |size: Option<u64>| size.map(|size| crate::text::file_size(size).into());
    Line {
        kind,
        label: Some(name.into()),
        old: size(old),
        new: size(new),
        direct: false,
    }
}

/// The binary file's card and its tabs.
pub(super) fn render(view: &BinaryView, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let tabs = view.tabs();
    let tab = view
        .tab
        .get()
        .filter(|tab| tabs.contains(tab))
        .or_else(|| tabs.first().copied());
    let body = match tab {
        Some(Tab::Contents) => contents(view, cx),
        Some(Tab::Sample) => sample(view, cx),
        Some(Tab::Hex) => hex(view, cx),
        None => div().into_any_element(),
    };
    v_flex()
        .size_full()
        .min_h_0()
        .child(
            v_flex()
                .flex_none()
                .px_4()
                .py_3()
                .gap_1p5()
                .border_b_1()
                .border_color(theme.border)
                .child(card(view, cx))
                .when(tabs.len() > 1, |card| {
                    card.child(div().pt_1().child(tab_switch(view, &tabs, tab, cx)))
                }),
        )
        .child(v_flex().flex_1().min_h_0().size_full().child(body))
        .into_any_element()
}

fn kind_name(preview: &BinaryPreview) -> String {
    if let Some(media) = &preview.media {
        return match media.latest().is_some_and(|info| info.video.is_some()) {
            true => fl!("binary-kind-video"),
            false => fl!("binary-kind-audio"),
        };
    }
    match preview.kind {
        Kind::Pdf => fl!("binary-kind-pdf"),
        Kind::Zip => fl!("binary-kind-zip"),
        Kind::Tar => fl!("binary-kind-tar"),
        Kind::Gzip => fl!("binary-kind-gzip"),
        Kind::SevenZip => fl!("binary-kind-7z"),
        Kind::Rar => fl!("binary-kind-rar"),
        Kind::Font => fl!("binary-kind-font"),
        Kind::WebFont => fl!("binary-kind-web-font"),
        Kind::Wasm => fl!("binary-kind-wasm"),
        Kind::Sqlite => fl!("binary-kind-sqlite"),
        Kind::Elf => fl!("binary-kind-elf"),
        Kind::Executable => fl!("binary-kind-exe"),
        Kind::MachO => fl!("binary-kind-macho"),
        Kind::Unknown => fl!("binary-kind-unknown"),
    }
}

/// What the file is, its size before and after, and what its kind says about it.
fn card(view: &BinaryView, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let colors = TenonColors::get(cx);
    let preview = &view.preview;
    let size = |side: &Option<Arc<Vec<u8>>>| side.as_ref().map(|bytes| bytes.len() as u64);
    let (old, new) = (size(&preview.old), size(&preview.new));
    let muted = theme.muted_foreground;
    let arrow = || div().text_color(muted).child("→");
    let mut sizes = h_flex().gap_2().text_sm();
    match (old, new) {
        (Some(old), Some(new)) => {
            sizes = sizes
                .child(crate::text::file_size(old))
                .child(arrow())
                .child(crate::text::file_size(new));
            if old != new {
                let (sign, by, color) = if new > old {
                    ("+", new - old, colors.added)
                } else {
                    ("−", old - new, colors.deleted)
                };
                #[allow(clippy::cast_precision_loss)] // A rounded percentage.
                let percent = by as f64 / old.max(1) as f64 * 100.0;
                sizes = sizes.child(div().text_color(color).child(fl!(
                    "binary-size-change",
                    change = format!("{sign}{}", crate::text::file_size(by)),
                    percent = format!("{sign}{percent:.0}")
                )));
            }
        }
        (Some(size), None) | (None, Some(size)) => {
            sizes = sizes.child(crate::text::file_size(size));
        }
        (None, None) => {}
    }
    let detail = |label: String, value: AnyElement| {
        h_flex()
            .gap_2()
            .text_sm()
            .child(div().text_color(muted).child(label))
            .child(value)
    };
    let changed = |old: Option<String>, new: Option<String>| -> AnyElement {
        match (old, new) {
            (Some(old), Some(new)) if old != new => h_flex()
                .gap_2()
                .child(old)
                .child(arrow())
                .child(new)
                .into_any_element(),
            (_, Some(value)) | (Some(value), None) => div().child(value).into_any_element(),
            (None, None) => div().into_any_element(),
        }
    };
    let mut details = Vec::new();
    if let Some((old, new)) = &preview.pdf {
        let pages = |info: &Option<PdfInfo>| info.as_ref().and_then(|info| info.pages);
        if pages(old).is_some() || pages(new).is_some() {
            details.push(detail(
                fl!("binary-pages"),
                changed(
                    pages(old).map(|pages| pages.to_string()),
                    pages(new).map(|pages| pages.to_string()),
                ),
            ));
        }
        let title = |info: &Option<PdfInfo>| info.as_ref().and_then(|info| info.title.clone());
        if title(old).is_some() || title(new).is_some() {
            details.push(detail(fl!("binary-title"), changed(title(old), title(new))));
        }
        let version = |info: &Option<PdfInfo>| {
            info.as_ref()
                .map(|info| info.version.clone())
                .filter(|version| !version.is_empty())
        };
        if version(old).is_some() || version(new).is_some() {
            details.push(detail(
                fl!("binary-pdf-version"),
                changed(version(old), version(new)),
            ));
        }
    }
    if let Some(font) = &preview.font {
        let old = preview.old_font.as_ref();
        let name = |font: &FontInfo| format!("{} {}", font.family, font.style).trim().to_owned();
        details.push(detail(
            fl!("binary-font-family"),
            changed(old.map(name), Some(name(font))),
        ));
        if old.and_then(|old| old.version.as_ref()).is_some() || font.version.is_some() {
            details.push(detail(
                fl!("binary-font-version"),
                changed(
                    old.and_then(|old| old.version.clone()),
                    font.version.clone(),
                ),
            ));
        }
        details.push(detail(
            fl!("binary-font-glyphs"),
            changed(
                old.map(|old| old.glyphs.to_string()),
                Some(font.glyphs.to_string()),
            ),
        ));
    }
    if let Some(media) = &preview.media {
        media_details(media, (old, new), &mut |label, old, new| {
            details.push(detail(label, changed(old, new)));
        });
    }
    v_flex()
        .gap_1p5()
        .child(
            h_flex()
                .gap_3()
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .child(kind_name(preview)),
                )
                .child(sizes),
        )
        .children(details)
        .into_any_element()
}

/// The facts an audio or video file's headers give, each as its old and new text;
/// `sizes` are the versions' sizes in bytes, for the bitrate.
fn media_details(
    media: &Media,
    sizes: (Option<u64>, Option<u64>),
    add: &mut dyn FnMut(String, Option<String>, Option<String>),
) {
    let mut fact = |label: String, text: &dyn Fn(&MediaInfo) -> Option<String>| {
        let old = media.old.as_ref().and_then(text);
        let new = media.new.as_ref().and_then(text);
        if old.is_some() || new.is_some() {
            add(label, old, new);
        }
    };
    let container = media.container;
    fact(fl!("binary-format"), &|info| {
        Some(container.name(info).to_owned())
    });
    fact(fl!("binary-duration"), &|info| {
        info.duration.map(media::duration_text)
    });
    fact(fl!("binary-resolution"), &|info| {
        let video = info.video.as_ref()?;
        Some(format!("{} × {}", video.width?, video.height?))
    });
    fact(fl!("binary-frame-rate"), &|info| {
        let rate = info.video.as_ref()?.frame_rate?;
        Some(fl!("binary-fps", fps = decimal(rate, 2)))
    });
    fact(fl!("binary-video-codec"), &|info| {
        info.video.as_ref()?.codec.clone()
    });
    fact(fl!("binary-audio-codec"), &|info| {
        info.audio.as_ref()?.codec.clone()
    });
    fact(fl!("binary-sample-rate"), &|info| {
        let rate = info.audio.as_ref()?.sample_rate?;
        Some(fl!(
            "binary-khz",
            khz = decimal(f64::from(rate) / 1000.0, 1)
        ))
    });
    fact(fl!("binary-channels"), &|info| {
        let count = info.audio.as_ref()?.channels?;
        Some(fl!("binary-channel-count", count = count))
    });
    fact(fl!("binary-bit-depth"), &|info| {
        let bits = info.audio.as_ref()?.bits?;
        Some(fl!("binary-bits", bits = bits))
    });
    // The average over the whole file, from its size and length.
    let bitrate = |size: Option<u64>, info: Option<&MediaInfo>| {
        let seconds = info?.duration.filter(|seconds| *seconds > 0.0)?;
        #[allow(clippy::cast_precision_loss)] // A rounded rate.
        let kbps = size? as f64 * 8.0 / seconds / 1000.0;
        Some(fl!("binary-kbps", kbps = format!("{kbps:.0}")))
    };
    let (old, new) = (
        bitrate(sizes.0, media.old.as_ref()),
        bitrate(sizes.1, media.new.as_ref()),
    );
    if old.is_some() || new.is_some() {
        add(fl!("binary-bitrate"), old, new);
    }
}

/// `value` with at most `places` decimals and no trailing zeros: `29.97`, `30`, `44.1`.
fn decimal(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
        false => text,
    }
}

fn tab_switch(view: &BinaryView, tabs: &[Tab], current: Option<Tab>, cx: &App) -> AnyElement {
    crate::ui::style::segmented(cx)
        .h(rems(1.625))
        .children(tabs.iter().map(|tab| {
            let (id, label) = match tab {
                Tab::Contents => ("binary-tab-contents", fl!("binary-contents")),
                Tab::Sample => ("binary-tab-sample", fl!("binary-sample")),
                Tab::Hex => ("binary-tab-hex", fl!("binary-hex")),
            };
            let (choice, tab) = (Rc::clone(&view.tab), *tab);
            crate::ui::style::segment(
                div()
                    .id(id)
                    .flex()
                    .items_center()
                    .on_click(move |_, window, _| {
                        choice.set(Some(tab));
                        window.refresh();
                    }),
                Some(tab) == current,
                cx,
            )
            .text_xs()
            .px_2()
            .child(label)
        }))
        .into_any_element()
}

/// An archive's added, removed and changed files.
fn contents(view: &BinaryView, cx: &App) -> AnyElement {
    let Some(Entries {
        lines,
        counts: (added, changed, removed),
    }) = &view.preview.entries
    else {
        return div().into_any_element();
    };
    if lines.is_empty() {
        return crate::ui::style::centered_text(fl!("binary-same-contents"), cx.theme());
    }
    let summary = fl!(
        "preview-change-counts",
        added = added,
        changed = changed,
        removed = removed
    );
    change_list(
        "binary-entries",
        lines,
        &view.entries_scroll,
        summary,
        None,
        cx,
    )
}

/// The font's letters, set in the font itself.
fn sample(view: &BinaryView, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let preview = &view.preview;
    let (Some(font), Some(bytes)) = (&preview.font, preview.new.as_ref().or(preview.old.as_ref()))
    else {
        return div().into_any_element();
    };
    // A font named like one of the window's own would replace it everywhere.
    let ours = [&theme.font_family, &theme.mono_font_family]
        .iter()
        .any(|family| family.as_ref().eq_ignore_ascii_case(&font.family));
    if ours {
        return crate::ui::style::centered_text(fl!("binary-font-in-use"), theme);
    }
    if view.font_added.get().is_none() {
        let added = cx
            .text_system()
            .add_fonts(vec![Cow::Owned(bytes.as_ref().clone())])
            .is_ok();
        view.font_added.set(Some(added));
    }
    if view.font_added.get() != Some(true) {
        return crate::ui::style::centered_text(fl!("binary-font-unreadable"), theme);
    }
    let family = SharedString::from(font.family.clone());
    let line = |size: f32, text: String| {
        div()
            .font_family(family.clone())
            .text_size(px(size))
            .line_height(px(size * 1.3))
            .child(text)
    };
    div()
        .id("font-sample")
        .size_full()
        .overflow_y_scroll()
        .child(
            v_flex()
                .p_6()
                .gap_4()
                .text_color(theme.foreground)
                .child(line(44., fl!("binary-font-pangram")))
                .child(line(26., "ABCDEFGHIJKLMNOPQRSTUVWXYZ".into()))
                .child(line(26., "abcdefghijklmnopqrstuvwxyz".into()))
                .child(line(26., "0123456789 ÇĞİÖŞÜ çğıöşü".into()))
                .child(line(
                    18.,
                    "! ? & @ # % ( ) [ ] { } < > / \\ * + = - _ , . ; : ' \"".into(),
                ))
                .child(line(14., fl!("binary-font-pangram"))),
        )
        .into_any_element()
}

/// The bytes of both versions side by side, the differing ones marked.
fn hex(view: &BinaryView, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let colors = TenonColors::get(cx);
    let preview = &view.preview;
    let (old, new) = (preview.old.clone(), preview.new.clone());
    let both = old.is_some() && new.is_some();
    let only_changed = view.only_changed();
    let changed_rows = Arc::clone(&preview.changed_rows);
    let count = if only_changed {
        changed_rows.len()
    } else {
        view.rows()
    };
    let mono = theme.mono_font_family.clone();
    let (muted, border) = (theme.muted_foreground, theme.border);
    let (old_mark, new_mark) = (colors.deleted.opacity(0.28), colors.added.opacity(0.28));
    let list = uniform_list("binary-hex", count, move |range, _, _| {
        range
            .filter_map(|index| {
                let row = if only_changed {
                    *changed_rows.get(index)?
                } else {
                    index
                };
                let start = row * ROW_BYTES;
                let slice = |side: &Option<Arc<Vec<u8>>>| -> Option<Vec<u8>> {
                    let bytes = side.as_ref()?;
                    (start < bytes.len())
                        .then(|| bytes[start..(start + ROW_BYTES).min(bytes.len())].to_vec())
                };
                let (before, after) = (slice(&old), slice(&new));
                let side = |bytes: &Option<Vec<u8>>, other: &Option<Vec<u8>>, mark: Hsla| {
                    let differs = |at: usize| {
                        both && bytes.as_ref().and_then(|b| b.get(at))
                            != other.as_ref().and_then(|b| b.get(at))
                    };
                    let hex = (0..ROW_BYTES).map(|at| {
                        let text = bytes
                            .as_ref()
                            .and_then(|b| b.get(at))
                            .map_or(String::new(), |byte| format!("{byte:02x}"));
                        div()
                            .w(rems(1.45))
                            .when(at == 8, |cell| cell.ml(rems(0.5)))
                            .when(differs(at) && !text.is_empty(), |cell| cell.bg(mark))
                            .child(text)
                    });
                    let ascii = (0..ROW_BYTES).map(|at| {
                        let text =
                            bytes
                                .as_ref()
                                .and_then(|b| b.get(at))
                                .map_or(String::new(), |byte| {
                                    if byte.is_ascii_graphic() || *byte == b' ' {
                                        (*byte as char).to_string()
                                    } else {
                                        "·".into()
                                    }
                                });
                        div()
                            .w(rems(0.6))
                            .when(differs(at) && !text.is_empty(), |cell| cell.bg(mark))
                            .child(text)
                    });
                    h_flex()
                        .gap_4()
                        .child(h_flex().children(hex))
                        .child(h_flex().text_color(muted).children(ascii))
                };
                Some(
                    h_flex()
                        .h(rems(1.5))
                        .px_4()
                        .gap_6()
                        .font_family(mono.clone())
                        .text_xs()
                        .child(
                            div()
                                .w(rems(5.))
                                .text_color(muted)
                                .child(format!("{start:08x}")),
                        )
                        .when(old.is_some(), |row| {
                            row.child(side(&before, &after, old_mark))
                        })
                        .when(both, |row| row.child(div().w(px(1.)).h_full().bg(border)))
                        .when(new.is_some(), |row| {
                            row.child(side(&after, &before, new_mark))
                        }),
                )
            })
            .collect()
    })
    .with_horizontal_sizing_behavior(gpui_kit::ListHorizontalSizingBehavior::Unconstrained)
    .track_scroll(&view.hex_scroll)
    .size_full();

    let differing = preview.changed_rows.len();
    let summary = if !both {
        String::new()
    } else if differing == 0 {
        fl!("binary-same-bytes")
    } else {
        fl!(
            "binary-differing-rows",
            count = differing,
            offset = format!("0x{:x}", preview.changed_rows[0] * ROW_BYTES)
        )
    };
    let switch = both.then(|| {
        let options = [
            (false, "binary-all-rows", fl!("preview-all-rows")),
            (true, "binary-changed-rows", fl!("preview-changed-rows")),
        ];
        crate::ui::style::segmented(cx)
            .h(rems(1.5))
            .children(options.into_iter().map(|(value, id, label)| {
                let choice = Rc::clone(&view.only_changed);
                crate::ui::style::segment(
                    div()
                        .id(id)
                        .flex()
                        .items_center()
                        .on_click(move |_, window, _| {
                            choice.set(Some(value));
                            window.refresh();
                        }),
                    value == only_changed,
                    cx,
                )
                .text_xs()
                .px_2()
                .child(label)
            }))
    });
    v_flex()
        .size_full()
        .min_h_0()
        .child(
            h_flex()
                .flex_none()
                .px_4()
                .py_1p5()
                .gap_2()
                .text_xs()
                .text_color(theme.muted_foreground)
                .border_b_1()
                .border_color(theme.border)
                .child(summary)
                .child(div().flex_1())
                .children(switch),
        )
        .child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(list)
                .child(Scrollbar::new(&view.hex_scroll)),
        )
        .into_any_element()
}

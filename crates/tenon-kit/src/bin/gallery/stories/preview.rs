//! Stories of `tenon_kit::preview`.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, AnyView, App, AppContext as _, Bounds, Context, Hsla, IntoElement,
    ParentElement as _, Render, Styled as _, Window, div, point, px, rems, size,
};
use tenon_kit::controls::{Segment, Segmented};
use tenon_kit::foundations::{Badge, Tone};
use tenon_kit::icons::Ph;
use tenon_kit::preview::hex::{self, ROW_BYTES};
use tenon_kit::preview::{
    Backdrop, ChangeKind, ChangeRow, CheckerBoard, CollapsedRow, CompareHandle, CompareMode,
    ComparePicture, CompareState, DataTreeRow, Delta, DiffLine, FactRow, HexRow, ImageCompare,
    LineTag, MarkdownBody, NotebookCell, NotebookCellHeader, OpacitySlider, OutputLabel, PaneLabel,
    PictureLabel, PixelGrid, PreviewCard, PreviewFrame, SummaryBar, Transition, ValueKind, ZoomBar,
    ZoomStep,
};

use super::{Story, specimen, stateless, variants};

pub(crate) fn stories() -> Vec<Story> {
    vec![
        Story {
            id: "preview.frame",
            section: "Preview",
            title: "Preview frame",
            build: |_, cx| stateless(frames, cx),
        },
        Story {
            id: "preview.checker-board",
            section: "Preview",
            title: "Checker board",
            build: |_, cx| stateless(checker_boards, cx),
        },
        Story {
            id: "preview.image-compare",
            section: "Preview",
            title: "Image compare",
            build: |_, cx| -> AnyView { cx.new(|_| CompareDemo::default()).into() },
        },
        Story {
            id: "preview.compare-controls",
            section: "Preview",
            title: "Handle, slider and zoom",
            build: |_, cx| -> AnyView { cx.new(|_| ControlsDemo::default()).into() },
        },
        Story {
            id: "preview.card",
            section: "Preview",
            title: "Preview card",
            build: |_, cx| stateless(cards, cx),
        },
        Story {
            id: "preview.binary",
            section: "Preview",
            title: "Binary file",
            build: |_, cx| -> AnyView { cx.new(|_| BinaryDemo::default()).into() },
        },
        Story {
            id: "preview.hex",
            section: "Preview",
            title: "Hex rows",
            build: |_, cx| stateless(hex_rows, cx),
        },
        Story {
            id: "preview.tree",
            section: "Preview",
            title: "Data tree and changes",
            build: |_, cx| stateless(trees, cx),
        },
        Story {
            id: "preview.notebook",
            section: "Preview",
            title: "Notebook cells",
            build: |_, cx| stateless(notebooks, cx),
        },
        Story {
            id: "preview.markdown",
            section: "Preview",
            title: "Markdown body",
            build: |_, cx| stateless(markdown, cx),
        },
    ]
}

/// A bordered box of fixed height, like a pane the preview fills.
fn pane(height: f32, content: impl IntoElement, cx: &App) -> AnyElement {
    let theme = cx.theme();
    div()
        .w_full()
        .h(rems(height))
        .border_1()
        .border_color(theme.border)
        .rounded(theme.radius_lg)
        .bg(theme.background)
        .overflow_hidden()
        .child(content)
        .into_any_element()
}

/// Like [`pane`], as tall as its content.
fn fitted(content: impl IntoElement, cx: &App) -> AnyElement {
    let theme = cx.theme();
    div()
        .w_full()
        .border_1()
        .border_color(theme.border)
        .rounded(theme.radius_lg)
        .bg(theme.background)
        .overflow_hidden()
        .child(content)
        .into_any_element()
}

fn nothing(_: &gpui_kit::ClickEvent, _: &mut Window, _: &mut App) {}

fn frames(_: &mut Window, cx: &mut App) -> AnyElement {
    let switch = || {
        [
            Segment::new("Changes"),
            Segment::new("Preview"),
            Segment::new("Before and after"),
        ]
    };
    let full = PreviewFrame::new("frame-full")
        .modes(switch())
        .mode(1)
        .meta(Badge::new("JSON").tone(Tone::Accent).small())
        .meta("3 added, 1 changed")
        .action(ZoomBar::new("frame-zoom", Some(1.5)))
        .body(
            div()
                .p_4()
                .text_sm()
                .child("The preview's body fills the rest."),
        );
    let plain = PreviewFrame::new("frame-plain")
        .modes(switch())
        .mode(0)
        .body(div().p_4().text_sm().child("Only a mode switch."));
    let bare =
        PreviewFrame::new("frame-bare").body(div().p_4().text_sm().child("No header at all."));
    let bar = v_flex()
        .w_full()
        .child(
            SummaryBar::new("2 added, 1 changed, 0 removed")
                .note("Only the first 500 changes are shown")
                .trailing(
                    Segmented::new(
                        "frame-rows",
                        [Segment::new("All rows"), Segment::new("Changed rows")],
                    )
                    .small()
                    .selected(0),
                ),
        )
        .child(PaneLabel::new("Before"));
    v_flex()
        .w_full()
        .child(specimen(
            "Frame",
            "A header with the mode switch, meta and actions over the body. The app owns the mode.",
            v_flex()
                .w_full()
                .gap_3()
                .child(pane(9., full, cx))
                .child(pane(6., plain, cx))
                .child(pane(4., bare, cx)),
        ))
        .child(specimen(
            "Summary bar and pane label",
            "The line over a list of rows, with a note and controls, and the heading over one side of a before/after pair.",
            pane(7., bar, cx),
        ))
        .into_any_element()
}

fn checker_boards(_: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme();
    let tile = |size: f32, backdrop: Backdrop, content: AnyElement| {
        div()
            .relative()
            .w(rems(size))
            .h(rems(size / 1.5))
            .child(CheckerBoard::new().backdrop(backdrop))
            .child(content)
    };
    let shape = div()
        .absolute()
        .left(rems(1.))
        .top(rems(1.))
        .size(rems(4.))
        .rounded_full()
        .bg(theme.primary.opacity(0.6))
        .into_any_element();
    let grid_box = div()
        .relative()
        .w(rems(12.))
        .h(rems(8.))
        .child(CheckerBoard::new().backdrop(Backdrop::SolidDark))
        .child(PixelGrid::new(8.));
    v_flex()
        .w_full()
        .child(specimen(
            "Backdrops",
            "Behind pictures that may be transparent; switches between theme checker, light checker and solid surfaces.",
            variants()
                .variant("Checker", tile(10., Backdrop::Checker, div().into_any_element()))
                .variant("Light checker", tile(10., Backdrop::CheckerLight, div().into_any_element()))
                .variant("Solid dark", tile(10., Backdrop::SolidDark, shape))
                .variant("Solid light", tile(10., Backdrop::SolidLight, div().into_any_element()))
                .variant("Neutral gray", tile(10., Backdrop::SolidNeutral, div().into_any_element())),
        ))
        .child(specimen(
            "Pixel grid",
            "Crisp 1px grid painted over magnified pixel art (400% and above).",
            variants().variant("8× pixel grid", grid_box),
        ))
        .into_any_element()
}

/// A stand-in for a picture: a colored box with a shape on it, partly see-through.
fn fake_picture(color: Hsla, square: bool, width: f32, height: f32) -> AnyElement {
    let shape = div()
        .absolute()
        .left(px(width * 0.2))
        .top(px(height * 0.2))
        .size(px(height * 0.5))
        .bg(color.opacity(0.9));
    let shape = if square { shape } else { shape.rounded_full() };
    div()
        .size_full()
        .bg(color.opacity(0.35))
        .child(shape)
        .into_any_element()
}

#[derive(Default)]
struct CompareDemo {
    mode: usize,
    state: CompareState,
    zoom: Option<f32>,
}

impl Render for CompareDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let entity = cx.entity();
        let mode = CompareMode::from_index(self.mode);
        let scale = self.zoom.unwrap_or(1.);
        let (width, height) = (px(220. * scale), px(140. * scale));
        let label = |title: &'static str, changed: bool| {
            let label = PictureLabel::new(title).detail("220 × 140");
            if changed {
                label.changed_detail("4.2 KB")
            } else {
                label.detail("3.9 KB")
            }
        };
        let before = ComparePicture::new(
            fake_picture(theme.primary, false, 220. * scale, 140. * scale),
            width,
            height,
        )
        .label(label("Before", false));
        let after = ComparePicture::new(
            fake_picture(theme.success, true, 220. * scale, 140. * scale),
            width,
            height,
        )
        .label(label("After", true));
        let difference = ComparePicture::new(
            fake_picture(theme.danger, true, 220. * scale, 140. * scale),
            width,
            height,
        );
        let (before, after) = if mode == CompareMode::Difference {
            (Some(before), Some(difference))
        } else {
            (Some(before), Some(after))
        };
        let compare = ImageCompare::new("demo-compare", mode, before, after)
            .state(self.state)
            .handle_label("Swipe position")
            .mark(Bounds::new(
                point(px(40. * scale), px(30. * scale)),
                size(px(90. * scale), px(60. * scale)),
            ))
            .on_split({
                let entity = entity.clone();
                move |split, _, cx| {
                    entity.update(cx, |this, cx| {
                        this.state = this.state.split(split);
                        cx.notify();
                    });
                }
            });
        let modes = [
            Segment::new("Side by side"),
            Segment::new("Swipe"),
            Segment::new("Onion skin"),
            Segment::new("Difference"),
        ];
        let mut frame = PreviewFrame::new("demo-frame")
            .modes(modes)
            .mode(self.mode)
            .on_change({
                let entity = entity.clone();
                move |index, _, cx| {
                    entity.update(cx, |this, cx| {
                        this.mode = index;
                        cx.notify();
                    });
                }
            })
            .meta(Badge::new("PNG").small())
            .meta("220 × 140");
        if mode == CompareMode::Onion {
            frame = frame.action(
                OpacitySlider::new(
                    "demo-opacity",
                    "Opacity of the new version",
                    self.state.opacity,
                )
                .ends("Before", "After")
                .on_change({
                    let entity = entity.clone();
                    move |value, _, cx| {
                        entity.update(cx, |this, cx| {
                            this.state = this.state.opacity(value);
                            cx.notify();
                        });
                    }
                }),
            );
        }
        frame = frame.action(
            ZoomBar::new("demo-zoom", self.zoom).on_change(move |step, _, cx| {
                entity.update(cx, |this, cx| {
                    let current = this.zoom.unwrap_or(1.);
                    this.zoom = match step {
                        ZoomStep::Out => Some((current / 1.25).max(0.25)),
                        ZoomStep::In => Some((current * 1.25).min(4.)),
                        ZoomStep::Toggle if this.zoom.is_none() => Some(1.),
                        ZoomStep::Toggle => None,
                    };
                    cx.notify();
                });
            }),
        );
        let frame = frame.body(compare);
        let one = ImageCompare::new(
            "demo-added",
            CompareMode::Swipe,
            None,
            Some(
                ComparePicture::new(
                    fake_picture(theme.success, false, 220., 140.),
                    px(220.),
                    px(140.),
                )
                .label(PictureLabel::new("Added").detail("220 × 140")),
            ),
        );
        v_flex()
            .w_full()
            .child(specimen(
                "Modes",
                "Side by side, swipe (drag across the pictures), onion skin (slider in the header), difference with a frame around the changed area. Zoom with the bar; the state lives in this story, as it does in the app.",
                pane(24., frame, cx),
            ))
            .child(specimen(
                "One version only",
                "An added or deleted file shows its one picture whatever the mode.",
                pane(14., one, cx),
            ))
    }
}

#[derive(Default)]
struct ControlsDemo {
    split: Option<f32>,
    opacity: Option<f32>,
    zoom: Option<f32>,
}

impl Render for ControlsDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let opacity = self.opacity.unwrap_or(0.5);
        let slider = OpacitySlider::new("controls-opacity", "Opacity", opacity)
            .ends("Before", "After")
            .on_change({
                let entity = entity.clone();
                move |value, _, cx| {
                    entity.update(cx, |this, cx| {
                        this.opacity = Some(value);
                        cx.notify();
                    });
                }
            });
        let handle_box = div()
            .relative()
            .w(rems(14.))
            .h(rems(6.))
            .child(CheckerBoard::new())
            .child(CompareHandle::new(
                "controls-handle",
                "Swipe position",
                self.split.unwrap_or(0.5),
            ));
        let zoom = ZoomBar::new("controls-zoom", self.zoom).on_change(move |step, _, cx| {
            entity.update(cx, |this, cx| {
                this.zoom = match step {
                    ZoomStep::Out => Some(0.5),
                    ZoomStep::In => Some(2.),
                    ZoomStep::Toggle if this.zoom.is_none() => Some(1.),
                    ZoomStep::Toggle => None,
                };
                cx.notify();
            });
        });
        v_flex()
            .w_full()
            .child(specimen(
                "Swipe handle",
                "Drawn across its relatively positioned parent at a place from 0 to 1. Image compare makes the pictures draggable.",
                variants()
                    .variant("At the middle", handle_box)
                    .variant(
                        "At a quarter",
                        div()
                            .relative()
                            .w(rems(14.))
                            .h(rems(6.))
                            .child(CompareHandle::new("controls-handle-q", "Swipe position", 0.25)),
                    ),
            ))
            .child(specimen(
                "Opacity slider",
                "Drag anywhere on it; the app keeps the value.",
                variants()
                    .variant("Default", slider)
                    .variant(
                        "Disabled",
                        OpacitySlider::new("controls-opacity-off", "Opacity", 0.8)
                            .ends("Before", "After")
                            .disabled(true),
                    ),
            ))
            .child(specimen(
                "Zoom bar",
                "Fit while the zoom is none, the percentage otherwise.",
                variants()
                    .variant("Live", zoom)
                    .variant("Fit", ZoomBar::new("controls-zoom-fit", None))
                    .variant("200%", ZoomBar::new("controls-zoom-200", Some(2.)))
                    .variant(
                        "Disabled",
                        ZoomBar::new("controls-zoom-off", Some(1.)).disabled(true),
                    ),
            ))
    }
}

fn cards(_: &mut Window, cx: &mut App) -> AnyElement {
    let pdf = PreviewCard::new("card-pdf", "PDF document")
        .icon(Ph::FileText)
        .summary(
            Transition::new(Some("1.2 MB".into()), Some("1.4 MB".into()))
                .delta("+0.2 MB (+16%)", Delta::Up),
        )
        .row(FactRow::new("Pages").value(Transition::new(Some("12".into()), Some("14".into()))))
        .row(FactRow::new("Title").value(Transition::value("Quarterly report")))
        .row(FactRow::new("PDF version").value(Transition::value("1.7")));
    let media = PreviewCard::new("card-media", "Video")
        .icon(Ph::Play)
        .tone(Tone::Accent)
        .summary(
            Transition::new(Some("48 MB".into()), Some("31 MB".into()))
                .delta("−17 MB (−35%)", Delta::Down),
        )
        .rows([
            FactRow::new("Format").value(Transition::value("MP4")),
            FactRow::new("Duration")
                .value(Transition::new(Some("2:31".into()), Some("2:12".into()))),
            FactRow::new("Resolution").value(Transition::value("1920 × 1080")),
            FactRow::new("Bit rate").value(Transition::new(
                Some("2540 kbps".into()),
                Some("1880 kbps".into()),
            )),
        ]);
    let git = PreviewCard::new("card-git", "Git facts")
        .icon(Ph::GitDiff)
        .row(
            FactRow::new("Mode")
                .value(Transition::new(Some("100644".into()), Some("100755".into())).mono(true))
                .badge(Badge::new("Now executable").tone(Tone::Warning).small()),
        )
        .row(
            FactRow::new("Symbolic link")
                .value(Transition::new(Some("../a".into()), Some("../b".into())).mono(true)),
        )
        .row(
            FactRow::new("Git LFS").value(
                h_flex()
                    .gap_2()
                    .child(Transition::value("12.4 MB"))
                    .child(Transition::value("sha256:4d7a214614ab…").mono(true)),
            ),
        )
        .row(
            FactRow::new("Submodule")
                .value(
                    Transition::new(Some("a1b2c3d4e5".into()), Some("f6a7b8c9d0".into()))
                        .mono(true),
                )
                .badge(Badge::new("Has local changes").tone(Tone::Warning).small()),
        );
    let minimal =
        PreviewCard::new("card-minimal", "Unknown file type").summary(Transition::value("4.0 KB"));
    v_flex()
        .w_full()
        .child(specimen(
            "Binary, media and git facts",
            "A tile, a title, the sizes beside it and one row per fact; changed values read `before → after`.",
            v_flex()
                .w_full()
                .gap_3()
                .child(fitted(pdf.bordered(false), cx))
                .child(fitted(media.bordered(false), cx))
                .child(fitted(git.bordered(false), cx))
                .child(fitted(minimal.bordered(false), cx)),
        ))
        .into_any_element()
}

#[derive(Default)]
struct BinaryDemo {
    tab: usize,
    changed_only: usize,
}

fn sample_bytes() -> (Vec<u8>, Vec<u8>) {
    let old: Vec<u8> = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR the quick brown fox jumps over the lazy dog 0123456789"
        .iter()
        .cycle()
        .take(ROW_BYTES * 6)
        .copied()
        .collect();
    let mut new = old.clone();
    new[20] = b'X';
    new[21] = b'Y';
    new[70] = 0;
    new.extend_from_slice(b"appended bytes");
    (old, new)
}

impl Render for BinaryDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let (old, new) = sample_bytes();
        let changed = hex::changed_rows(&old, &new);
        let rows: Vec<usize> = if self.changed_only == 1 {
            changed.clone()
        } else {
            (0..hex::row_count(old.len().max(new.len()))).collect()
        };
        let hex_rows = rows.into_iter().map(|row| {
            HexRow::compare(
                ("binary-hex", row),
                row * ROW_BYTES,
                Some(hex::row_bytes(&old, row)),
                Some(hex::row_bytes(&new, row)),
            )
        });
        let summary = format!(
            "{} rows differ, the first at {}",
            changed.len(),
            hex::offset_label(changed.first().copied().unwrap_or(0))
        );
        let rows_switch = Segmented::new(
            "binary-rows",
            [Segment::new("All rows"), Segment::new("Changed rows")],
        )
        .small()
        .selected(self.changed_only)
        .on_change({
            let entity = entity.clone();
            move |index, _, cx| {
                entity.update(cx, |this, cx| {
                    this.changed_only = index;
                    cx.notify();
                });
            }
        });
        let tabs = Segmented::new(
            "binary-tabs",
            [Segment::new("Contents"), Segment::new("Hex")],
        )
        .small()
        .selected(self.tab)
        .on_change(move |index, _, cx| {
            entity.update(cx, |this, cx| {
                this.tab = index;
                cx.notify();
            });
        });
        let card = PreviewCard::new("binary-card", "Image data")
            .icon(Ph::Package)
            .summary(
                Transition::new(Some("96 B".into()), Some("110 B".into()))
                    .delta("+14 B (+15%)", Delta::Up),
            )
            .row(FactRow::new("Format").value(Transition::value("PNG")));
        let body = if self.tab == 1 {
            v_flex()
                .size_full()
                .child(SummaryBar::new(summary).trailing(rows_switch))
                .child(
                    v_flex()
                        .flex_1()
                        .min_h_0()
                        .overflow_hidden()
                        .children(hex_rows),
                )
                .into_any_element()
        } else {
            v_flex()
                .size_full()
                .child(SummaryBar::new("1 added, 2 changed, 0 removed"))
                .child(
                    ChangeRow::new("binary-entry-1", ChangeKind::Added)
                        .label("assets/logo.svg")
                        .new_value("2.1 KB"),
                )
                .child(
                    ChangeRow::new("binary-entry-2", ChangeKind::Changed)
                        .label("assets/app.js")
                        .old("40.2 KB")
                        .new_value("41.0 KB"),
                )
                .into_any_element()
        };
        v_flex().w_full().child(specimen(
            "Binary file",
            "The card over tabs: archive contents as change rows, or the bytes of both versions with the differing ones marked.",
            pane(
                20.,
                v_flex()
                    .size_full()
                    .child(card)
                    .child(h_flex().flex_none().px_4().py_1().child(tabs))
                    .child(v_flex().flex_1().min_h_0().child(body)),
                cx,
            ),
        ))
    }
}

fn hex_rows(_: &mut Window, cx: &mut App) -> AnyElement {
    let (old, new) = sample_bytes();
    let single = (0..3).map(|row| {
        HexRow::new(
            ("hex-single", row),
            row * ROW_BYTES,
            hex::row_bytes(&old, row),
        )
    });
    let both = (0..6).map(|row| {
        HexRow::compare(
            ("hex-both", row),
            row * ROW_BYTES,
            Some(hex::row_bytes(&old, row)),
            Some(hex::row_bytes(&new, row)),
        )
    });
    let added = (0..2).map(|row| {
        HexRow::compare(
            ("hex-added", row),
            row * ROW_BYTES,
            None,
            Some(hex::row_bytes(&new, row)),
        )
    });
    v_flex()
        .w_full()
        .child(specimen(
            "One version",
            "Offset, bytes in two groups of eight, and the ASCII column.",
            pane(6., v_flex().children(single), cx),
        ))
        .child(specimen(
            "Both versions",
            "The bytes that differ are marked in the deleted and added colors; the last rows exist only in the new version. Two versions are wider than a narrow pane: the app lets the list scroll sideways.",
            pane(14., v_flex().children(both), cx),
        ))
        .child(specimen(
            "An added file",
            "A side that is missing is left out.",
            pane(4., v_flex().children(added), cx),
        ))
        .into_any_element()
}

fn trees(_: &mut Window, cx: &mut App) -> AnyElement {
    let tree = v_flex()
        .w_full()
        .child(
            DataTreeRow::new("tree-root", ValueKind::Object)
                .value("{4}")
                .expanded(true)
                .on_toggle(nothing),
        )
        .child(
            DataTreeRow::new("tree-name", ValueKind::String)
                .depth(1)
                .key("name")
                .type_label("string")
                .value("\"tenon\""),
        )
        .child(
            DataTreeRow::new("tree-version", ValueKind::Number)
                .depth(1)
                .key("version")
                .type_label("number")
                .value("14"),
        )
        .child(
            DataTreeRow::new("tree-private", ValueKind::Bool)
                .depth(1)
                .key("private")
                .type_label("bool")
                .value("true")
                .selected(true),
        )
        .child(
            DataTreeRow::new("tree-license", ValueKind::Null)
                .depth(1)
                .key("license")
                .type_label("null")
                .value("null"),
        )
        .child(
            DataTreeRow::new("tree-deps", ValueKind::Object)
                .depth(1)
                .key("dependencies")
                .type_label("object")
                .value("{12}")
                .expanded(true)
                .on_toggle(nothing),
        )
        .child(
            DataTreeRow::new("tree-dep", ValueKind::String)
                .depth(2)
                .key("serde")
                .type_label("string")
                .value("\"1.0\""),
        )
        .child(
            DataTreeRow::new("tree-files", ValueKind::Array)
                .depth(1)
                .key("files")
                .type_label("array")
                .value("[3]")
                .on_toggle(nothing),
        );
    let changes = v_flex()
        .w_full()
        .child(
            SummaryBar::new("2 added, 3 changed, 1 removed")
                .note("Only the first 500 changes are shown"),
        )
        .child(
            ChangeRow::new("change-added", ChangeKind::Added)
                .label("scripts.test")
                .new_value("\"cargo test\""),
        )
        .child(
            ChangeRow::new("change-removed", ChangeKind::Removed)
                .label("scripts.legacy")
                .old("\"make\""),
        )
        .child(
            ChangeRow::new("change-changed", ChangeKind::Changed)
                .label("version")
                .old("\"0.14.1\"")
                .new_value("\"0.14.2\""),
        )
        .child(
            ChangeRow::new("change-root", ChangeKind::Changed)
                .old("{…}")
                .new_value("{…}"),
        )
        .child(
            ChangeRow::new("change-up", ChangeKind::Upgraded)
                .label("serde")
                .old("1.0.200")
                .new_value("1.0.210")
                .badge(Badge::new("Direct").tone(Tone::Accent).small()),
        )
        .child(
            ChangeRow::new("change-major", ChangeKind::Upgraded)
                .label("gix")
                .old("0.66.0")
                .new_value("1.0.0")
                .badge(Badge::new("Major").tone(Tone::Warning).small()),
        )
        .child(
            ChangeRow::new("change-down", ChangeKind::Downgraded)
                .label("tracing")
                .old("0.1.41")
                .new_value("0.1.40"),
        )
        .child(
            ChangeRow::new("change-long", ChangeKind::Changed)
                .label("jobs.build.steps[4].run")
                .old(format!("\"{}\"", "cargo build --release && ".repeat(6)))
                .new_value(format!("\"{}\"", "cargo build --locked && ".repeat(6))),
        )
        .child(
            ChangeRow::new("change-long-new", ChangeKind::Changed)
                .label("jobs.build.steps[5].run")
                .old("\"make\"")
                .new_value(format!("\"{}\"", "cargo build --locked && ".repeat(6))),
        );
    v_flex()
        .w_full()
        .child(specimen(
            "Data tree rows",
            "One row per key: disclosure for containers, indentation by depth, type badge and a value colored by its kind.",
            pane(14., tree, cx),
        ))
        .child(specimen(
            "Change rows",
            "A change in a data file, lockfile or archive: the mark says what happened, old values are struck out, new ones follow an arrow. Long values are cut short on one line.",
            pane(18.5, changes, cx),
        ))
        .into_any_element()
}

fn notebooks(_: &mut Window, cx: &mut App) -> AnyElement {
    let cell = NotebookCell::new(
        "nb-cell",
        NotebookCellHeader::new("Code cell 3")
            .badge(Badge::new("Edited").tone(Tone::Warning).small())
            .was("was 2")
            .execution("[3] → [4]"),
    )
    .source([
        DiffLine::new(LineTag::Same, "import pandas as pd"),
        DiffLine::new(LineTag::Removed, "frame = pd.read_csv(\"old.csv\")"),
        DiffLine::new(LineTag::Added, "frame = pd.read_csv(\"data.csv\")"),
        DiffLine::new(LineTag::Same, "frame.head()"),
    ])
    .output(
        "Output",
        [
            DiffLine::new(LineTag::Removed, "   a  b"),
            DiffLine::new(LineTag::Added, "   a  b  c"),
            DiffLine::new(LineTag::Same, "image/png output").muted(true),
            DiffLine::new(LineTag::Same, "ValueError: bad input").error(true),
        ],
    );
    let added = NotebookCell::new(
        "nb-added",
        NotebookCellHeader::new("Markdown cell 4")
            .badge(Badge::new("Added").tone(Tone::Success).small()),
    )
    .source([DiffLine::new(LineTag::Added, "# Results")]);
    let flat = v_flex()
        .w_full()
        .child(NotebookCellHeader::new("Code cell 1"))
        .child(DiffLine::new(LineTag::Same, "x = 1"))
        .child(OutputLabel::new("Output"))
        .child(DiffLine::new(LineTag::Same, "1"))
        .child(CollapsedRow::new("12 unchanged cells"));
    v_flex()
        .w_full()
        .child(specimen(
            "Cells",
            "A cell's header, source and outputs; the diff lines carry a sign column.",
            pane(19., v_flex().child(cell).child(added), cx),
        ))
        .child(specimen(
            "Flat rows",
            "The same parts as single rows of a virtualized list, with the row standing for hidden cells.",
            pane(9., flat, cx),
        ))
        .into_any_element()
}

fn markdown(_: &mut Window, cx: &mut App) -> AnyElement {
    let text = "# Heading\n\nA paragraph with `code`, **bold** text and a list:\n\n- one\n- two\n\n```\nfn main() {}\n```\n";
    specimen(
        "Markdown body",
        "gpui-kit's renderer with the preview's padding and selectable text; the app adds picture lookup and HTML blocks through `configure`.",
        pane(18., MarkdownBody::new("markdown-demo", text).scrollable(true), cx),
    )
    .into_any_element()
}

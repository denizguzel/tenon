//! Stories of `tenon_kit::list`.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, AnyView, App, AppContext as _, Context, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div, px, rems,
};
use tenon_kit::controls::{IconButton, Link};
use tenon_kit::foundations::{Badge, FileStatus, StatusLetter, Tone};
use tenon_kit::icons::Ph;
use tenon_kit::list::{
    ChoiceList, ChoiceRow, EditRow, FileLine, FileMark, FoldEdge, FoldSection, HoverSlot,
    KeyValueRow, ListRow, PaneBar, PathRow, PathTruncation, Place, RadioCards, RowSize,
};
use tenon_kit::setting::{GroupRow, SettingsGroup};
use tenon_kit::theme::TenonColors;

use super::{Story, specimen, stateless, variants};

pub(crate) fn stories() -> Vec<Story> {
    vec![
        Story {
            id: "list.row",
            section: "Lists",
            title: "List row and pane bar",
            build: |_, cx| stateless(rows, cx),
        },
        Story {
            id: "list.choice",
            section: "Lists",
            title: "Choice rows and cards",
            build: |_, cx| -> AnyView { cx.new(|_| Choices::default()).into() },
        },
        Story {
            id: "list.path",
            section: "Lists",
            title: "Path rows",
            build: |_, cx| -> AnyView { cx.new(|_| Paths::new()).into() },
        },
        Story {
            id: "list.key-value",
            section: "Lists",
            title: "Key/value rows",
            build: |_, cx| stateless(key_values, cx),
        },
        Story {
            id: "list.edit-row",
            section: "Lists",
            title: "Edit row",
            build: |_, cx| stateless(edit_rows, cx),
        },
        Story {
            id: "list.fold-section",
            section: "Lists",
            title: "Fold sections",
            build: |_, cx| -> AnyView { cx.new(|_| Folds::new()).into() },
        },
        Story {
            id: "list.file-line",
            section: "Lists",
            title: "File lines",
            build: |_, cx| stateless(file_lines, cx),
        },
    ]
}

/// A fixed-width frame, so truncation shows.
fn framed(width: f32, content: impl gpui_kit::IntoElement, cx: &App) -> impl gpui_kit::IntoElement {
    div()
        .w(px(width))
        .border_1()
        .border_color(cx.theme().border)
        .rounded(cx.theme().radius)
        .overflow_hidden()
        .child(content)
}

fn rows(_: &mut Window, cx: &mut App) -> AnyElement {
    let colors = TenonColors::get(cx);
    let states = variants()
        .columns(2)
        .variant(
            "Normal (hover to see it)",
            ListRow::new("row-normal")
                .label("src/main.rs")
                .icon(Ph::File),
        )
        .variant(
            "Selected, list focused",
            ListRow::new("row-focused")
                .label("src/main.rs")
                .icon(Ph::File)
                .selected(true),
        )
        .variant(
            "Selected, list not focused",
            ListRow::new("row-unfocused")
                .label("src/main.rs")
                .icon(Ph::File)
                .selected(true)
                .focused(false),
        )
        .variant(
            "Trailing badge and hover action",
            ListRow::new("row-action")
                .label("crates/tenon/src/ui/changes.rs")
                .icon_colored(Ph::File, colors.modified)
                .trailing(
                    StatusLetter::new(FileStatus::Modified)
                        .id("row-status")
                        .tooltip("Modified"),
                )
                .hover_action(IconButton::new("row-stage", Ph::Plus, "Stage")),
        )
        .variant(
            "Selected keeps the action visible",
            ListRow::new("row-action-selected")
                .label("crates/tenon/src/ui/changes.rs")
                .icon_colored(Ph::File, colors.added)
                .selected(true)
                .hover_action(IconButton::new("row-stage-selected", Ph::Plus, "Stage")),
        )
        .variant(
            "Medium size (h_7)",
            ListRow::new("row-regular")
                .label("History row")
                .size(RowSize::Medium)
                .icon(Ph::File),
        )
        .variant(
            "Long label",
            framed(
                260.,
                ListRow::new("row-long")
                    .label("a/very/long/path/that/does/not/fit/in/the/row/file.rs")
                    .icon(Ph::File)
                    .trailing(StatusLetter::new(FileStatus::Modified)),
                cx,
            ),
        );

    let tree = v_flex()
        .w(px(280.))
        .child(ListRow::new("tree-0").label("crates").icon(Ph::FolderOpen))
        .child(
            ListRow::new("tree-1")
                .label("tenon-kit")
                .icon(Ph::FolderOpen)
                .level(1),
        )
        .child(
            ListRow::new("tree-2")
                .label("lib.rs")
                .icon(Ph::File)
                .level(2)
                .selected(true),
        )
        .child(
            ListRow::new("tree-3")
                .label("theme.rs")
                .icon(Ph::File)
                .level(2),
        )
        .child(ListRow::new("tree-4").label("docs").icon(Ph::Folder));

    let many = (0..80usize).fold(v_flex().w_full(), |list, ix| {
        list.child(
            ListRow::new(("many", ix))
                .label(format!("src/module_{ix}/file_{ix}.rs"))
                .icon(Ph::File)
                .selected(ix == 3)
                .trailing(StatusLetter::new(FileStatus::Modified)),
        )
    });

    let bar = v_flex()
        .w(px(320.))
        .child(PaneBar::new().title("Unstaged (12)").child(IconButton::new(
            "bar-stage-all",
            Ph::Plus,
            "Stage all",
        )))
        .child(PaneBar::new().title("No actions"))
        .child(
            PaneBar::new()
                .leading(IconButton::new("bar-filter", Ph::Funnel, "Filter"))
                .title("A pane title that is much too long for the bar it sits in, with actions")
                .child(IconButton::new("bar-more", Ph::DotsThree, "More")),
        );

    let slot_group: SharedString = "story-slot".into();
    let slots = h_flex()
        .id("story-slot")
        .group(slot_group.clone())
        .gap_2()
        .child(div().text_sm().child("Hover this line"))
        .child(HoverSlot::new(slot_group).child(IconButton::new("slot-close", Ph::X, "Dismiss")));

    v_flex()
        .w_full()
        .child(specimen(
            "States",
            "h_6, text_sm. Selected is list_active when the list has focus, sidebar_accent when \
             not; unselected rows take list_hover.",
            states,
        ))
        .child(specimen(
            "Tree indentation",
            "level() indents one step per level.",
            tree,
        ))
        .child(specimen(
            "Pane bar",
            "h_7 (tokens::height::PANE_HEADER) with a hairline below; the title takes the free width.",
            framed(320., bar, cx),
        ))
        .child(specimen(
            "Hover slot",
            "Space for a button that appears while the group is hovered.",
            slots,
        ))
        .child(specimen(
            "Many rows",
            "80 rows in a scrolling pane (a plain scroll, not a virtualized list).",
            div()
                .id("story-many")
                .w(px(360.))
                .h(px(220.))
                .overflow_y_scroll()
                .border_1()
                .border_color(cx.theme().border)
                .child(many),
        ))
        .into_any_element()
}

#[derive(Default)]
struct Choices {
    provider: usize,
    in_card: usize,
    cards: usize,
}

impl Render for Choices {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let found = || Badge::new("Found").tone(Tone::Success);
        let entity = cx.entity();
        let providers = ChoiceList::new("story-providers")
            .selected(Some(self.provider))
            .on_change({
                let entity = entity.clone();
                move |ix, _, cx| {
                    entity.update(cx, |this, cx| {
                        this.provider = ix;
                        cx.notify();
                    })
                }
            })
            .row(
                ChoiceRow::new("Claude Code")
                    .description("Your own sign-in, version 2.1.347")
                    .trailing(found()),
            )
            .row(
                ChoiceRow::new("Claude API key")
                    .description("Your own key from the Claude Console, billed per request"),
            )
            .row(
                ChoiceRow::new("OpenAI-compatible or local server")
                    .description("OpenAI, OpenRouter, or Ollama on this computer"),
            )
            .row(
                ChoiceRow::new("Gemini CLI")
                    .description("Not found on this computer")
                    .disabled(true),
            );
        let in_card = ChoiceList::new("story-providers-card")
            .selected(self.in_card)
            .divided(true)
            .on_change({
                let entity = entity.clone();
                move |ix, _, cx| {
                    entity.update(cx, |this, cx| {
                        this.in_card = ix;
                        cx.notify();
                    })
                }
            })
            .row(
                ChoiceRow::new("Claude Code")
                    .description("Your own sign-in, version 2.1.347")
                    .trailing(found()),
            )
            .row(
                ChoiceRow::new("Claude API key")
                    .description("Your own key from the Claude Console, billed per request"),
            )
            .row(
                ChoiceRow::new("Gemini CLI")
                    .description("Not found on this computer")
                    .disabled(true),
            );
        let card = SettingsGroup::new()
            .title("Provider")
            .row(GroupRow::bare(in_card))
            .footer(
                h_flex()
                    .gap_1()
                    .child("Tenon looks for the tools on your PATH.")
                    .child(Link::new("story-look-again", "Look again").on_click(|_, _, _| {})),
            );
        let cards = RadioCards::new("story-cards")
            .selected(Some(self.cards))
            .on_change(move |ix, _, cx| {
                entity.update(cx, |this, cx| {
                    this.cards = ix;
                    cx.notify();
                })
            })
            .card(
                "List",
                "One commit per line, newest first, with the graph beside it.",
            )
            .card("Compact", "Denser lines without the author column.")
            .card(
                "Detailed",
                "Subject, body and changed files under every commit, which is a lot of text \
                 for a two-line hint and gets cut.",
            );
        v_flex()
            .w_full()
            .child(specimen(
                "Choice list",
                "One selected index; click a row. The last row is disabled.",
                div().w(px(460.)).child(providers),
            ))
            .child(specimen(
                "In a settings card",
                "A divided list fills the card edge to edge (a bare group row); the footer holds a sentence and a Link.",
                div().w(px(520.)).child(card),
            ))
            .child(specimen(
                "Radio cards",
                "Three cards side by side; the hint is cut after two lines.",
                div().w(px(560.)).child(cards),
            ))
            .child(specimen(
                "Two cards, narrow",
                "Titles and hints cut instead of growing the row.",
                div().w(px(300.)).child(
                    RadioCards::new("story-cards-two")
                        .selected(Some(0))
                        .card("Windows", "Repositories on this computer's disk.")
                        .card("Ubuntu", "Repositories inside WSL, watched by the agent."),
                ),
            ))
    }
}

struct Paths {
    paths: Vec<(&'static str, Option<(Ph, &'static str)>)>,
}

impl Paths {
    fn new() -> Self {
        Self {
            paths: vec![
                (
                    r"C:\Users\me\source\repos",
                    Some((Ph::WindowsLogo, "Windows")),
                ),
                ("/home/me/projects/tenon", Some((Ph::FaLinux, "Ubuntu"))),
                (
                    r"\\wsl.localhost\Ubuntu\home\me\a\very\deeply\nested\folder\of\repositories\project-name",
                    Some((Ph::FaLinux, "Ubuntu-24.04")),
                ),
                ("/srv/no-place", None),
            ],
        }
    }
}

impl Render for Paths {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let border = cx.theme().border;
        let rows = self.paths.iter().enumerate().map(|(ix, (path, place))| {
            let entity = entity.clone();
            let row = PathRow::new(("story-path", ix), *path)
                .border_top(ix > 0)
                .on_remove("Remove folder", move |_, _, cx| {
                    entity.update(cx, |this, cx| {
                        if ix < this.paths.len() {
                            this.paths.remove(ix);
                        }
                        cx.notify();
                    })
                });
            match place {
                Some((logo, name)) => row.place(Place::new(*logo, *name)),
                None => row,
            }
        });
        let list = v_flex().border_y_1().border_color(border).children(rows);
        let end = PathRow::new(
            "story-path-end",
            "/home/me/projects/a/very/long/path/that/is/cut/at/its/end",
        )
        .truncation(PathTruncation::End)
        .place(Place::new(Ph::FaLinux, "Ubuntu"))
        .on_remove("Remove folder", |_, _, _| {});
        v_flex()
            .w_full()
            .child(specimen(
                "Folders",
                "Remove a row with its x. The path is cut in the middle so the last folder stays; \
                 narrow the window to see it.",
                div().w(px(520.)).child(list),
            ))
            .child(specimen(
                "Narrow",
                "A 300 px row: the place chip and the button keep their size.",
                div().w(px(300.)).child(
                    PathRow::new("story-path-narrow", r"C:\Users\me\source\repos\tenon")
                        .place(Place::new(Ph::WindowsLogo, "Windows"))
                        .on_remove("Remove folder", |_, _, _| {}),
                ),
            ))
            .child(specimen(
                "End truncation",
                "For paths where the start matters more.",
                div().w(px(360.)).child(end),
            ))
    }
}

fn key_values(_: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme();
    let value = |text: &str| div().child(text.to_string());
    let list = v_flex()
        .border_y_1()
        .border_color(theme.border)
        .child(
            KeyValueRow::new("kv-0", "user.name")
                .value(value("Ada Lovelace"))
                .on_remove("Remove user.name", |_, _, _| {}),
        )
        .child(
            KeyValueRow::new("kv-1", "user.email")
                .value(value("ada@example.com"))
                .border_top(true)
                .on_remove("Remove user.email", |_, _, _| {}),
        )
        .child(
            KeyValueRow::new("kv-2", "core.autocrlf")
                .value(value("false"))
                .border_top(true),
        )
        .child(
            KeyValueRow::new("kv-3", "remote.origin.url")
                .value(value(
                    "https://example.com/some/very/long/repository/address/that/goes/on.git",
                ))
                .border_top(true)
                .on_remove("Remove remote.origin.url", |_, _, _| {}),
        )
        .child(
            KeyValueRow::new(
                "kv-4",
                "a.configuration.key.that.is.far.too.long.for.its.column",
            )
            .value(value("1"))
            .border_top(true),
        );
    specimen(
        "Config entries",
        "Mono key in a fixed column, a value element from the caller (an input in the app), \
         remove. Without a remove handler the button is absent.",
        div().w(px(520.)).child(list),
    )
    .into_any_element()
}

fn edit_rows(_: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme();
    // Stand-ins for the app's inputs and select.
    let field = |text: &str| {
        div()
            .h_7()
            .px_2()
            .flex()
            .items_center()
            .text_sm()
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius)
            .child(text.to_string())
    };
    let row = |id: &'static str, host: &str, kind: &str, web: &str| {
        EditRow::new(id, host.to_string())
            .field(field(host))
            .fixed_field(rems(9.), field(kind))
            .field(field(web))
            .on_remove(format!("Remove {host}"), |_, _, _| {})
    };
    let list = v_flex()
        .gap_1p5()
        .child(
            EditRow::header("er-header")
                .field("Host")
                .fixed_field(rems(9.), "Kind")
                .field("Web address"),
        )
        .child(row(
            "er-0",
            "git.example.com",
            "GitLab",
            "https://git.example.com",
        ))
        .child(row(
            "er-1",
            "code.example.org",
            "Gitea",
            "https://code.example.org",
        ));
    specimen(
        "Editable columns",
        "Fields of the caller's side by side, fixed or sharing the width, with a remove \
         button at the end; the header row lines up with the rows above them.",
        div().w(px(560.)).child(list),
    )
    .into_any_element()
}

fn file_lines(_: &mut Window, cx: &mut App) -> AnyElement {
    let colors = TenonColors::get(cx);
    let theme = cx.theme();
    let list = v_flex()
        .border_1()
        .border_color(theme.border)
        .rounded(theme.radius)
        .child(
            FileLine::new("fl-0", "crates/tenon-git/src/commit_context.rs")
                .mark(FileMark::Status(FileStatus::Modified))
                .reason("Included"),
        )
        .child(
            FileLine::new("fl-1", "crates/tenon-git/src/secrets.rs")
                .mark(FileMark::Status(FileStatus::Added))
                .reason("Secrets masked"),
        )
        .child(
            FileLine::new("fl-2", "assets/logo.png")
                .mark(FileMark::Icon(Ph::File, colors.untracked))
                .reason("Binary file"),
        )
        .child(
            FileLine::new("fl-3", "Cargo.lock")
                .mark(FileMark::Icon(Ph::Prohibit, colors.deleted))
                .reason("Left out: lockfile")
                .on_click(|_, _, _| {}),
        )
        .child(FileLine::new("fl-4", "no-mark.txt"))
        .child(
            FileLine::new(
                "fl-5",
                "crates/some-very-long-crate-name/src/deeply/nested/modules/with/many/levels/final_file_name.rs",
            )
            .mark(FileMark::Status(FileStatus::Deleted))
            .reason("Over the token budget"),
        );
    let many = (0..60usize).fold(v_flex(), |list, ix| {
        list.child(
            FileLine::new(("fl-many", ix), format!("src/generated/part_{ix}.rs"))
                .mark(FileMark::Status(FileStatus::Added))
                .reason("Included"),
        )
    });
    v_flex()
        .w_full()
        .child(specimen(
            "Request files",
            "Status mark in a fixed slot, mono path cut at the start so the file name stays, \
             muted reason at the end. The fourth line is clickable.",
            div().w(px(520.)).child(list),
        ))
        .child(specimen(
            "Many lines",
            "60 lines in a scrolling pane.",
            div()
                .id("story-fl-many")
                .w(px(420.))
                .h(px(200.))
                .overflow_y_scroll()
                .border_1()
                .border_color(theme.border)
                .child(many),
        ))
        .into_any_element()
}

/// The sections of a request: the stack reads as one box; the header folds, the copy
/// button copies (and shows a check).
/// One section of the stack story.
struct Fold {
    title: &'static str,
    icon: Ph,
    tone: Tone,
    count: Option<usize>,
    note: Option<&'static str>,
    copy: bool,
    text: &'static str,
}

struct Folds {
    open: [bool; 4],
    copied: Option<usize>,
}

impl Folds {
    fn new() -> Self {
        Self {
            open: [false, true, false, true],
            copied: None,
        }
    }
}

impl Render for Folds {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let row = |title, icon, tone, count, note, copy, text| Fold {
            title,
            icon,
            tone,
            count,
            note,
            copy,
            text,
        };
        let rows = [
            row(
                "System prompt",
                Ph::TerminalWindow,
                Tone::Muted,
                None,
                Some("~640 tokens"),
                true,
                "You write git commit messages for changes a developer is about to commit.",
            ),
            row(
                "Recent messages",
                Ph::Stack,
                Tone::Muted,
                Some(12),
                Some("~214 tokens"),
                true,
                "fix(auth): retry the refresh once on a 401",
            ),
            row(
                "Staged diff",
                Ph::GitDiff,
                Tone::Muted,
                Some(3),
                Some("~760 tokens"),
                true,
                "@@ -9,10 +9,18 @@ impl Config",
            ),
            row(
                "Left out",
                Ph::Prohibit,
                Tone::Warning,
                Some(2),
                Some("not in the request"),
                false,
                "Cargo.lock: lockfile, diff not sent",
            ),
        ];
        let last = rows.len() - 1;
        let stack = rows.into_iter().enumerate().map(|(ix, fold)| {
            let Fold {
                title,
                icon: glyph,
                tone,
                count,
                note,
                copy,
                text,
            } = fold;
            let (toggle, copy_entity) = (entity.clone(), entity.clone());
            let edge = match ix {
                0 => FoldEdge::First,
                n if n == last => FoldEdge::Last,
                _ => FoldEdge::Middle,
            };
            let mut section = FoldSection::new(("story-fold", ix), title)
                .icon(glyph)
                .tone(tone)
                .edge(edge)
                .open(self.open[ix])
                .on_toggle(move |open, _, cx| {
                    toggle.update(cx, |this, cx| {
                        this.open[ix] = open;
                        cx.notify();
                    });
                })
                .child(div().text_xs().child(text));
            if let Some(count) = count {
                section = section.count(count);
            }
            if let Some(note) = note {
                section = section.note(note);
            }
            if copy {
                let copied = self.copied == Some(ix);
                section = section.copy("Copy this section", copied, move |_, cx| {
                    copy_entity.update(cx, |this, cx| {
                        this.copied = Some(ix);
                        cx.notify();
                    });
                });
            }
            section
        });
        let alone = FoldSection::new("story-fold-alone", "Masked")
            .icon(Ph::EyeSlash)
            .tone(Tone::Warning)
            .count(2)
            .note("not in the request")
            .open(true)
            .child(
                div()
                    .text_xs()
                    .child("Token in a known format, src/config.rs, line 18"),
            );
        v_flex()
            .w_full()
            .child(specimen(
                "A stack of sections",
                "Click a header to fold or unfold it; the copy button copies one section and \
                 shows a check. The first row has rounded top corners, the last rounded \
                 bottom ones.",
                div().w(px(620.)).child(v_flex().children(stack)),
            ))
            .child(specimen(
                "Alone",
                "A single section is a box of its own. Without a copy button or toggle handler \
                 it only shows its state.",
                div().w(px(620.)).child(alone),
            ))
            .into_any_element()
    }
}

//! Stories of `tenon_kit::foundations` and `tenon_kit::icons`.

use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, Hsla, IntoElement, ParentElement as _, Styled as _, Window, div, rems,
};
use tenon_kit::foundations::tokens::{height, icon, radius, space, stroke, width};
use tenon_kit::foundations::{
    Badge, BulletList, Chip, CountKind, CountPill, FileStatus, IconTile, Kbd, Meter, StatusDot,
    StatusLetter, Tint, Tone, text,
};
use tenon_kit::icons::Ph;
use tenon_kit::theme::TenonColors;

use super::{Story, specimen, stateless, variants};

pub(crate) fn stories() -> Vec<Story> {
    let story = |id, title, build| Story {
        id,
        section: "Foundations",
        title,
        build,
    };
    vec![
        story("foundations.tokens", "Tokens", |_, cx| {
            stateless(tokens, cx)
        }),
        story("foundations.typography", "Typography", |_, cx| {
            stateless(typography, cx)
        }),
        story("foundations.colors", "Colors", |_, cx| {
            stateless(colors, cx)
        }),
        story("foundations.icons", "Icons", |_, cx| stateless(icons, cx)),
        story("foundations.badge", "Badge", |_, cx| stateless(badges, cx)),
        story("foundations.bullets", "Bullet list", |_, cx| {
            stateless(bullet_list, cx)
        }),
        story("foundations.chip", "Chip", |_, cx| stateless(chips, cx)),
        story("foundations.count_pill", "Count pill", |_, cx| {
            stateless(count_pills, cx)
        }),
        story("foundations.kbd", "Kbd", |_, cx| stateless(kbds, cx)),
        story("foundations.status_letter", "Status letter", |_, cx| {
            stateless(status_letters, cx)
        }),
        story("foundations.meter", "Meter", |_, cx| stateless(meters, cx)),
        story("foundations.icon_tile", "Icon tile", |_, cx| {
            stateless(icon_tiles, cx)
        }),
        story("foundations.status_dot", "Status dot", |_, cx| {
            stateless(status_dots, cx)
        }),
    ]
}

/// A block page: specimens one under the other.
fn page(blocks: Vec<AnyElement>) -> AnyElement {
    v_flex().w_full().children(blocks).into_any_element()
}

/// A bar `rem` rems long, to show a length.
fn length_bar(rem: f32, cx: &App) -> AnyElement {
    div()
        .w(gpui_kit::rems(rem))
        .max_w_full()
        .h(gpui_kit::rems(0.75))
        .rounded_sm()
        .bg(cx.theme().primary)
        .into_any_element()
}

fn tokens(_: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme();
    let (radius_control, radius_lg) = (theme.radius, theme.radius_lg);
    let spacing = [
        ("XXS 0.125", space::XXS),
        ("XS 0.25 (p_1)", space::XS),
        ("S 0.5 (p_2)", space::S),
        ("M 0.75 (p_3)", space::M),
        ("L 1 (p_4)", space::L),
        ("XL 1.5 (p_6)", space::XL),
    ]
    .into_iter()
    .fold(variants().columns(3), |grid, (name, rem)| {
        grid.variant(name, length_bar(rem, cx))
    });
    let corner = |label: &'static str, corner: gpui_kit::Pixels, cx: &App| {
        (
            label,
            div()
                .size_10()
                .rounded(corner)
                .border_1()
                .border_color(cx.theme().foreground)
                .into_any_element(),
        )
    };
    let radii = [
        corner("Control: theme.radius 4", radius_control, cx),
        corner("Dialog, card: radius_lg 10", radius_lg, cx),
        corner("Tile small 6", radius::TILE_SMALL, cx),
        corner("Tile large 8", radius::TILE_LARGE, cx),
    ]
    .into_iter()
    .fold(variants().columns(4), |grid, (label, shape)| {
        grid.variant(label, shape)
    });
    let bar = |rems: gpui_kit::Rems, cx: &App| {
        div()
            .w_24()
            .h(rems)
            .rounded_sm()
            .bg(Tint::Selected.of(cx.theme().primary))
            .border_1()
            .border_color(cx.theme().primary)
            .into_any_element()
    };
    let heights = [
        ("Row 1.5rem (h_6)", height::ROW),
        ("Commit row 1.75rem (h_7)", height::COMMIT_ROW),
        ("Pane header 1.75rem (h_7)", height::PANE_HEADER),
        ("Setting row min 2.75rem", height::SETTING_ROW),
        ("Icon button 1.25rem (h_5)", height::ICON_BUTTON_SMALL),
        ("Control small 1.5rem (h_6)", height::CONTROL_SMALL),
        ("Control 2rem (h_8)", height::CONTROL),
        ("Badge 1.125rem", height::BADGE),
        ("Badge small 1rem", height::BADGE_SMALL),
        ("Count in a toolbar 0.9375rem", height::COUNT_TOOLBAR),
        ("Segmented 1.875rem", height::SEGMENTED),
        ("Segmented small 1.5rem", height::SEGMENTED_SMALL),
        ("Stepper 1.75rem", height::STEPPER),
        ("Meter 0.4rem", height::METER),
        ("Code block max 12rem", height::CODE_BLOCK_MAX),
        ("Tile small 28px", height::TILE_SMALL),
        ("Tile large 40px", height::TILE_LARGE),
        ("Title bar 2.25rem", height::TITLE_BAR),
        ("Toolbar 2.25rem", height::TOOLBAR),
        ("Tab bar 2rem (h_8)", height::TAB_BAR),
        ("Status bar 1.5rem (h_6)", height::STATUS_BAR),
        ("Card header 2.25rem", height::CARD_HEADER),
    ]
    .into_iter()
    .fold(variants().columns(3), |grid, (name, rem)| {
        grid.variant(name, bar(rem, cx))
    });
    let widths = [
        ("Icon tab 84px", width::ICON_TAB),
        ("Settings page 50rem", width::SETTINGS_PAGE),
        ("Search field 16rem", width::SEARCH_FIELD),
        ("Setting value 16rem", width::SETTING_VALUE),
        ("Setting input 17rem", width::SETTING_INPUT),
        ("Key column 12rem", width::KEY_COLUMN),
        ("Empty state 24rem", width::EMPTY_STATE),
        ("Stepper value 2.25rem", width::STEPPER_VALUE),
        ("Page 1100px", width::PAGE),
        ("Welcome column 27rem", width::WELCOME_COLUMN),
        ("Rail 80px", width::RAIL),
        ("Rail item 70px", width::RAIL_ITEM),
        ("Toast 23rem", width::TOAST),
        ("Popover 20rem", width::POPOVER),
        ("Popover wide 24rem", width::POPOVER_WIDE),
        ("Field narrow 8rem", width::FIELD_NARROW),
        ("Label column 9rem", width::LABEL_COLUMN),
        ("Check indent 1.5rem", width::CHECK_INDENT),
        ("Count column 1.25rem", width::COUNT_COLUMN),
        ("Ref name max 14rem", width::REF_NAME_MAX),
        ("Graph max 12rem", width::GRAPH_MAX),
        ("Author column 10rem", width::AUTHOR_COLUMN),
        ("Commit id column 4.5rem", width::SHA_COLUMN),
        ("Date column 8.5rem", width::DATE_COLUMN),
    ]
    .into_iter()
    .fold(variants().columns(2), |grid, (name, rems)| {
        grid.variant(name, length_bar(rems.0, cx))
    });
    let strokes = [
        ("Hairline 1px", stroke::HAIRLINE),
        ("Marker 2px", stroke::MARKER),
        ("Accent 3px", stroke::ACCENT),
    ]
    .into_iter()
    .fold(variants().columns(3), |grid, (name, line)| {
        grid.variant(name, div().w_24().h(line).bg(cx.theme().foreground))
    });
    let icons = [
        ("Badge 0.75rem (size_3)", icon::BADGE),
        ("Small 0.875rem (size_3p5)", icon::SMALL),
        ("Default 1rem (size_4)", icon::DEFAULT),
        ("Large 1.25rem (size_5)", icon::LARGE),
        ("Empty state 2rem (size_8)", icon::EMPTY_STATE),
    ]
    .into_iter()
    .fold(variants().columns(4), |grid, (name, size)| {
        grid.variant(name, Icon::new(Ph::GitBranch).size(size))
    });
    let tints = Tint::ALL
        .into_iter()
        .fold(variants().columns(3), |grid, tint| {
            let theme = cx.theme();
            let swatch = |color: Hsla| {
                div()
                    .size_8()
                    .rounded_sm()
                    .bg(tint.of(color))
                    .border_1()
                    .border_color(theme.border)
            };
            grid.variant(
                format!("{tint:?} {}: {}", tint.alpha(), tint.used_for()),
                h_flex()
                    .gap_1()
                    .child(swatch(theme.primary))
                    .child(swatch(theme.warning))
                    .child(swatch(theme.success))
                    .child(swatch(theme.danger))
                    .child(swatch(theme.foreground)),
            )
        });
    page(vec![
        specimen(
            "Spacing",
            "Steps in rems (tokens::space); the grid unit is 0.25rem.",
            spacing,
        )
        .into_any_element(),
        specimen(
            "Radii",
            "Controls and badges 4, dialogs and cards 10; tiles 6 and 8.",
            radii,
        )
        .into_any_element(),
        specimen(
            "Heights",
            "tokens::height; rows are full-bleed, never pills.",
            heights,
        )
        .into_any_element(),
        specimen(
            "Widths",
            "tokens::width; fixed widths of controls and pages (bars are clipped to the cell).",
            widths,
        )
        .into_any_element(),
        specimen(
            "Strokes",
            "tokens::stroke, in pixels: lines stay sharp at every zoom.",
            strokes,
        )
        .into_any_element(),
        specimen("Icon sizes", "tokens::icon (the dot is 0.375rem).", icons).into_any_element(),
        specimen(
            "Tints",
            "Tint levels on primary, warning, success, danger and foreground; they replace the literal opacity values.",
            tints,
        )
        .into_any_element(),
    ])
}

fn typography(_: &mut Window, cx: &mut App) -> AnyElement {
    let roles = variants()
        .columns(1)
        .variant("title: text_base, semibold", text::title("Commit message"))
        .variant("body: text_sm", text::body("Stage the selected hunks."))
        .variant("label: text_sm, medium", text::label("Author name"))
        .variant(
            "muted: text_sm, muted",
            text::muted("Updated 3 minutes ago", cx),
        )
        .variant(
            "caption: text_xs, muted",
            text::caption("Shown next to the field it describes.", cx),
        )
        .variant(
            "mono: text_xs, code font",
            text::mono("9f3a1c2e  src/main.rs", cx),
        );
    specimen(
        "Text roles",
        "tokens for text; tenon_kit::foundations::text.",
        roles,
    )
    .into_any_element()
}

fn colors(_: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme();
    let swatch = |name: &str, color: Hsla| {
        (
            name.to_owned(),
            div()
                .w_full()
                .h_8()
                .rounded_sm()
                .border_1()
                .border_color(theme.border)
                .bg(color)
                .into_any_element(),
        )
    };
    macro_rules! tokens {
        ($($name:ident),* $(,)?) => {
            vec![$(swatch(stringify!($name), theme.$name)),*]
        };
    }
    let surfaces = tokens![
        background,
        foreground,
        muted,
        muted_foreground,
        border,
        input,
        ring,
        popover,
        popover_foreground,
        sidebar,
        sidebar_foreground,
        sidebar_border,
        title_bar,
        tab_bar,
        status_bar,
        list_head,
        list_hover,
        list_active,
        list_active_border,
        accent,
        accent_foreground,
        selection,
        group_box,
        overlay,
    ];
    let accent_tokens = tokens![
        primary,
        primary_hover,
        primary_active,
        primary_foreground,
        link,
        success,
        success_foreground,
        warning,
        warning_foreground,
        danger,
        danger_foreground,
        info,
        info_foreground,
        red,
        green,
        blue,
        yellow,
        magenta,
        cyan,
    ];
    let tenon = TenonColors::get(cx);
    let mut tenon_colors = vec![
        swatch("added", tenon.added),
        swatch("modified", tenon.modified),
        swatch("deleted", tenon.deleted),
        swatch("renamed", tenon.renamed),
        swatch("conflict", tenon.conflict),
        swatch("untracked", tenon.untracked),
        swatch("head_badge", tenon.head_badge),
        swatch("branch_badge", tenon.branch_badge),
        swatch("tag_badge", tenon.tag_badge),
        swatch("stash_badge", tenon.stash_badge),
        swatch("well", tenon.well),
        swatch("band", tenon.band),
        swatch("diff_added_line", tenon.diff_added_line),
        swatch("diff_added_word", tenon.diff_added_word),
        swatch("diff_removed_line", tenon.diff_removed_line),
        swatch("diff_removed_word", tenon.diff_removed_word),
        swatch("diff_modified_line", tenon.diff_modified_line),
        swatch("diff_modified_word", tenon.diff_modified_word),
        swatch("diff_conflict_line", tenon.diff_conflict_line),
    ];
    for index in 0..8 {
        tenon_colors.push(swatch(&format!("lane {index}"), tenon.lane(index)));
    }
    let grid = |items: Vec<(String, AnyElement)>| {
        items
            .into_iter()
            .fold(variants().columns(5), |grid, (name, swatch)| {
                grid.variant(name, swatch)
            })
    };
    page(vec![
        specimen(
            "Surfaces and text",
            "gpui-kit theme tokens; switch Light and Dark in the gallery.",
            grid(surfaces),
        )
        .into_any_element(),
        specimen(
            "Accent and status",
            "The accent appears only where DESIGN.md lists it.",
            grid(accent_tokens),
        )
        .into_any_element(),
        specimen(
            "TenonColors",
            "File status, ref badge kinds, the neutral well and band (they show on popovers too), diff tints and the graph lanes.",
            grid(tenon_colors),
        )
        .into_any_element(),
    ])
}

/// Every `Ph` icon with its name.
fn icons(_: &mut Window, _: &mut App) -> AnyElement {
    let grid = Ph::ALL
        .iter()
        .fold(variants().columns(6), |grid, (icon, _, _)| {
            grid.variant(icon.name(), Icon::new(*icon).size_6())
        });
    specimen(
        "Phosphor icons",
        format!(
            "{} icons in assets/icons, named by Ph (regular weight; fa-linux is Font Awesome's). \
             Add one with scripts/fetch-icons.sh NAME.",
            Ph::ALL.len()
        ),
        grid,
    )
    .into_any_element()
}

fn badges(_: &mut Window, _: &mut App) -> AnyElement {
    let tones = Tone::ALL
        .into_iter()
        .fold(variants().columns(3), |grid, tone| {
            grid.variant(format!("{tone:?}"), Badge::new("Enabled").tone(tone))
        });
    let icons = Tone::ALL
        .into_iter()
        .fold(variants().columns(3), |grid, tone| {
            grid.variant(
                format!("{tone:?} with icon"),
                Badge::new("Verified").tone(tone).icon(Ph::Check),
            )
        });
    let small = variants()
        .columns(3)
        .variant("Small", Badge::new("New").small())
        .variant("Small accent", Badge::new("New").tone(Tone::Accent).small())
        .variant(
            "Small with icon",
            Badge::new("Local")
                .tone(Tone::Warning)
                .icon(Ph::Warning)
                .small(),
        );
    let truncated = variants()
        .columns(2)
        .variant(
            "Truncated in 10rem",
            div().w(rems(10.)).child(
                Badge::new("feature/a-very-long-branch-name-that-does-not-fit")
                    .tone(Tone::Accent)
                    .truncate(true),
            ),
        )
        .variant(
            "Fits",
            div()
                .w(rems(10.))
                .child(Badge::new("main").tone(Tone::Accent).truncate(true)),
        );
    page(vec![
        specimen(
            "Tones",
            "A pill on a tint of its color, or the neutral well (TenonColors::well), which shows in popovers too.",
            tones,
        )
        .into_any_element(),
        specimen("With an icon", "", icons).into_any_element(),
        specimen("Small", "For dense rows.", small).into_any_element(),
        specimen(
            "Truncate",
            "Inside a bounded width the label is cut with an ellipsis (a long branch name).",
            truncated,
        )
        .into_any_element(),
    ])
}

fn bullet_list(_: &mut Window, _: &mut App) -> AnyElement {
    page(vec![
        specimen(
            "Bullet list",
            "Short points with a muted dot on the first line; long ones wrap under themselves.",
            div().w(rems(28.)).child(BulletList::new([
                "The staged changes, as a diff.",
                "The names of files that were left out, never their contents, and a longer point that has to wrap onto a second line to show where the text goes.",
                "The last few commit messages.",
            ])),
        )
        .into_any_element(),
    ])
}

fn chips(_: &mut Window, _: &mut App) -> AnyElement {
    let grid = variants()
        .columns(3)
        .variant("Pattern", Chip::new("chip-env", ".env*"))
        .variant("Long", Chip::new("chip-rsa", "id_rsa*"))
        .variant(
            "Removable",
            Chip::new("chip-pem", "*.pem").on_remove("Remove *.pem", |_, _, _| {}),
        );
    specimen(
        "Chip",
        "Code font and a hairline border; the remove button has a role and a label.",
        grid,
    )
    .into_any_element()
}

fn count_pills(_: &mut Window, _: &mut App) -> AnyElement {
    let mut grid = variants().columns(3);
    for (name, kind) in [
        ("Rail", CountKind::Rail),
        ("Toolbar", CountKind::Toolbar),
        ("Tab", CountKind::Tab),
    ] {
        for count in [3, 42, 1500] {
            grid = grid.variant(format!("{name}, {count}"), CountPill::new(count).kind(kind));
        }
    }
    grid = grid
        .variant("Zero (hidden)", CountPill::new(0))
        .variant("Zero (shown)", CountPill::new(0).show_zero(true))
        .variant("Cap 99", CountPill::new(120).cap(99));
    specimen(
        "Count pill",
        "Capped with a plus: 999+; the real count is in a tooltip.",
        grid,
    )
    .into_any_element()
}

fn kbds(_: &mut Window, _: &mut App) -> AnyElement {
    let grid = variants()
        .columns(3)
        .variant("One key", Kbd::new("Esc"))
        .variant("Two", Kbd::new("Ctrl+K"))
        .variant("Three", Kbd::new("Ctrl+Shift+M"))
        .variant("Plus key", Kbd::new("Ctrl++"))
        .variant("macOS", Kbd::new("Cmd+Enter"));
    specimen("Kbd", "One key cap per part of the shortcut string.", grid).into_any_element()
}

fn status_letters(_: &mut Window, _: &mut App) -> AnyElement {
    let grid = FileStatus::ALL
        .into_iter()
        .fold(variants().columns(4), |grid, status| {
            grid.variant(format!("{status:?}"), StatusLetter::new(status))
        });
    specimen(
        "Status letters",
        "A, M, D, R, C, ! for a conflict, ? for untracked; the one mapping for every list.",
        grid,
    )
    .into_any_element()
}

fn meters(_: &mut Window, _: &mut App) -> AnyElement {
    let grid = variants()
        .columns(3)
        .variant("0%", Meter::new(0.))
        .variant("4%", Meter::new(0.04))
        .variant("50%", Meter::new(0.5))
        .variant("Below warn (70%, warn 80%)", Meter::new(0.7).warn_at(0.8))
        .variant("At warn (85%, warn 80%)", Meter::new(0.85).warn_at(0.8))
        .variant("Full", Meter::new(1.));
    specimen(
        "Meter",
        "A thin share bar; the fill turns to the warning color.",
        grid,
    )
    .into_any_element()
}

fn icon_tiles(_: &mut Window, _: &mut App) -> AnyElement {
    let tones = [
        Tone::Neutral,
        Tone::Accent,
        Tone::Muted,
        Tone::Success,
        Tone::Warning,
    ];
    let small = tones.into_iter().fold(variants().columns(5), |grid, tone| {
        grid.variant(
            format!("Small {tone:?}"),
            IconTile::new(Ph::GitBranch).tone(tone),
        )
    });
    let large = tones.into_iter().fold(variants().columns(5), |grid, tone| {
        grid.variant(
            format!("Large {tone:?}"),
            IconTile::new(Ph::Folder).large().tone(tone),
        )
    });
    page(vec![
        specimen(
            "Small",
            "28px at 100% zoom: a setting row's lead. Neutral is the default.",
            small,
        )
        .into_any_element(),
        specimen(
            "Large",
            "40px: a dialog's heading, a status card's hero.",
            large,
        )
        .into_any_element(),
    ])
}

fn status_dots(_: &mut Window, cx: &mut App) -> AnyElement {
    let tones = Tone::ALL
        .into_iter()
        .fold(variants().columns(3), |grid, tone| {
            grid.variant(format!("{tone:?}"), StatusDot::new(tone, "Git 2.56.0"))
        });
    let inherited = variants()
        .columns(2)
        .variant(
            "In a muted text_xs description",
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(StatusDot::new(Tone::Success, "Git 2.56.0 from PATH")),
        )
        .variant(
            "In a text_sm semibold value",
            div()
                .text_sm()
                .font_semibold()
                .child(StatusDot::new(Tone::Success, "On")),
        );
    page(vec![
        specimen(
            "Tones",
            "A dot in the tone's color before a short text.",
            tones,
        )
        .into_any_element(),
        specimen(
            "Inherits the text",
            "The text keeps its parent's size, weight and color; the words say the state, the dot only repeats it.",
            inherited,
        )
        .into_any_element(),
    ])
}

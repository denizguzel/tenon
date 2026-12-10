# Tenon design system

Calm, dense, neutral. One accent (blue). No gradients, no decorative shadows; regions are separated by
1px hairlines and three surface tones. Theme file: `tenon.json` ("Tenon Light", "Tenon Dark"); "System"
follows the OS appearance and picks one of the two. Every color in UI code comes from `cx.theme()` or from
the Tenon token table in section 5; no hex literals at call sites.

## 1. Base units

`tenon.json` sets `font.size: 15`, `mono_font.size: 13`, `radius: 4`, `radius.lg: 6`, `shadow: false`.
`font.size` is the window rem. gpui-kit controls render their text with `text_sm` (0.875rem), so rem 15
gives the 13px UI text the brief asks for. Rem 13 would shrink every control label to 11.4px.

| Helper | rem | px at rem 15 | Use |
| --- | --- | --- | --- |
| `text_xs` | 0.75 | 11.25 | meta: counts, section headers, status bar, line numbers, badges |
| `text_sm` | 0.875 | 13.1 | **default UI text**: rows, buttons, inputs, menus, tabs |
| `text_base` | 1.0 | 15 | commit subject in the details pane, dialog titles |
| `text_lg` | 1.125 | 16.9 | empty-state title only |

The grid unit is 0.25rem (`p_1`, 3.75px at rem 15; exactly 4px if the user zooms to rem 16). Always use
rem helpers; `px()` only for hairlines (1px), graph stroke widths and virtual-list row heights computed as
`rems(x).to_pixels(window.rem_size())`.

| Helper | px | Helper | px |
| --- | --- | --- | --- |
| `p_0p5` / `gap_0p5` | 1.9 | `h_5` | 18.75 |
| `p_1` / `gap_1` | 3.75 | `h_6` | 22.5 |
| `p_1p5` | 5.6 | `h_7` | 26.25 |
| `p_2` / `gap_2` | 7.5 | `h_8` | 30 |
| `p_3` | 11.25 | `h_9` | 33.75 |
| `p_4` | 15 | `h_10` | 37.5 |

Fonts: leave `font.family` unset (Segoe UI on Windows). Mono: library default (Consolas); if Cascadia Mono
is detected at startup, set it at runtime, never name an uninstalled family in the JSON.
Weights: 400 body; 500 (`font_medium`) for the selected sidebar item, pane titles ("Unstaged"), the HEAD
commit subject and ref badges; 600 (`font_semibold`) only for the commit subject in the details pane and
dialog titles. No bold in lists otherwise. No uppercase except the details-pane field labels (AUTHOR, SHA).
Mono only for: diff text, SHAs, hunk headers, paths inside error details. File names and branch names stay
in the UI font.

## 2. Window layout

```
+--------------------------------------------------------------------------------+
| TitleBar: [File View Repository Window Help]   Tenon   [Update] [theme] [- [] x] |
| Toolbar:  Fetch Pull Push Stash      [ repo / branch ]     Branch Git Flow Explorer Console Settings |
| Tabs h_8: [repo] [repo] [repo] ............................................. [+] |
+-------------+------------------------------------------------------------------+
| Sidebar     | Content (Local Changes or All Commits)                           |
| w_64 (240)  |                                                                  |
+-------------+------------------------------------------------------------------+
| StatusBar h_6: backend (Windows / WSL: Ubuntu) . watch state . running op . last fetch |
+--------------------------------------------------------------------------------+
```

- **Title bar** (`TitleBar`, `title_bar` bg, bottom hairline `title_bar_border`) (2026-12-10):
  the menu bar on the left (`AppMenuBar`, every item an action with its shortcut), "Tenon" centered, the
  update badge, the theme toggle and the window buttons on the right. The empty area stays a drag
  region. Minimum window 960 x 600.
- **Toolbar** (below the title bar, belongs to the active repository): ghost buttons with the icon over
  the label. Center: the repository and its branch in one box. Ahead/behind counts sit on
  Pull/Push.
- **Tabs** (a row of their own, `h_8`, equal widths): inactive `tab_foreground` on transparent, active
  `tab_active` bg + `tab_active_foreground`; a 6px dot in `muted_foreground` before the name marks
  uncommitted changes; close `x` (xsmall ghost) on hover and on the active tab; the tooltip is the full
  path. Drag to reorder (an accent bar marks the drop side); right-click for the tab menu; "+" opens
  the Repository Manager.
- **Sidebar** (`sidebar` bg, right hairline `sidebar_border`): default `w_64`, min `w_48`, max `w_96`,
  resizable, collapsible from the title-bar button. Top: Local Changes (with count) and All Commits as two
  rows; hairline; filter input (`small`); then the sections Branches, Remotes, Tags, Stashes, Submodules as
  a tree. Indent per level `pl_4`.
- **Status bar** (`status_bar` bg, top hairline): `text_xs`, `muted_foreground`, `px_2`, `gap_3`. This is
  where `watch_error` shows (warning icon + text in `warning`), never as a banner over content.
- Panes are resizable with a 1px hairline handle (hit area `w_1`, turns `ring` color on hover/drag).
  Persist splits per window.

### Local Changes

`[ file column 22rem (min 16rem, max 40%) | diff + commit box (flex) ]`

- File column: **Unstaged** above **Staged**, 50/50 by default, resizable. Each has a pane header
  (section 3) with title, count, and one action on the right (`Stage all` / `Unstage all`,
  `Button::ghost().xsmall()`). View toggle flat list / tree lives in the header overflow menu.
- File row: `[status letter slot w_4] [file icon size_3p5] name  dir(muted, truncates from the left)`.
  Hover shows a trailing `+` / `-` xsmall ghost button in a fixed `w_5` lane (also on the selected row, so
  it never depends on hover alone; Enter/Space does the same).
- Right side: diff header (`h_7`: path, mono off; hunk navigation and view toggles as xsmall ghost icon
  buttons on the right), the diff (flex), then the commit box (top hairline, `p_2`, `gap_2`): subject
  `Input` (`small`), description editor 3 rows (grows to 8), footer row `Amend` checkbox left,
  `Commit` `Button::primary().small()` right. This is the only primary button in the main window.

### All Commits

`[ commit list (55%) / details (45%) ]`, vertical split, both `background`.

| Column | Width | Style |
| --- | --- | --- |
| Graph | auto: lanes x 0.875rem + `px_2`, max 12rem | section 5 |
| Message | flex, `min_w_0` | ref badges first, then subject `text_sm`, truncated |
| Author | 9rem | `text_sm`, `muted_foreground`; optional 16px avatar slot |
| SHA | 4.5rem | mono, `text_xs`, `muted_foreground`, 7 chars |
| Date | 8.5rem | `text_sm`, `muted_foreground`, right aligned, absolute |

No header row and no row separators (`table.row.border` is transparent). Uncommitted changes appear as a
synthetic first row with a hollow dot. Details pane: `TabBar` underline variant, `small` (Commit, Changes,
File Tree). Commit tab: label column `w_20` right-aligned (`text_xs`, `muted_foreground`), values
left; message `text_base` `font_semibold` subject + `text_sm` body, max width 48rem. Changes tab: file
tree 18rem | diff. File Tree tab: tree 18rem | read-only viewer.

## 3. Rows, headers, controls

| Element | Height | Padding | Notes |
| --- | --- | --- | --- |
| File row, tree row, sidebar row, menu item | `h_6` (22.5px) | `px_2`, `gap_1p5` | other clients is ~21.5px |
| Commit row | `h_7` (26.25px) | `px_2` | other clients is ~25px |
| Diff line | 1.25rem line height (18.75px) at mono 13 | gutter `px_2` | |
| Pane header | `h_7` | `px_2` | `text_xs` `font_medium` `muted_foreground`, bottom hairline, `background` |
| Sidebar section header | `h_6`, `mt_2` | `px_2` | `text_xs` `font_medium` `muted_foreground`, chevron left, no bg |
| Toolbar button | `small` (`h_6`) | | icon `size_4` |
| In-pane icon button | `xsmall` (`h_5`) | | icon `size_3p5` |
| Dialog buttons, dialog inputs | `medium` (`h_8`) | | |
| Filter / commit subject input | `small` (`h_6`) | | |

Rows are full-bleed rectangles (no rounded "pills", no side margins) in lists and tables; sidebar rows are
inset `mx_1` with `rounded(radius)`. Icons in a fixed `size_4` slot so labels align. Radius: 4 for controls
and badges, 6 for dialogs/popovers, 0 for panes.

## 4. Surface and color rules

Three tones only, darkest/greyest at the edge, brightest where the work is:

| Surface | Token | Light | Dark |
| --- | --- | --- | --- |
| Chrome: title bar, tab strip, status bar | `title_bar`, `tab_bar`, `status_bar` | #f2f2f4 | #151619 |
| Sidebar, list heads, group boxes | `sidebar`, `list_head`, `group_box` | #f8f8f9 | #18191c |
| Content: lists, diff, details, toolbar | `background`, `list`, `table`, editor bg | #ffffff | #1c1d21 |
| Floating: menus, popovers, dialogs | `popover` | #ffffff | #222429 |

- **Borders:** `border` for every structural hairline, drawn once by the region that owns the edge
  (sidebar: right; toolbar/pane header: bottom; commit box, status bar: top). `input` only on inputs.
  Never border a row or a card inside a pane.
- **Text:** `foreground` primary; `muted_foreground` for metadata (author, date, sha, directory, counts,
  headers, placeholders); `sidebar_foreground` in the sidebar. Nothing lighter than `muted_foreground`
  except diff line numbers (`editor.line_number`).
- **Accent (`primary` / `ring` / `list_active`)** may appear only in: focused selection tint, focus ring,
  the Commit button and dialog default button, checkbox/switch/progress, the current-branch marker
  (check icon + HEAD badge), links (`link`), drag/drop targets, search-match text
  (`list_highlight_foreground`). Never for icons, headers or decoration.
- `accent` (the gpui-kit token) is the neutral hover fill of menus and ghost buttons, not the brand accent.
- `button.*` keys are left unset on purpose: gpui-kit derives default/danger/etc. buttons from the tokens.
- Note: `default-theme.json` uses a few keys the 0.13 schema does not read (`drag_border`,
  `progress_bar.background`, `slider.bar.background`, `description_list_label.*`, and in `highlight`
  `conflict`, `hidden`, `*.background` for created/deleted/modified). `tenon.json` uses the schema names
  (`drag.border`, `progress.bar.background`, `slider.background`, `description_list.label.*`); the diff and
  status colors the schema lacks are Tenon tokens below.

## 5. Tenon tokens (not in gpui-kit; add as a `TenonColors` global switched with the theme mode)

Where a theme key exists, read it instead of duplicating the hex.

**File status** (letter in `font_medium` `text_xs`, plus the tooltip text; color never the only signal):

| Status | Letter | Light | Dark | Source |
| --- | --- | --- | --- | --- |
| Added | A | #2d8a50 | #6fbf8b | `highlight.created` / `green` |
| Modified | M | #986c08 | #d9b15c | `highlight.modified` / `yellow` |
| Deleted | D | #c9463f | #e07a75 | `highlight.deleted` / `red` |
| Renamed / copied | R / C | #19808f | #5fb8c2 | `cyan` |
| Conflict | ! | #c2621b | #e0915a | own `status_conflict` |
| Untracked | ? | #6b6d76 | #8e9099 | `muted_foreground` |

The file name itself stays `foreground` (deleted: `muted_foreground` + strikethrough; conflict: conflict
color). No filled colored squares like other clients'.

**Diff** (backgrounds are alpha so they sit on `background` and under the selection):

| Token | Light | Dark |
| --- | --- | --- |
| `diff_added_line` | #2d8a501a | #6fbf8b1f |
| `diff_added_word` | #2d8a5040 | #6fbf8b47 |
| `diff_added_gutter` (2px bar + line no. tint) | #2d8a50 | #6fbf8b |
| `diff_removed_line` | #c9463f17 | #e07a751f |
| `diff_removed_word` | #c9463f3d | #e07a754d |
| `diff_removed_gutter` | #c9463f | #e07a75 |
| `diff_hunk_header_bg` | `muted` (#efeff2) | `muted` (#27292e) |
| `diff_hunk_header_fg` | `muted_foreground` | `muted_foreground` |
| `diff_conflict_line` | #c2621b1a | #e0915a1f |

Syntax colors keep running on added/removed lines (the palette in `tenon.json` is desaturated for that).
Word highlights get `rounded(px(2))`. Gutter: old/new line numbers `text_xs` mono, right-aligned, one
hairline `border` between gutter and code.

**Ref badges**: `h_4`+2px (about 17px) tall, `px_1p5`, radius 4, `text_xs` `font_medium`, icon `size_3`, `gap_1`,
1px border. At most 3 per row, then a neutral `+N` badge.

| Ref | Icon | Text | Background | Border |
| --- | --- | --- | --- | --- |
| HEAD / current branch | `check` | `primary_foreground` | `primary` | none |
| Local branch | `git-branch` | `foreground` | `muted` | `border` |
| Remote branch | `cloud` | `muted_foreground` | transparent | `border` |
| Tag | `tag` in yellow (L #986c08, D #d9b15c) | `foreground` | `muted` | `border` |
| Stash | `archive` in magenta (L #7b56c2, D #a78bdb) | `foreground` | `muted` | `border` |

Tags and stashes color only their icon (2026-12-09 review: the yellow frame read as a second accent and
the yellow text on yellow was under 4.5:1 in Light).

A local branch and its in-sync remote merge into one badge (branch icon + cloud icon), as in other clients'
compact labels. HEAD is the only filled badge on screen.

**Commit graph lanes** (assigned by lane index mod 8; lane 0 is always the first color):

| # | Light | Dark | Theme key |
| --- | --- | --- | --- |
| 0 | #2f6bde | #6ea0f5 | `blue` |
| 1 | #2d8a50 | #6fbf8b | `green` |
| 2 | #986c08 | #d9b15c | `yellow` |
| 3 | #7b56c2 | #a78bdb | `magenta` |
| 4 | #19808f | #5fb8c2 | `cyan` |
| 5 | #c9463f | #e07a75 | `red` |
| 6 | #c2621b | #e0915a | own `graph_orange` |
| 7 | #b8508a | #d488b0 | own `graph_pink` |

Lane pitch 0.875rem; stroke 1.5px; commit dot 7px filled, merge commit 7px ring with `background` fill;
HEAD dot gets a 2px `background` gap and an outer ring in its lane color. Curves are quarter arcs with
radius = half the row height, no diagonals. Rows outside the active branch filter draw at 45% opacity.

## 6. Interaction states

| State | Lists / tables / trees | Buttons |
| --- | --- | --- |
| Hover | `list_hover` (5-6% overlay), instant, default arrow cursor | variant hover token |
| Selected, pane focused | `list_active` (accent tint), text stays `foreground` | |
| Selected, pane unfocused | `sidebar_accent` (neutral 8-9% overlay) | |
| Selected + hover | no extra change | |
| Pressed | | variant active token |
| Disabled | text and icon `muted_foreground` at 50% opacity, no hover, tooltip says why | same |
| Drop target | `drop_target` fill + 1px `drag_border` | |

- Sidebar: the active view/branch row uses `sidebar_accent` + `font_medium` (neutral, like other clients' grey);
  it switches to `list_active` only while the sidebar has keyboard focus.
- Unlike other clients there is no saturated solid-blue row; selection is a tint so status letters, badges and
  graph colors stay readable on it.
- **Focus ring:** 1px `ring` on inputs and buttons when focused by keyboard (library default behavior).
  Lists and panes never draw a ring around the whole pane; pane focus is shown by the selection switching
  from neutral to accent tint. `list.active.border` / `table.active.border` are transparent.
- Multi-select uses the same fill for every selected row; the cursor row is not distinguished further.
- Context menus on every row (`ContextMenu`); destructive items last, after a separator, in `danger` text.

## 7. Empty, loading, error

- **Empty pane** (no changes, no stashes, no repo open): centered column, one icon `size_8` in
  `muted_foreground` at 60%, title `text_sm` `foreground`, one line `text_sm` `muted_foreground`, optional
  single default (not primary) small button. No illustrations. An empty section in the sidebar just shows
  its header with count hidden; no placeholder text.
- **Loading:** nothing for the first 150 ms. Then: lists keep their previous content and the status bar
  shows a `Spinner` (xsmall) + operation name; first load of a pane shows 6 `Skeleton` rows at the real
  row height. Toolbar buttons running an operation use `Button::loading(true)` and stay in place. Never a
  full-window spinner or overlay. Live refreshes replace rows in place without any flash or animation.
- **Errors:** operation failures raise a notification (bottom right, `ui/toast.rs`): the title says what
  happened, the text what to do ("Local changes are in the way" / "Commit or stash them first"), from
  the `GitFailure` the backend read out of git's output; unknown failures show git's words without
  its `error:`/`hint:` prefixes. Failures stay until closed; conflicts are a `warning`, the rest
  `danger`. Notifications stack like Sonner's: the ones behind the newest take its height and peek
  out above it, and hovering opens the stack. Pane-level failures (repository cannot be read) use the empty-pane pattern with
  `warning` in `danger` and a Retry button. Degraded states (`watch_error`, agent reconnecting)
  live in the status bar in `warning` with a tooltip, plus an `arrow-clockwise` button there.
- Dialogs only for decisions that need input or confirm destruction. Every form and confirmation uses
  one frame (`ui/dialogs.rs`): the app icon, a bold title with a one-line hint, width 520 (zoomed),
  fields with right-aligned labels, the action button (off until the input is valid; `danger` for
  destructive ones) and then Cancel at the bottom right. Views shown in a dialog (Preferences,
  Compare, the update notes) keep a plain title.

## 8. Icons (Phosphor, regular weight)

Since 2026-12-10 the icons are Phosphor's (MIT), vendored one by one under `crates/tenon/assets/icons/`
(`scripts/fetch-icons.sh NAME…` adds one); `build.rs` turns the folder into the `Ph` enum, and gpui-kit's
own icons (chevrons, checks, close, search) are mapped to Phosphor by Tenon's asset source.

Size `size_4` in the sidebar, larger over toolbar labels, `size_3p5` in rows and xsmall buttons, `size_3`
in badges. Color `muted_foreground` by default, `foreground` on hover/selected; status colors only for
status.

| Place | Icon |
| --- | --- |
| Fetch / Pull / Push | `arrow-clockwise` / `arrow-line-down` / `arrow-line-up` |
| Stash | `archive` |
| Branch, current branch | `git-branch`, `check` |
| Explorer / Console / Settings | `folder-open` / `terminal-window` / `sliders-horizontal` |
| Sidebar: Local Changes / All Commits | `git-diff` / `git-commit` |
| Sidebar: Remotes / Tags / Stashes / Submodules | `cloud` / `tag` / `archive` / `package` |
| Branch marks: pin, filter, hide | `push-pin`, `funnel`, `eye-slash` |
| Tree | `caret-right` / `caret-down`, `folder` / `folder-open`, `file` |
| Stage / unstage | `plus` / `minus` |
| Merge | `git-merge` |
| List vs tree view | `list` / `tree-structure` |
| Search / filter | `magnifying-glass` / `funnel` |
| Copy, delete | `copy`, `trash` |
| Notifications | `check-circle`, `warning`, `x-circle`, `info` |
| Theme | `sun`, `moon`, `monitor` |

File status uses the letter, not an icon; in the folder tree the letters keep one column at the left
edge and only icons and names are indented. Every icon-only button has a tooltip.

## 9. Motion

Almost none. Use the theme motion tokens, never literals.

| What | Duration |
| --- | --- |
| Hover, selection, focus, tab switch, live list updates | 0 (instant) |
| Menus, popovers, tooltips (fade only, no slide) | `duration_fast` (120 ms) |
| Sidebar collapse, tree expand, dialog fade, notification in/out | `duration_normal` (180 ms) |
| Spinner | library default; shown only after 150 ms |

No bounce, no scale, no skeleton shimmer, no animated graph. Tooltips appear after the library default
delay. Respect "reduce motion" by setting all of the above to 0.

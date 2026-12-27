# Tenon design system

Calm, dense, neutral. One accent (teal: L #0f7a6f, D #14877a, ring D #3cc2b0). No gradients, no decorative shadows; regions are separated by
1px hairlines and three surface tones. Theme file: `crates/tenon-kit/themes/tenon.json` ("Tenon Light", "Tenon Dark"); "System"
follows the OS appearance and picks one of the two. Every color in UI code comes from `cx.theme()` or from
the Tenon token table in section 5; no hex literals at call sites.

## 1. Base units

`tenon.json` sets `font.size: 15`, `mono_font.size: 13`, `radius: 4`, `radius.lg: 10`, `shadow: false`.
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
commit subject; 600 (`font_semibold`) for ref badges, the commit subject in the details pane and dialog
titles. No bold in lists otherwise. No uppercase except the details-pane field labels (AUTHOR, SHA).
Mono only for: diff text, SHAs, hunk headers, paths inside error details. File names and branch names stay
in the UI font.

## 2. Window layout

```
+--------------------------------------------------------------------------------+
| TitleBar: [File View Repository Window Help]   Tenon   [Update] [theme] [- [] x] |
| Tabs h_8: [os repo x] [os repo] [os repo] [+] ...................................... |
| Header:   [|] [Sync ^1 v][v]   [ Local Changes 3 | All Commits ]   [Open in v][settings] |
+-------------+------------------------------------------------------------------+
| [branch     | Content (Local Changes or All Commits)                           |
|  card]      |                                                                  |
| Sidebar     |                                                                  |
+-------------+------------------------------------------------------------------+
| StatusBar h_6: backend (Windows / WSL: Ubuntu) . (o) Live . watch problem . running op |
+--------------------------------------------------------------------------------+
```

- **Title bar** (`TitleBar`, `title_bar` bg, bottom hairline `title_bar_border`):
  the menu bar on the left (`AppMenuBar`, every item an action with its shortcut), "Tenon" centered, the
  update badge, the theme toggle and the window buttons on the right. The empty area stays a drag
  region. Minimum window 960 x 600.
- **Tabs** (a row of their own, `h_8`): as wide as their title (7 to 15rem), left-aligned, "+" right
  after the last one. Each starts with where the repository lives: the Linux logo for WSL, the Windows
  logo otherwise (`primary` on the active tab). Inactive `tab_foreground` on transparent, active
  `tab_active` bg + `tab_active_foreground` and a 2px `primary` line along its top edge; a 6px dot marks
  uncommitted changes in the same trailing slot as the close `x` (xsmall ghost), which replaces it on
  hover, so titles never shift;
  the tooltip is the full path. Drag to reorder (an accent bar marks the drop side); right-click for the
  tab menu; "+" opens the Start page.
- **Header** (under the tabs, belongs to the active repository, `h(2.25rem)`, bottom hairline):
  the sidebar toggle (`sidebar-simple`, ghost, selected while the sidebar shows; View > Hide sidebar,
  Ctrl+B), the **branch picker**, **Fetch**, then **Sync** and its caret as one split button (`h_6`, hairline, a 1px divider). Sync names what a click
  does, with its icon and count: Push 3 when ahead, Pull 2 when behind, Publish for a new branch, Add
  remote… in a repository without one, Pull otherwise; it cancels while one runs. The caret's menu has
  Pull, Push (with their ↓n / ↑n hints) and Stash changes, with their shortcuts. Center: the view switcher, a segmented control (`muted` track, the selected segment on
  `background` with `shadow_xs`, the Local Changes count as a pill, `primary` when selected). Right, as one
  joined group: **Open in ▾** (`app-window` icon, label, caret; File Explorer and Terminal with their
  shortcuts, then the installed editors with a `code` icon) and the repository settings (`wrench`).
- **Branch picker** (the branch name in the header): a popover, `width::POPOVER_WIDE`, drawn with the
  palette's frame. The search field has the focus. At rest: Recent (the current branch with a check,
  then up to five that were checked out lately) and All branches, with ahead / behind chips at the
  right. While searching: local matches, remote branches without a local one, and last `Create “x”` with
  where it starts, so Enter creates a name nothing matches. `New branch…` stays at the bottom.
- **Bisect band:** while a `git bisect` runs, a band (`h_9`, `warning` at 8% behind, `bug-beetle`
  icon) sits over the active view with Good, Bad, Skip (outline, small) and Stop (ghost).
- **Sidebar** (`sidebar` bg, right hairline `sidebar_border`): default `w_64`, min `w_48`, max `w_96`,
  resizable, collapsible from the header's sidebar toggle. Top: the **branch card** (`radius_lg`, hairline,
  `background`): the branch icon on a `primary` tint, the branch name `font_semibold`, the upstream and
  ahead (`success`) / behind (`warning`) chips; a click opens the branch menu, as wide as the card and at
  most 20rem tall (switch branch, New branch, Git Flow). Then the filter input (`small`, magnifier
  prefix) and the sections Branches, Remotes, Tags, Stashes, Submodules as a tree with the same indent
  guides as Local Changes. Other branches show ahead/behind as the same chips; the head branch does not
  (the card shows it). An empty section is dimmed.
- **Status bar** (`status_bar` bg, top hairline): `text_xs`, `muted_foreground`, `px_2`, `gap_3`. While
  the repository is watched it shows **Live** after the location (with its Linux or Windows logo): an 8px `success` dot that
  lights up and glows for 0.7 s whenever a change arrives. "Last fetch: …" sits at the right end. On the
  Start page it counts the repositories known. This is where `watch_error` shows instead (warning icon +
  text in `warning`), never as a banner over content.
- Panes are resizable with a 1px hairline handle (hit area `w_1`, turns `ring` color on hover/drag).
  Persist splits per window.

### Local Changes

`[ file column 22rem (min 16rem, max 40rem): lists | diff (flex), commit box ]`

- File column: **Unstaged** above **Staged**, 50/50 by default, resizable. While nothing is staged the
  Staged pane folds to its header at the bottom. Each has a pane header (`h_7`, so its hairline meets
  the diff header's) with title, count, and one labelled action on the right (`Stage all` / `Unstage
  all`, `Button::ghost().xsmall()`, only when there is something to move; while files conflict
  `Stage resolved` stands in its place). View toggle flat list / tree lives in the header overflow menu.
- File row (`h_6`, `pl_2`, `pr_3p5` so the scrollbar never covers the end):
  `[indent guides] [caret slot w_4] [file icon] name  dir(flat view only)  [+/-] [status badge]`.
  The status badge is the letter on a 16% tint of its status color, `min_w_5`, radius 4px, last in the
  row. Hover shows the `+` / `-` button before it (also on the selected row, so it never depends on hover
  alone; Enter/Space does the same). Delete in the Unstaged list asks to discard the selected files,
  leaving out those in conflict.
- Tree view: one `w_4` column per level with a 1px `border` line down its middle, under the caret of the
  folder above. Folder rows have a caret that closes them, the folder icon (open or closed), the name
  and the number of changed files inside in the badges' column. A folder whose only child is a folder
  shares its line with it (`crates/tenon`), as in editors (`changes::compact_folders`).
- Right side: diff header (`h_7`: path, mono off; on the right three groups split by 1px dividers:
  the line actions, previous/next change, then **View** (a menu: ignore whitespace, entire file, wrap,
  context lines) and a unified | side by side segment), then the diff. The hunk
  under the pointer gets its buttons at the diff's right edge.
- Commit box, under the diff over its whole width (top hairline, `p_2`): one card (`input` border, one
  focus ring for all of it). Folded it is one row: subject (`small`, a character count, `warning` over 50,
  `danger` over 72, and recent messages at its end), Write (AI) and `Commit`,
  `Button::primary().small()`. A click in the subject, Enter or text opens it upwards: subject in 600,
  description (3 rows, grows to 8), then a row with the `Amend` checkbox and the same buttons, which do
  not move. Empty, it folds when a file is clicked or Esc is pressed. Notifications stay above it.
  The button's label says what goes in (`Commit 2 files`, `Commit all (3)`, `Amend commit`);
  its caret has Commit and push. At 40% while it cannot commit (the tooltip says why). This is the only
  primary button in the main window. F6 goes through the lists, the diff, then the subject.

### All Commits

`[ commit list (55%) / details (45%) ]`, vertical split, both `background`.

| Column | Width | Style |
| --- | --- | --- |
| Graph | auto: lanes x 0.875rem + `px_2`, max 12rem | section 5 |
| Message | flex, `min_w_0` | ref badges first, then subject `text_sm`, truncated |
| Author | 10rem | `text_sm`, `muted_foreground`; 16px avatar slot (avatars are rounded squares, radius 30%) |
| SHA | 4.5rem | mono, `text_xs`, `muted_foreground`, 7 chars |
| Date | 8.5rem | `text_sm`, `muted_foreground`, right aligned: "Today 14:25", "Yesterday 09:10", "Dec 11", then the full date; the exact time in a tooltip |

No header row and no row separators (`table.row.border` is transparent). Uncommitted changes appear as a
synthetic first row with a hollow dot and, on hover or when selected, a "Show Local Changes" button.
List avatars are drawn at 80% opacity. Details pane, one panel without tabs:
`[ commit summary ]` over the whole width, under it `[ files 24rem | the selected file's diff or content ]`.
The summary: a 36px avatar, the subject (`text_base` `font_semibold`, wraps) with the ref badges after it
(three, then `+N`), then one `text_xs` line with the author, email and date, the SHA (12 chars, copy
button), the parent(s) (a single one with its subject) and the committer when that is someone else. When
there is more (a body, more refs, a very long subject) a ghost button "Show message" / "Hide message"
sits at the right, and a click anywhere on the summary does the same. The open body (`text_sm`, aligned
with the subject) scrolls past 40% of the height. Open or closed is one setting for all commits and
repositories, closed by default, so message and files never compete for one column and no divider is needed.
The files column has a bar with a segmented switch, "N files changed" (the changed files, list or tree, the
selected one's diff on the right) or "All files" (the commit's tree, the selected file's content), and
the list/tree toggle. File rows use the same tree style as Local Changes, folders close with a caret.

### Other surfaces

- **Menus**: sentence case everywhere ("New branch…", "Open in File Explorer"); proper names and view
  names keep their capitals. A menu either gives every item an icon or none (the commit menu has them
  all); what can throw work away (Reset) comes last, its destructive choice in `danger`.
- **Command palette** (Ctrl+K): 40rem wide, 18% from the top of the window. In a repository's tab the
  commands come first, with their shortcuts at the right; repositories show their environment's logo
  and their parent folder (the Linux path for WSL). Before anything is typed only six repositories are
  listed. It has every command of the menu bar; those not among the everyday ones show once something is
  typed. The section with the better match comes first, and a typed or pasted path offers to open that
  folder. A `text_xs` hint band at the bottom.
- **Keyboard shortcuts** (F1, Help): one list grouped by menu, then by view, read from the key bindings.
- **Start page**: centered, at most 1100px. The repository glyph (`book-bookmark`) on a `primary` tint,
  the name with Open (`primary`, medium), File Explorer and terminal buttons beside it, and the path
  with its environment's logo. Then a strip of tiles (branch with ahead/behind chips, uncommitted files,
  commits, first and last commit), the remotes, and a segmented Summary | Statistics switch. List rows
  and source folders carry their environment's logo. On the left, groups (by name) come first, then
  Recent, then each source folder as a tree of the folders between it and its repositories (`folder`
  icon, muted, 18px per level). A repository's own name replaces its folder's, and its color label is a
  `size_2` dot after the name (red, orange, yellow, green, blue, purple). Recent repositories that were
  not found fold into one row at the end of the list, with Show and Remove from the list (which offers
  Undo); a filter opens it. The first repository that is still there starts selected.
- **SSH keys** dialog: a segmented switch of places (Windows, then each WSL distribution in use), the
  keys as rows in one hairline card (`key` icon, file name, kind and comment muted, an outline Copy),
  then a New key row (comment input, primary Generate key) and a link to GitHub's SSH settings.
- **Dialogs**: field labels `text_xs`, medium, `muted_foreground` (`dialogs::labeled`); inputs and
  pickers medium. A branch shown in a form is a pill like a ref badge. Force push turns the action
  `danger`. Preferences open with focus on the selected tab, so no field shows a focus ring.

## 3. Rows, headers, controls

| Element | Height | Padding | Notes |
| --- | --- | --- | --- |
| File row, tree row, sidebar row, menu item | `h_6` (22.5px) | `px_2`, `gap_1p5` | |
| Commit row | `h_7` (26.25px) | `px_2` | |
| Diff line | 1.25rem line height (18.75px) at mono 13 | gutter `px_2` | |
| Pane header | `h_7` | `px_2` | `text_xs` `font_medium` `muted_foreground`, bottom hairline, `background` |
| Sidebar section header | `h_6`, `mt_2` | `px_2` | `text_xs` `font_medium` `muted_foreground`, chevron left, no bg |
| Header button | `small` (`h_6`) | | icon `size_4` |
| In-pane icon button | `xsmall` (`h_5`) | | icon `size_3p5` |
| Dialog buttons, dialog inputs | `medium` (`h_8`) | | |
| Filter / commit subject input | `small` (`h_6`) | | |

Rows are full-bleed rectangles (no rounded "pills", no side margins) in lists and tables; sidebar rows are
inset `mx_1` with `rounded(radius)`. Icons in a fixed `size_4` slot so labels align. Radius: 4 for controls
and status badges (ref badges are pills), 10 (`radius_lg`) for dialogs, popovers and the branch card, 0 for panes.

## 4. Surface and color rules

Three tones only, set far enough apart that each region reads at a glance: the chrome
darkest, the sidebar lifted off the content in Dark (in Light, greyer than the white content):

| Surface | Token | Light | Dark |
| --- | --- | --- | --- |
| Chrome: title bar, tab strip, status bar | `title_bar`, `tab_bar`, `status_bar` | #e9eaee | #111215 |
| Sidebar, list heads, group boxes | `sidebar`, `list_head`, `group_box` | #f3f4f6 | #222428 |
| Content: lists, diff, details, toolbar | `background`, `list`, `table`, editor bg | #ffffff | #1c1d21 |
| Floating: menus, popovers, dialogs | `popover` | #ffffff | #27292e |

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
color). The letter sits on a 16% tint of its color at the end of the row (see Local Changes); never a
solid fill.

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
| `diff_modified_line` (a line changed in place) | #986c081a | #d9b15c1f |
| `diff_modified_word` | #986c0840 | #d9b15c47 |
| `diff_conflict_line` | #c2621b1a | #e0915a1f |

These are `TenonColors` fields of the same names; `tenon_kit::code::DiffColors` reads them.

**Neutral fills** (in Dark, `muted`, `popover` and `secondary` are one color, #27292e, so a `muted`
fill disappears in a dialog, menu, toast or popover card):

| Token | Light | Dark | Use |
| --- | --- | --- | --- |
| `well` | #1d1e2212 | #dfe0e40f | tracks (segmented, meter), code blocks, quiet badges and chips, neutral icon tiles |
| `band` | #1d1e2208 | #dfe0e40d | a dialog's footer band, the palette's hint band |

Both are the foreground at a low alpha, so they read on every surface: on `background` the well
matches `muted`. Hovers inside popovers and cards use `list_hover`, not `muted`.

Syntax colors keep running on added/removed lines (the palette in `tenon.json` is desaturated for that).
Word highlights get `rounded(px(2))`. Gutter: old/new line numbers `text_xs` mono, right-aligned, one
hairline `border` between gutter and code.

**Ref badges**: `h_4`+2px (about 17px) tall, pill-shaped (`rounded_full`, `px_2`), `text_xs` `font_semibold`,
icon `size_3`, `gap_1`, 1px border. At most 3 per row, then a neutral `+N` badge.

| Ref | Icon | Text and icon | Background | Border |
| --- | --- | --- | --- | --- |
| HEAD / current branch | `check` | `primary_foreground` | `head_badge` #0d665c (both modes) | none |
| Local branch | `git-branch` | `branch_badge` (L #1f55c2, D #8db1f7) | its color at 10% (L) / 16% (D) | its color at 38% |
| Remote branch | `cloud` | `branch_badge` | as a local branch | as a local branch |
| Tag | `tag` | `tag_badge` (L #7f5a05, D #dcb565) | its color at 10% / 16% | its color at 38% |
| Stash | `archive` | `stash_badge` (L #6943b0, D #a78bdb) | its color at 10% / 16% | its color at 38% |

Tags and stashes color only their icon (2026-12-09 review: the yellow frame read as a second accent and
the yellow text on yellow was under 4.5:1 in Light). 2026-12-11: white on `primary` was 4.4:1 in Dark
and muted remote text read poorly at `text_xs`, so HEAD got the darker `head_badge` (6.8:1) and remote
badges full `foreground`. The `muted` fill was hardly distinguishable from the row (1.2:1 in Dark), so
badges got their own lighter fill and border, and semibold text. Remote badges took the same fill: a transparent pill read as disabled.
2026-12-15: the gray pills still melted into hovered and selected rows (in Light the fill was the
row's own gray), so each kind now has its color: the label in it, on a translucent tint of it that
reads the same on any row. The tag color is darker than before in Light to stay above 4.5:1 on its
tint; HEAD stays the only filled badge.

A local branch and its in-sync remote merge into one badge (branch icon + cloud icon), to keep
labels compact. HEAD is the only filled badge on screen.

**Commit graph lanes** (assigned by lane index mod 8; lane 0 is always the first color):

| # | Light | Dark | Theme key |
| --- | --- | --- | --- |
| 0 | #0f7a6f | #3cc2b0 | the accent (teal) |
| 1 | #2f6bde | #6ea0f5 | `blue` |
| 2 | #986c08 | #d9b15c | `yellow` |
| 3 | #7b56c2 | #a78bdb | `magenta` |
| 4 | #2d8a50 | #6fbf8b | `green` |
| 5 | #c9463f | #e07a75 | `red` |
| 6 | #c2621b | #e0915a | own `graph_orange` |
| 7 | #b8508a | #d488b0 | own `graph_pink` |

Lane pitch 0.875rem; stroke 1.5px. Commit nodes are small squares with 1.5px corners, Tenon's tenon:
9px filled, a merge commit a 9px frame with `background` fill; HEAD gets a 15px frame around its node
in its lane color. Curves are quarter arcs with
radius = half the row height, no diagonals. Rows outside the active branch filter draw at 45% opacity.
In the kit (`tenon_kit::git::GraphCell`) these sizes follow the zoom like everything else: the pixel
values are at 100% and scale with the window's rem.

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

- Sidebar: the active view/branch row uses `sidebar_accent` + `font_medium` (neutral grey);
  it switches to `list_active` only while the sidebar has keyboard focus.
- There is no saturated solid-accent row; selection is a tint so status letters, badges and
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
  row height. While a fetch, pull or push runs, Sync shows a spinner and its click cancels. Never a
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
  one frame (`ui/dialogs.rs`), a soft card: a 40px rounded tile with the action's icon in `primary` on
  a 14% `primary` tint, next to a large bold title (`text_lg`) with a one-line hint under it (`heading_with`;
  confirmations use `heading` without the tile), width 520 (zoomed), each label above its field, then a
  full-width footer band (`bar`: the `band` token of section 5, hairline on top, rounded bottom corners) with Cancel (ghost)
  and the action last at the right (off until the input is valid; `danger` for destructive ones). Views shown in a dialog (Compare, the
  update notes) keep a plain title.
- Preferences (`ModalShell`, 760 wide, 560 tall) is one modal. The header holds the title, the muted
  "Changes apply at once" and the close button. On the left, `SettingsNav`: the search with its
  `Ctrl F` hint, then General, Appearance, Git and AI, and under a divider the open repository's page;
  under 640 px it is an icon rail. The page scrolls on its right and every move starts at the top.
  A page is a title and groups of hairline-separated rows under small muted titles, with no cards,
  icon tiles or page hints. A row is the name, one short line of help only where the name does not
  say enough, and the control on the right (under the name when both do not fit): switches, selects,
  segmented controls, a stepper; a value with a chevron opens a subpage, which slides in under a back
  button naming its parent. A page with one kind of setting needs no group title.
  - **General**: language, source folders. **Appearance**: theme, layout, code and diffs, history,
    avatars. **Git**: identity, pull and fetch, custom commands and hosting services, the git program.
  - **AI** reads in this order: the switch; the provider (radio rows until one is chosen, then one
    row with its connection state as a `StatusDot` and a menu, followed by only what that provider
    needs: server, key, model, consent); how messages are written; privacy and cost. With AI off only
    the switch and Privacy show; a search reveals the rest. Fixed lists (never-sent patterns,
    instruction files) sit in folds on the Privacy subpage, under the settings one can change.
  - Typing in the search replaces the page with the matches, grouped under breadcrumb headers with a
    Show link. The repository's page starts with its path in mono and says it overrides the others.
    Only the language waits for a restart, and a strip along the bottom says so until it happens or
    is put off.

## 8. Icons (Phosphor, regular weight)

Since 2026-12-10 the icons are Phosphor's (MIT), vendored one by one under `crates/tenon-kit/assets/icons/`
(`scripts/fetch-icons.sh NAME…` adds one); the kit's `build.rs` turns the folder into the `Ph` enum
(`tenon_kit::icons`), and gpui-kit's own icons (chevrons, checks, close, search) are mapped to Phosphor
by the kit's asset source.

Size `size_4` in the sidebar and the header, `size_3p5` in rows and xsmall buttons, `size_3`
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

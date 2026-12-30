# Tenon roadmap

Goal: a complete desktop git client for daily work, with WSL repositories as fast and live as Windows ones.

- There is no separate MVP: the whole everyday workflow is in scope.
- The prototype that proves the architecture is done (see "Status" in `CLAUDE.md`).
- The user's source folder is a folder in WSL (`\\wsl.localhost\Ubuntu\home\<user>\development\`). Almost every repository goes through WSL, so the agent path is the main path, not an edge case.

## Layout

Tenon's own layout (since 2026-12-11, see `docs/DESIGN.md`).

- **Top:** repository tabs as wide as their names, each with the Linux or Windows logo of where it lives.
  - Under the tabs sits the repository's header:
    - Sync with ahead/behind, and a menu with Fetch, Pull, Push, Stash Changes.
    - The Local Changes | All Commits switcher.
    - The sidebar toggle.
    - Open in ▾ (File Explorer, a terminal, installed editors).
    - The repository settings.
- **Sidebar:**
  - The branch card: current branch, upstream, ahead/behind. A click switches or creates branches.
  - A filter box.
  - Then Branches, Remotes, Tags, Stashes, Submodules.
- **Main area**, two modes:
  - *Local Changes:*
    - Unstaged and Staged lists (a compact folder tree or a flat list).
    - The diff of the selected file.
    - The commit box under the diff (subject, description, Amend, Commit and push), one row until there is a message.
  - *All Commits:*
    - The commit list with graph.
    - Below it one panel: the commit and its files on the left, the selected file's diff (or content, under "All files") on the right.
- **Status bar:** the place (Windows, WSL: distro) and the Live dot that lights up on every change.
- **Shortcuts** as in other git clients and browsers:

  | Keys | Action |
  | --- | --- |
  | Ctrl+T | New tab |
  | Ctrl+W | Close tab |
  | Ctrl+Shift+T | Reopen tab |
  | Ctrl+O | Open |
  | Ctrl+K (or Ctrl+P) | Command palette |
  | Ctrl+, | Preferences |
  | Ctrl+1, Ctrl+2, Ctrl+3 | Local Changes, All Commits, References |
  | F1 | Every shortcut |
  | Delete | Discard the selected files (Unstaged list) or lines (diff), after asking |
  | Ctrl+Shift+B | New branch |
  | F2 | Rename |

## Status (2026-12-11)

Milestones M0 to M8 are done:

- The foundations.
- The app shell.
- Local Changes.
- History.
- Branches and remotes.
- History tools.
- Advanced operations.
- Preferences and distribution.
- The first round of the user's UI feedback after using the releases (M8).

The details are in the git history (`git log --grep "M8 step"` for the feedback round). In short:

### Shell

- A menu bar in the title bar, repository tabs on their own row, the repository header with Sync and the view switcher, the branch card, Local Changes and All Commits.
- Tabs:
  - Restored, and reordered by dragging.
  - Show their full path on hover, have a menu, and reopen with Ctrl+Shift+T.
  - Each repository opens on the page it was left on.
  - They take their repository's color and gather in groups (the Start page's groups) behind a colored chip.
  - The chip collapses and expands the group, and renames, recolors, ungroups or closes it.
- "+" and Ctrl+T open the Start page (recent and found repositories, an overview and statistics).
- Repository > Measure performance:
  - Times status, branches, history, a diff and a live update.
  - Shows the repository's size and watch usage.
  - Suggests fixes: git gc, untracked cache, manyFiles, fsmonitor, the inotify limit.
- Also: the command palette (Ctrl+K), UI zoom (Ctrl+= / Ctrl+- / Ctrl+0), system folder pickers, scrollbars on every pane, Phosphor icons, Help > About Tenon.

### Local Changes

- Flat list or folder tree.
- Hunk and line staging.
- A snapping Unstaged/Staged divider.
- Ctrl/Shift selection.
- Commit box with Amend and recent messages.
- Stashing selected files.
- Git LFS track and lock.
- The conflict editor (`merge.rs` + `ui/merge_view.rs`):
  - Three columns like an IDE's merge tool: yours, the result and theirs, lined up and scrolled together.
  - Take, append or leave out each side.
  - Edit the result by hand.
  - Picks are kept per file.
  - "Stage resolved" stages every file whose conflicts are all picked or whose markers are gone.

### History

- Paged log with the graph.
- Search with highlighted matches.
- The commit on one panel: a summary over the whole width (avatar, subject, refs, author, SHA, parents), the changed files or all files, the selected file's diff or content.
  - The rest of the message opens under the summary with a click and stays open for the next commits.
- Blame and file history.
- Comparing commits.
- The commit menu: refs as submenus, interactive rebase quick actions.

### One diff component

One component serves every diff.

- Previous/next change, whitespace, context lines, entire file, wrap, side by side, +/− marks.
- Tree-sitter highlighting (every grammar gpui-kit ships).
- The same toolbar everywhere (View menu, unified | side by side).

### File previews (2026-12-12)

Files with a preview of their own switch between the text diff and the preview.

- `preview/` holds the GPUI-free readers, `ui/preview/` the views.
- Sides come from `Backend::diff_sides`, which reads at most 10 MB per side.
- Previews:
  - **Images, sprite sheets and Aseprite:** side by side, swiped, faded or as a difference; also from Git LFS. SVG pictures go over their text diff.
    - Smart fit enlarges small pixel sprites to crisp integer multiples (`2x`–`8x`) and keeps extreme aspect-ratio strips readable; crisp nearest-neighbor scaling, optional 1px pixel grid (400%+), switchable backdrops (checkerboard, light checkerboard, solid dark/light/neutral), drag-to-pan, Shift+wheel horizontal scroll, synchronized side-by-side scrolling and jump-to-change.
    - Sprite sheets (`preview/spritesheet.rs`): automatic frame-size detection via divisors, transparent gutters and periodic alpha correlation; wraps strips into a contact-sheet **Grid** by default and plays synchronized before/after frames in **Animate** mode with FPS selection and changed-frame jumping.
    - Aseprite (`preview/aseprite.rs`): pure-Rust decoder for `.aseprite` and `.ase` files (RGBA, grayscale and indexed palettes, group visibility, linked and compressed cels, blend modes, frame durations and animation tags).
  - **Markdown:** rendered, with before and after scrolled together.
    - HTML blocks with pictures (a centered logo, a row of badges, a `<picture>` per theme) are drawn by Tenon (`preview/html.rs`), since the renderer stacks their pictures and ignores `align`.
    - Pictures on the web come through the system curl into a cache.
  - **JSON, YAML, TOML:** as changed keys.
  - **CSV, TSV:** as a table of changed rows, aligned with patience diff so one inserted row does not shift the rest.
  - **Lockfiles:** as package changes, direct dependencies first, major upgrades marked.
    - Formats: Cargo, npm, Bun, pnpm, Yarn, Go, Bundler, Composer, Poetry, uv.
  - **Git facts:** what git says about the file: mode changes, symlink targets, LFS objects, a submodule's commits.
  - **Binary files:** a card, plus archive contents and a hex view.
    - Card: kind, size change, PDF pages and title, font names and a sample.
    - Media: audio and video duration, resolution, frame rate and codecs, from MP4/MOV, Matroska/WebM, WAV, MP3, FLAC and Ogg headers.
    - Archive contents: zip, tar, tar.gz.
    - Hex view: the differing rows.
  - **Jupyter notebooks:** cell by cell, matched by cell id, with or without outputs.
- Not done: media larger than 10 MB gets no card yet. That needs a backend call that reads only the head and tail of a file.

### First start (2026-12-13)

With nothing to restore (no recent repositories, no tabs) the window opens on a welcome screen, shown once (`ui/welcome.rs`, `Settings::welcomed`).

- A greeting with the choices (open, clone, open one in WSL on Windows, skip), next to a commit graph drawn in the theme's colors.
- Then git's `user.name` and `user.email`, with a preview of a commit row.
  - They are filled from the global config and saved there only when changed.
- While there is no repository to list, the Start page shows three cards: clone, create, add an existing one.
- A folder dropped onto the window opens as a repository.
  - Dropping a folder was not tried (the dev tools cannot drag from outside the window).

### Design review round (2026-12-11)

A UI review of every panel was carried out.

- Done:
  - Sync names its action.
  - Relative commit dates.
  - A compact commit header.
  - A folding Staged pane.
  - The palette with commands first, and shortcuts.
  - The Start page's stat strip.
  - Sentence-case menus.
  - Muted dialog labels.
  - The status bar's last fetch.
- Left as they are:
  - The kit's fixed popover ring color in Dark.
  - The hunk header text (the kit's line-count variant is not translated).
  - Instant-apply Preferences.
  - Branch and dirty marks on the Start page's recent list (each needs a status read per repository).
  - A filter in the branch card's menu.

### Branches and remotes

- Operations: checkout, branch (New branch dialog), tag, rename, delete, merge, rebase, cherry-pick, revert, reset.
- Fetch, pull and push dialogs with progress, cancel and credential prompts; automatic fetch.
  - Percentages follow the bytes moved, not git's count of objects: pushes, and everything git-lfs sends or fetches. A fetch or clone shows the bytes and the speed, and no percentage while one large object arrives (its size is not known). See `tenon-git/src/progress.rs`.
- Upstreams, and fast-forward without checkout (the checked-out branch uses `merge --ff-only`).
- Branches and tags that no remote has are faded, with a crossed-out cloud.
  - Tags come from `git ls-remote --tags` after each fetch, pull or push.
  - They are kept in `.git/tenon-remote-tags`.
- Pin, filter and hide branches.
- Drag a branch onto another to merge or rebase, or onto a remote to push.
- Pull request and web links, also for hosting services on custom servers.

### Working with coding agents

- **Worktrees overview** (View menu, the sidebar's Worktrees header, Ctrl+Shift+W; `Backend::worktrees`):
  - Lists every worktree with its branch, changed files, lines added and removed in tracked files, ahead and behind, and last commit.
  - Line counts come from `git diff HEAD --numstat` with `GIT_OPTIONAL_LOCKS=0`: one process per worktree with changes, ~5 ms each on ext4.
  - It is read again every 1.5 s while it is open.
- **Checkpoints** (the toolbar's Checkpoint button; `Backend::checkpoint` and `Backend::snapshot`):
  - Saves the worktree's files, untracked ones included, as a commit under `refs/worktree/tenon/checkpoint` through a private index.
  - "Changes since the checkpoint" diffs it against a fresh snapshot.
  - The button counts the files changed since, after every status or file change, one count at a time.
    - The count uses `Backend::checkpoint_changes`, which writes its snapshot tree into a scratch object directory it deletes.
- **Requests from the command line** (`tenon [REPO] --commit REV` or `--diff FROM[..TO]`; `src/handoff.rs`):
  - A window that is already open shows it.
  - On Windows an absolute Linux path becomes `\\wsl.localhost\<distro>\...`, or `C:\...` for `/mnt/c/...`, when `WSL_DISTRO_NAME` reaches the process through `WSLENV`.
- **Arranging tabs from the command line** (`tenon tabs`, `tenon group …`, `tenon close …`; `src/control.rs`, [`COMMAND_LINE.md`](COMMAND_LINE.md)):
  - An open window carries it out without coming to the front and answers with the new state; without one the saved settings change.
- Missing:
  - The overview's line counts leave out untracked files.
  - Without `WSL_DISTRO_NAME` in `WSLENV`, a Linux path given to the Windows executable from a folder outside WSL is not translated (use `wslpath -w`).

### More git

- Stashes.
- Worktrees:
  - Add, switch to (in the same tab or open in another), move, lock and unlock, remove.
  - A linked worktree's tab has a band naming its main repository.
  - Prune the ones whose folder is gone; they are listed as missing.
- Submodules: add, update, sync, remove, open.
- Patches, git-flow, Git LFS, custom commands.
- Bisect: mark commits by hand from the band or a commit's menu, or let a command decide each step with `git bisect run`.
- The repository's own git config: identity and every other entry of `.git/config` (edit, add, remove).
- The global identity per place (Windows and each WSL distribution).

### Feedback

- Failed git commands are read into a reason (`GitFailure`) and shown as "what happened, what to do" notifications.
- Notifications stack like Sonner's.
- Dialogs share one frame: a large title with a hint, labels above the fields, Cancel, then the action (off until the input is valid).

### Avatars

- Gravatar (optional, only a hash is sent), a generated DiceBear picture in a chosen style, or initials.
- A click on a generated avatar picks another.

### Preferences and distribution

- **Preferences**, in sections General, Appearance, Git, AI (custom commands and hosting services are under Git):
  - Language, theme (Light, Dark, System), code font size, date and time format, sidebar counts, commit order.
  - Automatic fetch, source folders, custom commands, hosting services.
- **Distribution:** per-user install (`--install`), updates from GitHub Releases with notes, CI on Linux and Windows, English and Turkish.

## Planned UI work (2026-12-14)

### The diff header toolbar (done 2026-12-16)

- One toolbar above every diff: named stage buttons in Local Changes ("Stage file" or "Stage N lines", "Discard…", "Unstage file"), change arrows with a "2 / 5" position (`ChangeNav`, F7 and Shift+F7 now move between runs of changed lines, not hunks), a layout switch that drops its words below 700 px of the pane and moves into the Options popover below 440 px, an Options popover (whitespace, entire file, wrapping, a context stepper) and a `···` menu (file history, blame, open, copy path, show in the file manager). What cannot apply is left out (no stage buttons in History or Compare, nothing but the file buttons for a binary file or image). The pane's width is measured from the header (`DiffKeys::set_header_width`); GPUI-free choices are in `src/diff_toolbar.rs`.
- Kit: `ChangeNav`, `StageGroup`, `OptionsPanel` and `OptionRow`, `Segmented::labels`.
- Not done: the Ctrl+Alt shortcuts of the demo (Ctrl+Alt is AltGr on many layouts), an accent edge on the current change (the line cursor's selection marks it), the options count badge and the Reset link.

Ideas from reviewing other git clients, agreed with the user on 2026-12-14. Done in this order, one at a time.

### 1. The git command behind a dialog (done 2026-12-14)

- Pull, Push, New branch, New tag and Interactive rebase show the command lines their choices make under "Will run" (`dialogs::will_run`), with a copy button. The rebase also shows its todo list.
- The lines come from `tenon_git::command_lines`, which uses the same plan the operation runs (`plan_from_options`: operations that need no look at the repository). So what is shown is what runs.
- Operations planned from the repository's state (checkout, discard, unstage) show nothing yet.
- The Merge dialog (2.) gets it when it is built.

### 2. A Merge dialog (done 2026-12-14)

The branch, tag and commit menus, and dropping a branch on another, open `ui/merge_dialog.rs` with the target preselected.

- A searchable picker of local and remote branches, tags and the commit.
- A preview line from `Backend::merge_preview` (`tenon-git/src/merge.rs`):
  - Relation, commit and file counts.
  - Conflicting files, from `git merge-tree --write-tree` run against a scratch object directory so nothing is written. Conflicts are unknown before git 2.38.
  - Git's own message, from `fmt-merge-msg`.
- A segmented choice of `MergeMode`, with a sentence on each: fast-forward when possible, merge commit, fast-forward only, squash.
- The message, "Commit now", `--log` and "Will run".

### 3. Push several branches at once (done 2026-12-14)

- The Push dialog lists the local branches as rows: checkbox, editable remote branch name, what is pending (from `sync::pending`), Track.
- Below the rows: push all tags, force with lease, and "Will run".
- `Operation::Push` takes `branches: Vec<PushBranch>`.
  - One `git push`, with `-u` when all track.
  - Otherwise `git branch --set-upstream-to` runs for the tracking ones after it (this needs the remote's default fetch refspec).

### 4. A fuller status bar (done 2026-12-14)

- Besides the place and the Live dot, it shows:
  - The current branch.
  - "↑ 1 to push" and "↓ 114 to pull".
  - The number of uncommitted changes.
  - When the last fetch was ("last fetch 19 minutes ago").
- Parts that do not apply are hidden. The arrows push and pull when clicked.
- The fetch time is `RefsSnapshot::last_fetch` (the mtime of `FETCH_HEAD`). `sync::summary` gathers it all.
- The bar repaints every 30 s so the age moves.
- The watcher ignores `FETCH_HEAD`, so a fetch from outside Tenon that changes no ref shows its time only at the next refresh.

### 5. Counts on Pull and Push (done 2026-12-14)

Small badges with the number of commits to pull and to push on the Pull and Push buttons (first on the sync button; see 12).

### 6. Search filters (done 2026-12-14)

Chips under History's search box (`ui/history/filters.rs`).

- Hidden until the funnel at the end of the box shows them.
  - Remembered in `ViewOptions::filters_shown`.
  - A dot on the funnel shows while hidden chips still narrow the log.
- Chips:
  - Author: searchable, with counts from `Backend::log_authors`.
  - Branch: replaces the sidebar's filter while set.
  - Time: presets.
  - File type.
  - Path.
  - Match in: message or diff. The diff goes through `git log -S`, which reads every commit's diff.
- Also shown: "N commits · X ms" and the order.
- `LogQuery` gained `authors`, `since`, `until`, `file_types` and `search_in`.
- A filtered list draws its matches on one line, since their parents are mostly not listed.
- Not done: custom dates, the file types a repository actually has, a total count beyond the loaded pages.

### 7. A commit's card on hover (done 2026-12-14)

Resting the pointer on a commit in All Commits shows a card (`ui/history/card.rs`) with its full message, author, date and SHA, without selecting it.

### 8. The command palette, richer (done 2026-12-14)

- "Actions" (with each entry's shortcut) and "Go to" (branches, tags, commits) are two sections one above the other, not side by side.
- Prefixes narrow it to one kind of thing:

  | Prefix | Kind |
  | --- | --- |
  | `>` | command |
  | `b:` | branch |
  | `t:` | tag |
  | `#` | SHA or message |
  | `@` | author (selects their newest commit) |
  | `/` | file (switches to Local Changes) |

- 2026-12-22: it takes every command of the menu bar from the menu itself (`app_menu::commands`), so a new menu item is in it without more work. A typed or pasted path opens that folder; the section with the better match comes first.
- The query is parsed in `palette_query.rs`; the jumps are `ui/repo_view/palette_nav.rs`.

### 9. A References view (done, with gaps)

Local branches, remotes, tags, stashes and worktrees as sortable tables, in tabs with counts.

- Columns: name, tracking with ahead/behind, last commit, author, time, SHA.
- A filter box.
- Clean-up buttons: "Delete merged branches (N)", "Prune stale worktrees (N)".
- Done: `ui/references.rs`, with rows and sorting in `references.rs` and `Backend::ref_details`.
  - It is an entry of the rail (item 12).
  - Branches and Worktrees have the clean-up buttons. The confirmation lists the items and the git commands.
- Not done: keyboard cursor in the tables, resizable columns.

### 10. The Start page's repositories with their state (done 2026-12-14)

The page was laid out again.

- A narrow column on the left: all repositories, the groups, the source folders, then Clone, Open a folder and New repository.
- The list sits in a card beside it, with its order (recently opened or by name), a filter and Rescan.
- Each row has:
  - A tinted initials badge.
  - The name over the path (home as `~`).
  - The branch, in a column of its own.
  - Status chips ("4 changes", "In sync", "↑ 1 ↓ 3", "In a tab"), from `start/row_state.rs`.
  - A chevron to the overview and statistics, which now take the list's place.
- Linked worktrees are indented under their repository with a guide (`RepoOverview::worktrees`).
- Blocks fold.
- A bar at the bottom opens the selected one.

### 11. Diff navigation (partly done 2026-12-14)

- Done: a diff loads with the whole file as context and folds the unchanged stretches into gpui-kit's fold rows.
  - Each fold reads "N unchanged lines", with ↑ / ↓ 20 lines and expand all.
  - `patch.rs` keeps hunk and line staging on the real hunks.
- Not done: the side-by-side connector shapes that tie each change on the left to its place on the right, since the kit's diff does not tell where its rows are drawn.

### 12. A narrow icon bar on the left (done 2026-12-14)

The rail (`repo_view/rail.rs`) sits at the left of a repository, under the toolbar.

- Entries:
  - Changes (with the number of changes), History and Refs switch the view.
  - Worktrees opens the overview.
  - Terminal opens a terminal there.
  - The gear at its bottom opens Preferences. The repository's own settings are in the Repository menu, the tab menu and the command palette.
- It replaces the toolbar's view switcher and its settings button.
- Since 2026-12-16, Preferences > Appearance > Views picks where the views are switched (`DiffPreferences::view_switcher`):
  - Rows at the top of the sidebar (the default).
  - A segmented switch in the toolbar.
  - This rail in a compact form (`RailLayout`).
- With it the toolbar was redone:
  - The current branch is a picker at its left (switch, new branch, git-flow), where the sidebar's branch card was.
  - Fetch, Pull and Push are buttons of their own on the right, with the commits waiting as badges.
  - A menu holds pull options and stash.
  - This replaces the single Sync split button.
  - Since 2026-12-19 the toolbar has, after the branch, a Fetch button of its own and a Sync split button for Pull, Push or Publish (its menu: Pull and Push with what waits, options, stash).
- The tabs were made easier to read as well:
  - A suffix with the folder that tells same-named repositories apart (`tab_titles.rs`).
  - Widths that follow the name.
  - Dimmed narrow tabs for repositories that could not open, with a menu entry that closes them.
  - More contrast.
  - Pinned tabs that stay first as a badge.

### 13. Several refs at once (done 2026-12-14)

The sidebar picks branches, remote branches and tags with Ctrl/Cmd and Shift clicks, Shift+Up/Down and Ctrl+A. Rules are in `ref_selection.rs`; the bar and the bulk menu are in `repo_view/bulk.rs`.

- Delete in one confirmation: unmerged branches are named, the checked-out one is kept, tags optionally go from a remote too.
  - Since 2026-12-30 a single tag's Delete asks too, with a checkbox per remote (`tag_dialog.rs`): remotes first, and the local tag stays when one refuses.
- Push branches (the Push dialog with them checked) or tags.
- Fast-forward.
- Create local branches.
- Compare two.
- Show only, or hide, in History.
- Pin.
- Copy names.
- The Branches header selects merged branches or those whose upstream is gone.

### 14. Huge repositories (done 2026-12-15, tried on the Linux kernel, 1.5M commits)

- History reads the log through a backend session instead of offset pages.
  - `log_start`/`log_next`; the walk runs on its own thread and pauses between chunks (`tenon-backend/src/log_session.rs`).
- It keeps compact rows with lane layout checkpoints (`log_rows.rs`, `ui/history/walk.rs`).
- It shows a "Reading history" banner and a footer.
- The walk is listed in the title bar's task indicator (`ui/tasks.rs`, `workspace/task_pill.rs`), which also lists fetch, pull, push, clone, bisect and bulk actions.
- An author strip (`authors.rs`) sits over the list. `log_authors` now walks with gix and reads authors in parallel.
- The backend says when it writes a commit-graph (`RepoInfo::writing_commit_graph`, `RepoEvent::CommitGraphDone`), and History restarts its walk afterwards.

### 15. The graph engine in History (done 2026-12-15)

Queries without filters no longer walk the log in the window.

- The backend keeps the whole graph (`tenon-graph`, through `tenon-backend/src/graph_session.rs`).
  - Calls: `graph_open`, `graph_rows`, `graph_find`, `graph_close`; event: `RepoEvent::GraphChanged`.
  - It lives in the agent for WSL repositories.
- The list holds only the blocks of rows around the view (`graph_rows.rs`, `ui/history/graph_walk.rs`).
- Refs changes run `Graph::update` in the backend, and the list fetches only what changed in view.
  - A change is taken over once those rows are back, keeping the commit on top of the view where it is.
- Graphs are saved in the cache folder and read back on the next open.
- Filtered queries keep the log session, and so does a repository until its commit-graph file is written.
- Measured through the agent's protocol on the Linux kernel (1.5M commits):

  | Measure | Cold | From the cache | Before |
  | --- | --- | --- | --- |
  | First rows | 11 ms | 2 ms | |
  | Whole graph | 89 ms | 48 ms | 1.6 s cold, 11.6 s |
  | A commit on top shows | 125 ms after the ref moved | | a full re-read of ~10 s |

  - The graph update itself takes 55 ms of those 125 ms.
  - 128 rows per fetch take 2 to 18 ms.

### 16. Preferences, redesigned from scratch (done 2026-12-15)

One modal of a fixed 760 by 560 px (`ui/preferences.rs`, the kit's `ModalShell`); the page on the right scrolls, so the dialog never changes height between tabs.

- A left `SettingsNav`: the search on top (Ctrl+F), General, Appearance, Git, Integrations, AI, and under a divider labelled "This repository" the open repository's own page. Under 640 px of dialog width the nav is an icon rail with tooltips and the search moves above the page.
  - The repository page replaced the separate repository settings dialog. Repository > Settings, the tab menu and the command palette open it.
- Pages are a small title with a hint, then plain groups of hairline separated 38 px `SettingRow`s (no cards, no icon tiles), a description only where it adds something. A switch row toggles from a click anywhere on it (`SettingRow::on_toggle`).
- Subpages slide in with a back button.
- A search across every setting, with breadcrumb headers (`preferences/search.rs`).
- Every change applies at once; only the language waits for a restart.
- With it came **tenon-kit** (`crates/tenon-kit`, 2026-12-15 and 16):
  - The components every screen is built from, each with a story in its gallery.
  - The whole window moved onto them.
  - Appearance > Views picks where Local Changes, History and References are switched: rows at the top of the sidebar (the default), a switch in the toolbar, or a compact rail (`repo_view/rail.rs`).

### 17. The AI panels, redesigned (in progress, 2026-12-16)

- Scope: Preferences > AI, the consent and "What was sent" dialogs, and above all the place where a commit message is generated.
- Aim: writing a message with AI feels part of the commit box rather than added to it.
- Direction picked from the design demos: **A, "Write, then refine"**.
- Done in the commit box:
  - A labeled Write button sits beside Commit, with an arrow for More ways to write: Three options, Rephrase mine (needs text), What was sent, AI settings.
  - While writing, the button becomes Stop, and the line under the fields says "Esc stops". Esc stops it wherever the focus is (a keystroke interceptor held while it runs).
  - After a message is written, chips under it: Shorter, More detail, Other options, Undo; the model, tokens and cost at the end open "What was sent".
  - A subject typed by hand offers one chip: Rewrite in this repository's style.
  - Three options shows every candidate at once as a list; a click takes one.
  - Tried against Claude Code (haiku): Write, Shorter, Undo, Three options and Esc work.
  - Kit pieces: `CommitBox::before_commit`, `AssistChips`, `CandidateList`, `AssistLine::hint`.
- Done in "What was sent" (design direction A, "Summary first, sections folded"):
  - A facts line (provider, ~tokens, characters, time, ~cost), the privacy outcome as three sentences with counts (Show opens the row), then the request in the order it was sent as foldable rows with a ~size and a copy button each: System prompt, Repository style, Recent messages, Staged diff (per file, colored, masked placeholders marked), Task, and Left out and Masked (open when they hold something). One scroll area; Copy the request and Close in the footer, with "Copied" and the character count after a copy.
  - The request is split where it is built (`tenon_ai::request_sections`, from `UserBlock::parts`); the text sent is unchanged and a test compares the sections with what the OpenAI-compatible body carries. Kit pieces: `list::FoldSection`, `feedback::StatusSentence`, `DialogFooter::secondary`, `ScrollArea::track`.
- Missing:
  - The consent dialog is not redesigned yet (Preferences > AI was on 2026-12-27).

### 18. The site and media after the redesigns (done 2026-12-24)

- The demo videos, every screenshot in `docs/images/` and the live refresh GIF were taken again with 0.20.
  - `scripts/video/make.sh hero|tour|shots|gif` makes all of them; the scenes click elements by their label instead of fixed pixels.
  - AI messages in them come from a local stand-in server (`ai_server.py`).
- The site and the README present AI commit messages, the Merge dialog, the Worktrees overview, the branch picker, force push after a rebase and the command palette.
- The site keeps its ruled, dithered design, polished: close crops of the screenshots (`Crop.astro`) instead of whole windows, a menu on small screens, and the section on screen marked in the header.
- Not done: the GitHub Desktop comparison on the site is still the one measured with Tenon 0.9.1.

## Not done yet

The gaps listed after the design review were closed on 2026-12-11:

- View menu options, Open in, Bisect, SSH keys.
- The Repository and File menu items, Copy commit info.
- Per-remote automatic fetch.
- The Start page's names, colors, groups and folder tree.
- GitHub avatars, submodule removal, SVG previews.
- Screen reader names and F6 between panes.

What is left:

### Accessibility

- Done:
  - F6 / Shift+F6 move between the sidebar filter and the active view's panes.
  - The commit list, the Start page, the sidebar's rows (a tree with a cursor) and the diff take the keyboard.
    - The diff has a line cursor, hunk jumps and staging in Local Changes.
  - Controls have screen reader names.
- Missing:
  - Nothing was tried with a real screen reader.
  - The diff's line cursor is not announced (the kit's diff body owns the focused node).
  - A hunk's Stage/Discard buttons show only under the pointer (the keys cover them).
  - Scrolling the cursor into view estimates row heights, so wrapped lines can leave it at the edge.

### AI commit messages (phase 1, 2026-12-15)

- **Preferences > AI** (off by default):
  - Providers, in order: detected Claude Code, Codex and Gemini CLI first; then a Claude API key in the system keychain; then an OpenAI-compatible or local server, with its model picked from the server's list.
  - Default models per provider, each overridable.
  - Consent once per provider.
  - Every privacy rule is listed:
    - Staged changes only.
    - Masking always on.
    - The built-in and the user's never-send patterns.
    - Files named without their diff.
    - "Off for remotes matching".
  - Instructions: global and per repository, plus the repository's own files.
  - The optional `Assisted-by:` trailer.
  - A monthly soft limit, with this month's estimated cost.
- **The commit box:**
  - A Write button beside Commit and refine chips under the message (see 17). Shortcut: Ctrl/Cmd+Shift+M.
  - Text streams into the subject, then the description, with Stop and Undo.
  - Amend describes the amended commit.
  - A footer line (model, time, cost, files left out, values masked) opens "What was sent": the exact request and every rule that removed or masked something.
- **Missing:**
  - A "Test" button for CLIs and keys.
  - The offline secret warning before Commit.
  - CLIs installed only inside WSL.
  - A large-change notice.
  - The eval that should confirm the default models.

### Fewer steps (2026-12-16, see "Act, don't ask")

Still asking or slow:

- Merge from a menu always opens the Merge dialog (running it at once would skip the preview of conflicts).
- A new worktree's path does not follow the branch name typed, and the new worktree does not open.
- Switching to a local branch behind its upstream does not fast-forward it.
- The tag dialog's "Push to origin" does not remember the last choice.
- Dropping a stash has neither a confirmation nor an Undo.

### Accounts

- File > Accounts opens Preferences > Git > Hosting services.
- Signing in to hosting services (tokens for pull requests) is not there, as git's credential helpers cover pushes.

### macOS (started 2026-12-12)

- Done: the window runs natively with local repositories.
  - Native menu bar, Cmd shortcuts, Finder/Terminal.app, editors found as app bundles, login shell environment.
  - Shipped as `Tenon.app` (icon, ad hoc signature, zip and disk image) with in-app updates, CI and release jobs.
  - The dev loop (`run-tenon-macos.sh`).
- Missing: Developer ID signing and notarization, and a review of every screen and dialog on macOS.

### Linux (started 2026-12-13)

- Done: the window builds and runs natively (Wayland and X11) with local repositories.
  - Its own platform texts, the file manager, and a terminal (`$TERMINAL` or the first one found).
  - The login shell's environment.
  - `--install` into `~/.local/bin` with a desktop entry.
  - In-app updates, CI and release jobs (`tenon-<v>-linux-x64.tar.gz`).
  - The dev loop (`run-tenon-linux.sh`, through WSLg in WSL).
  - A `.deb` and an `.rpm` with Tenon's own apt and rpm repositories (`scripts/package-linux.sh`).
- Missing:
  - A look at it on a real desktop (GNOME, KDE) rather than WSLg, where these could not be tried: file dialogs, the window's shadow and resizing, the system theme, the file manager.
  - An aarch64 build.
  - A Flatpak.

### Trying the platforms (parked 2026-12-13)

How the missing looks above could be done from the Windows machine. None of it is set up yet.

- **Linux desktop, light:** a nested GNOME session inside WSL (`gnome-shell --nested` through WSLg; systemd is already on).
  - Covers GNOME's file dialogs, the system theme and Nautilus.
  - A few hundred MB of packages.
  - A nested shell may not show shadows and resizing the way a real desktop does.
- **Linux desktop, real:** Ubuntu Desktop (and Kubuntu for KDE) in a Hyper-V virtual machine.
  - Needs the Hyper-V feature turned on (administrator, a restart) and an image of about 6 GB.
  - It draws with a software Vulkan driver, so it says nothing about speed.
- **macOS:** no virtual machine on Windows.
  - The review of every screen needs a Mac.
  - Signing and notarization need a paid Apple Developer account.
- **aarch64 Linux:** buildable on GitHub's ARM runners. Trying it needs ARM hardware or a slow QEMU.
- **Flatpak:** can be built in WSL, no virtual machine needed.

## Notes for UI work

- **gpui-kit 1.0 sources:**
  - Under `~/.cargo/registry/src/index.crates.io-*/`: `gpui-component-1.0.0`, `gpui-base-1.0.0`, `gpui-kit-assets-1.0.0` and `gpui-kit-1.0.0` (the driver).
  - GPUI itself is the official `gpui-0.3.0` since 1.0.
  - The kit's agent guide is under `skills/gpui-kit/` in its repository.
  - From 1.0 the kit's own API follows semantic versioning. GPUI upgrades (which can change the GPUI API it re-exports) come only in its minor releases.
- **Driving the window:** `scripts/dev/input.sh` drives the dev window through gpui-kit's driver. Elements are found by accessible role and label.
  - Tenon's own interactive rows, tabs and buttons set `.role(...)`, `.aria_label(...)` and `.test_support()` so selectors reach them (`input.sh --find role:listitem`). New ones should too.
- **Menus:** gpui-kit's popup menu finds the shortcut it shows through the focus the menu opened from.
  - With nothing focused it only finds it a frame later.
  - The workspace takes the focus back whenever it is lost (`on_focus_lost`).
- **Virtualization (checked 2026-12-10):** every long view draws only its visible rows.
  - Commit list: a `uniform_list` fed 300 commits per page as it scrolls. The graph lanes are laid out incrementally as pages arrive (`GraphLayout::push`).
  - History without filters fetches only the rows around the view from the backend's graph (`graph_rows.rs`).
  - Diffs and the Changes tab use the kit's `Diff`: a `ListState` list with syntax prepared on the background executor.
  - The conflict editor is a `uniform_list` of aligned rows, colored in the background as well.
  - Read-only source text (File Tree file content, blame) goes through one component, `ui/code_view.rs` (`CodeView`).
    - A `uniform_list` with line numbers, an optional per-line margin such as blame's column, the diff's code font metrics, and scrolling both ways.
  - File lists, File Tree and file history are `uniform_list`s.
  - Not virtualized: the sidebar and the commit header, which stay short.
  - Very large files are not diffed at all (`DiffContent::TooLarge` in `tenon-git/src/diff.rs`).
- **Phosphor names** for later steps (checked to exist): git-pull-request, cherries, arrows-merge, magnifying-glass-plus/-minus, lightning, palette, cloud-arrow-down/-up, upload-simple, user-circle, globe, link, clipboard, trash, pencil-simple, funnel, push-pin, stack, keyboard, question, lock, lock-open. Add them with `scripts/fetch-icons.sh`.

## Cross-cutting rules

- **Same path for both worlds:** every feature goes through the `Backend` trait, so Windows and WSL repositories behave the same.
  - New backend features get a test that runs against both `LocalBackend` and `RemoteBackend` over pipes.
- **Design:** the design system lives in `docs/DESIGN.md` and the theme file in `crates/tenon-kit/themes/tenon.json`.
  - Screens follow gpui-kit's design and coding guides.
  - No raw colors or pixel values in UI code.
  - Stable domain ids for list rows.
- **Tests:**
  - Backend features: against real repositories created with the git CLI.
  - Pure logic (graph lanes, list rows): unit tests.
  - UI flows: gpui-kit's UI integration tests on Windows.
- **Performance budgets**, checked with `tenon-probe` extended per feature:
  - A change is visible in the window ≤ 20 ms after a save in WSL.
  - Status of a large repository does not block the UI.
  - First log page < 100 ms.
- **i18n:** every new string in both `en-US` and `tr-TR` from the start.
- **Act, don't ask (2026-12-16):** a common action with a sensible default runs at once, and the dialog with its options sits behind a "… with options…" entry.
  - Examples:
    - Push: to the upstream, or Publish with `-u` for a new branch.
    - Pull.
    - Stash, with git's own message.
    - Commit with nothing staged (Commit all).
  - What is easy to undo goes without a confirmation and offers Undo in its notification (for example deleting a merged branch).
  - A failure that has an obvious next step offers it as the notification's button.
    - Pull after a rejected push.
    - Stash and switch for a checkout in the way.
  - Routine Fetch, Pull and Push end without a success notification: their button shows them.
  - Destructive steps keep their confirmation: discard, reset --hard, deleting remote branches, force push.
    - Except the force push of a branch whose history the user rewrote (2026-12-24, see "Git and the backend"). It asks only for `main`, `master` and `develop`.

## Decisions

Grouped by topic; dated, oldest first within each group.

### History's graph

- 2026-12-15: History's graph lives where the repository is.
  - The agent (or the window's in-process backend for local repositories) builds and updates it with `tenon-graph`.
  - The window asks only for the rows it shows, in blocks of 128, and holds at most 64 blocks.
  - The window never holds all rows of an unfiltered history.
  - Filtered queries read every commit anyway and keep the log session.
  - A repository without a commit-graph file keeps the log walk until the background write is done, since the engine would read every commit before its first rows.
- 2026-12-09: a repository without a commit-graph file gets one written in the background on open (`git commit-graph write --reachable`). Date-order log walks drop from ~500 ms to ~2 ms on 100k commits.

### Git and the backend

- 2026-12-09: no MVP cut; the whole everyday workflow is in scope. Themes: Light, Dark, System.
- 2026-12-09: diffs come from the git CLI (`git diff`), not gix.
  - Output is identical to what users know; rename detection and `--no-index` for untracked files come for free.
  - gix only checks sizes first, so huge and binary files never reach the CLI.
- 2026-12-09: the agent reads the login shell's environment (`$SHELL -lic env`) once in the background and gives it to every git process.
  - Reason: `wsl.exe --exec` skips the profile (no `SSH_AUTH_SOCK`, a short `PATH`).
- 2026-12-09: credential prompts.
  - Git and ssh run Tenon's own executable as `GIT_ASKPASS`/`SSH_ASKPASS` (`SSH_ASKPASS_REQUIRE=force`).
  - It reaches the backend over a loopback TCP port with a random token, and the backend turns the prompt into a `CredentialRequested` event.
  - TCP because std has no named pipes on Windows, and the same code then serves both worlds.
- 2026-12-09: the credential dialog is verified on Windows too (tenon.exe as `GIT_ASKPASS` against an HTTP server asking for Basic auth). A credential helper such as Git Credential Manager still takes precedence.
- 2026-12-09: interactive rebase writes its todo list into `.git/tenon-rebase/` and sets `GIT_SEQUENCE_EDITOR=cp <todo>`.
  - Rewording is a `pick` followed by `exec git commit --amend --only -F <file>`, so no editor ever opens.
- 2026-12-09: `FilesChanged` events report worktree changes that keep the status the same (editing an already modified file), so an open diff reloads.
- 2026-12-09: git runs without a console window on Windows (`CREATE_NO_WINDOW`) and in its own process group on Unix.
  - Cancelling stops the whole tree (`taskkill /T`, `kill -- -pgid`), so `git-remote-http`, credential helpers and hooks do not linger.
- 2026-12-09: Pull and Push open dialogs.
  - Pull remembers "rebase" and "autostash".
  - Push names the remote and refspec explicitly, so new branches work without `push.autoSetupRemote`.
- 2026-12-09: file history follows renames in the gix walk.
  - When the file appears in a commit, a rewrite-tracking tree diff finds its old name.
  - Older commits are matched under that name (`LogPage::paths`).
- 2026-12-09: after every operation the backend refreshes status and refs itself, for effects the watcher ignores (e.g. `.git/worktrees`).
- 2026-12-09: git-flow is done with plain git commands (no git-flow extension needed) and the settings the git-flow tools use (`gitflow.branch.*`, `gitflow.prefix.*`), so both work on the same repository.
  - Finishing merges with `--no-ff`.
  - Releases and hotfixes are merged into main, tagged, then the branch is merged into develop.
  - After a merge conflict is resolved and committed, Finish again continues (merges that are already done are no-ops, an existing tag is kept).
  - The UI reads the settings when the repository opens and after changing them.
- 2026-12-09: gix reads a repository's config once, when it is opened.
  - Remotes and upstreams changed later by git commands would stay stale.
  - So reading refs checks the mtime of `.git/config` and reopens the repository when it changed.
- 2026-12-11: git runs with `LC_ALL=C`, so `tenon-git/src/failure.rs` can read its English messages into a `GitFailure`.
  - The UI words it; unknown failures show git's own text without the `error:`/`hint:` prefixes.
- 2026-12-12: Tenon does not bundle git.
  - Windows repositories use the system's Git for Windows (its config, credential manager and SSH setup are what users expect).
    - Found on `PATH`, then where Git for Windows installs itself, or set in Preferences (`tenon-git/src/program.rs`).
  - WSL repositories use WSL's git through the agent.
  - Without a usable git (2.34 or later), the Start page offers to install it with winget (`ui/git_setup.rs`).
- 2026-12-24: after a rebase or amend of a pushed branch, Push is a force push (`Upstream::rewritten`).
  - Rewritten means: both sides have commits, and the upstream's commit is reachable from the local branch's reflog. Then the remote has nothing the branch never had.
  - The sync button, its menu, the branch's menu and Ctrl+Shift+P force it at once; Pull would bring the old commits back.
  - Every force names the commit it expects (`--force-with-lease=<branch>:<commit>`), since automatic fetch moves what a plain `--force-with-lease` compares with.
  - A remote that moved meanwhile stops the push (`GitFailure::RemoteMoved`) and offers Fetch.

### Installation and updates

- 2026-12-09: installation and updates without an installer framework.
  - `--install` copies the executable to `%LOCALAPPDATA%\Programs\Tenon` and registers it under HKCU, so no administrator rights are needed.
  - The running executable is renamed to `tenon.exe.old` (Windows allows renaming a running executable) and removed by the new version.
- 2026-12-10: updates come from GitHub Releases, as in the user's Re-Link project. This replaces the release folder of 2026-12-09.
  - The repository is public, so the app needs no token.
  - Versions are semver tags.
  - The download goes through the system's `curl` (no TLS library) and is checked against `SHA256SUMS`.
  - Only builds made by the release workflow (`TENON_RELEASE`) check by themselves, so development builds never nag.
- 2026-12-11: releases also ship an Inno Setup installer (`packaging/windows/tenon.iss`, as in Re-Link).
  - It installs per user, into the folder `--install` uses, so the updater handles both.
  - Its "Installed apps" entry is `{<windows-app-id>}_is1` (`crates/tenon/Cargo.toml`) and replaces the one `--install` wrote.
  - After an update Tenon refreshes the version of whichever entry points at its folder.
  - `--install` stays for the bare executable.

### Development workflow

- 2026-12-10: development builds run as `tenon-dev.exe` with `TENON_CONFIG_DIR` (settings and logs of their own).
  - Since 2026-12-22 their Windows icon has a DEV tag (`assets/tenon-dev.ico`, from `scripts/make-icon.py --dev`), to tell them from the installed Tenon in the task bar.
  - The user's installed Tenon keeps running and its settings stay untouched while Tenon is being developed and screenshotted.
  - They say so: the window title is "Tenon Dev" and the title bar shows a DEV badge (every build not made by the release workflow).
- 2026-12-10: a fast edit-and-look loop. `run-tenon.sh` took ~90 s for a one-file change; now it takes ~7 s.
  - Before: thin LTO with one codegen unit, an 8.6 MB agent embedded, a fixed 6 s wait.
  - Now:
    - A `windev` profile: workspace unoptimized and incremental, dependencies at opt-level 2, line tables only.
    - Sources mirrored to the Windows disk with rsync (9P reads cost ~1 s per build).
    - The agent run from its Linux build through `TENON_WSL_AGENT` instead of embedded and installed (which also left the installed app's agent alone).
    - The screenshot taken as soon as the window appears.
  - `rust-lld` gained nothing measurable.
- 2026-12-22: the loop had grown to 46 s without any change; now it takes ~4 s, and ~10 s for a one-file change.
  - 39 s of it was rsync: it looked at every file of `site/` and `design/`, `node_modules` included, over 9P. `scripts/dev/mirror.py` compares the sources with a manifest on ext4 instead (0.06 s).
  - The executable is hard linked instead of copied (2 to 4 s), and PowerShell places the window only the first time (0.7 s).
  - What is left is rustc: 5 to 7 s for a one-file change, of which linking is ~1.8 s and the rest is spread over the passes of the one large `tenon` crate. `rust-lld` and building without debug info again gained nothing. Splitting the crate is the next step if it matters.
  - Switching the linker or `RUSTC_BOOTSTRAP` on a target dir rebuilds every dependency (~3 min).

### UI

- 2026-12-09: Open uses the system folder dialog (it browses `\\wsl.localhost` too). Typing a path stays available through the command palette. Clone is Ctrl+N, New repository Ctrl+Shift+N.
- 2026-12-09: design review by Fable of all three themes: consistent.
  - Acted on:
    - Tag and stash badges are neutral with a colored icon (one accent).
    - The selected mode gets an accent icon.
    - Worktree rows keep their name.
    - A disabled Commit button is neutral.
    - Empty Unstaged/Staged panes say so.
  - Checked and kept: commit rows are 28 logical px (the review measured 33 physical px at 125% scaling); SHAs are 12px mono.
- 2026-12-10: icons are Phosphor (regular), vendored per icon rather than the whole set.
- 2026-12-10: the UI zoom sets the rem (15 px at 100%). Pixel-only APIs go through `theme::zoomed`. Ctrl++ zooms in too, since Ctrl+= cannot be typed on the Turkish Q layout.
- 2026-12-11: every tree-sitter grammar gpui-kit ships stays enabled (`tree-sitter-languages`), although it doubles `tenon.exe` (46.6 MB to 99.6 MB).
- 2026-12-11: default avatars come from DiceBear's PNG API, cached like Gravatar.
  - Gravatar is asked with `d=404` and is a separate preference.
  - A user who dislikes a generated picture gets another seed (`<hash>-<n>`, saved per email hash).
- 2026-12-22: ease of use, from a walk through the app:
  - The commit box moved from under the diff to under the file lists: it sits by what it commits, the diff gets the height, and notifications no longer cover Commit.
    - 2026-12-24: back under the diff, since it took a fifth of the file column. Chosen from an HTML demo (top bar, pop-up, right column, under the diff).
      - It is one row until there is a message, so the diff loses little. The description opens on a click in the subject, with Enter or with text.
      - One card over the diff's width: message, description and buttons share a frame and a focus ring. It grows upwards, so Write and Commit stay where they are.
      - Notifications stand above the commit box (`Toasts::set_floor`), so they do not cover Commit, which was why it had moved.
      - A click in the file lists or Esc folds it while it is empty. A click in the diff does not: a diff scrolled to its end would move under the pointer.
  - The branch picker is a search field over the branches (`branch_choices.rs`, `ui/branch_picker.rs`), not a menu. "Recent" comes from HEAD's reflog. git-flow and the repository's settings left it; they are in the Repository menu and the palette.
  - Without a remote, Sync offers Add remote and Fetch is off.
  - Repositories that were not found are one row at the end of the Start page, not mixed in with the others.
  - The shortcut list (`ui/shortcuts.rs`) reads the key bindings, so it cannot fall behind them.
  - Known gap: the diff's "N unchanged lines" row is gpui-kit's own text, which has no Turkish and no hook to replace it.
- 2026-12-11: Tenon's own look, so it does not resemble other clients:
  - Its own names: Start page, command palette on Ctrl+K, Stash Changes.
  - The repository header with one Sync button and a view switcher, instead of a toolbar of labeled buttons.
  - The branch card.
  - Tabs as wide as their names, with the place's logo.
  - The Live dot.
  - A teal accent.
  - Square commit nodes (the tenon).
  - Pill ref badges.
  - Rounded-square avatars.
  - The commit on one panel instead of Commit / Changes / File Tree tabs.
  - A compact folder tree with guides and status badges.
  - The whole-commit diff of the old Commit tab (and `ui/fold_scroll.rs`, which folded its details away) went with it. Each file's diff is a click away.
- 2026-12-11: notifications stack like Sonner's without patching the kit: the ones behind the newest take its height while the stack is closed (`ui/toast.rs`).
- 2026-12-17: notifications are Tenon's own stack (`tenon_kit::feedback::ToastStack`, held by `ui/toast.rs`), no longer gpui-kit's notification list.
  - Closed: the newest card with at most two peeking behind and a bar with the count, Show all and Clear all.
  - Open: one card whose list scrolls within the window's height.
  - A repeated message counts up ("×2") instead of stacking; timers wait while the stack is hovered or open.

## Blocked

- Nothing at the moment.

## Open questions

- Linux and macOS windows were wanted, but later (decided 2026-12-10). Both exist now: macOS since 2026-12-12, Linux since 2026-12-13.

# Tenon roadmap

Goal: a complete desktop git client for daily work, with WSL repositories as fast and live
as Windows ones. There is no separate MVP: the whole everyday workflow is in scope. The
prototype that proves the architecture is done (see "Status" in `CLAUDE.md`).

The user's source folder is a folder in WSL (`\\wsl.localhost\Ubuntu\home\<user>\development\`): almost
every repository goes through WSL, so the agent path is the main path, not an edge case.

## Layout

Tenon's own layout (since 2026-12-11, see `docs/DESIGN.md`):

- **Top:** repository tabs as wide as their names, each with the Linux or Windows logo of
  where it lives; under them the repository's header: Sync with ahead/behind (and a menu
  with Fetch, Pull, Push, Stash Changes), the Local Changes | All Commits switcher, and
  the sidebar toggle, Open in ▾ (File Explorer, a terminal, installed editors) and the
  repository settings.
- **Sidebar:** the branch card (current branch, upstream, ahead/behind; a click switches or
  creates branches), a filter box, then Branches, Remotes, Tags, Stashes, Submodules.
- **Main area, two modes:**
  - *Local Changes:* Unstaged and Staged lists (a compact folder tree or a flat list), the
    diff of the selected file, the commit box below (subject, description, Amend).
  - *All Commits:* commit list with graph; below it one panel: the commit and its files on
    the left, the selected file's diff (or content, under "All files") on the right.
- **Status bar:** the place (Windows, WSL: distro) and the Live dot that lights up on every
  change.
- **Shortcuts** as in other git clients and browsers: Ctrl+T new tab, Ctrl+W close, Ctrl+Shift+T reopen,
  Ctrl+O open, Ctrl+K (or Ctrl+P) the command palette, Ctrl+, preferences, Ctrl+Shift+B new
  branch, F2 rename.

## Status (2026-12-11)

Milestones M0 to M8 are done: the foundations, the app shell, Local Changes, History,
branches and remotes, history tools, advanced operations, preferences and distribution,
and the first round of the user's UI feedback after using the releases. The details are in
the git history (`git log --grep "M8 step"` for the feedback round); in short:

- **Shell:** a menu bar in the title bar, repository tabs on their own row, the
  repository header with Sync and the view switcher, the branch card, Local Changes and
  All Commits. Tabs are
  restored, reordered by dragging, show their full path on hover, have a menu and reopen
  with Ctrl+Shift+T; each repository opens on the page it was left on. Tabs take their
  repository's color and gather in groups (the Start page's groups) behind a colored chip
  that collapses and expands the group and renames, recolors, ungroups or closes it. "+" and Ctrl+T open
  the Start page (recent and found repositories, an overview and statistics). Repository > Measure performance
  times status, branches, history, a diff and a live update, shows the repository's size
  and watch usage and suggests fixes (git gc, untracked cache, manyFiles, fsmonitor, the
  inotify limit). The command
  palette (Ctrl+K), UI zoom (Ctrl+= / Ctrl+- / Ctrl+0), system folder pickers, scrollbars on
  every pane, Phosphor icons, Help > About Tenon.
- **Local Changes:** flat list or folder tree, hunk and line staging, a snapping
  Unstaged/Staged divider, Ctrl/Shift selection, commit box with Amend and recent messages,
  the conflict editor (three columns like JetBrains' merge tool: yours, the result and
  theirs lined up and scrolled together; take, append or leave out each side, edit the
  result by hand, picks kept per file; "Stage resolved" stages every file whose conflicts
  are all picked or whose markers are gone; `merge.rs` + `ui/merge_view.rs`), stashing selected files, Git LFS
  track and lock.
- **History:** paged log with the graph, search with highlighted matches, the commit on one
  panel (avatar, message, refs, SHA, parents, the changed files or all files, the selected
  file's diff or content), blame and file history, comparing commits, the commit
  menu (refs as submenus, interactive rebase quick actions).
- **One diff component** for every diff: previous/next change, whitespace, context lines,
  entire file, wrap, side by side, +/− marks, tree-sitter highlighting (every grammar gpui-kit
  ships), the same toolbar everywhere (View menu, unified | side by side).
- **File previews (2026-12-12):** files with a preview of their own switch between the text
  diff and the preview (`preview/` holds the GPUI-free readers, `ui/preview/` the views;
  sides come from `Backend::diff_sides`, which reads at most 10 MB per side):
  - images side by side, swiped, faded or as a difference, also from Git LFS; SVG pictures
    over their text diff;
  - rendered Markdown, before and after scrolled together; HTML blocks with pictures (a centered logo, a row of badges, a `<picture>` per theme) are drawn by Tenon (`preview/html.rs`), since the renderer stacks their pictures and ignores `align`; pictures on the web come through the system curl into a cache;
  - JSON, YAML and TOML as changed keys; CSV and TSV as a table of changed rows (aligned
    with patience diff, so one inserted row does not shift the rest);
  - lockfiles as package changes (Cargo, npm, Bun, pnpm, Yarn, Go, Bundler, Composer,
    Poetry, uv), direct dependencies first, major upgrades marked;
  - what git says about the file: mode changes, symlink targets, LFS objects, a
    submodule's commits;
  - binary files as a card (kind, size change, PDF pages and title, font names and a
    sample, audio and video duration, resolution, frame rate and codecs from MP4/MOV,
    Matroska/WebM, WAV, MP3, FLAC and Ogg headers), archive contents (zip, tar, tar.gz)
    and a hex view of the differing rows;
  - Jupyter notebooks cell by cell, matched by cell id, with or without outputs.

  Media larger than 10 MB get no card yet: that needs a backend call that reads only the
  head and tail of a file.
- **First start (2026-12-13):** with nothing to restore (no recent repositories, no tabs)
  the window opens on a welcome screen, shown once (`ui/welcome.rs`, `Settings::welcomed`):
  a greeting with the choices (open, clone, open one in WSL on Windows, skip) next to a
  commit graph drawn in the theme's colors, then git's `user.name` and `user.email`,
  filled from the global config and saved there only when changed, with a preview of a
  commit row. While it has no repository to list, the Start page shows three cards (clone,
  create, add an existing one); a folder dropped onto the window opens as a repository.
  Dropping a folder was not tried (the dev tools cannot drag from outside the window).
- **Design review round (2026-12-11):** a UI review of every panel was carried out: Sync names
  its action, relative commit dates, a compact commit header, a folding Staged pane, the
  palette with commands first and shortcuts, the Start page's stat strip, sentence-case menus,
  muted dialog labels, the status bar's last fetch. Left as they are: the kit's fixed popover
  ring color in Dark, the hunk header text (the kit's line-count variant is not translated),
  instant-apply Preferences, branch and dirty marks on the Start page's recent list (each
  needs a status read per repository), a filter in the branch card's menu.
- **Branches and remotes:** checkout, branch (New branch dialog), tag, rename, delete, merge,
  rebase, cherry-pick, revert, reset; fetch, pull and push dialogs with progress, cancel and
  credential prompts; automatic fetch; upstreams, fast-forward without checkout (the
  checked-out branch with `merge --ff-only`); branches and tags no remote has are faded
  with a crossed-out cloud (tags from `git ls-remote --tags` after each fetch, pull or push,
  kept in `.git/tenon-remote-tags`); pin, filter and hide branches; drag a branch onto another to merge or rebase, onto a remote to push;
  pull request and web links, also for hosting services on custom servers.
- **Working with coding agents:** the Worktrees overview (View menu, the sidebar's
  Worktrees header, Ctrl+Shift+W: every worktree with its branch, changed files, lines
  added and removed in tracked files (`git diff HEAD --numstat` with
  `GIT_OPTIONAL_LOCKS=0`, one process per worktree with changes, ~5 ms each on ext4),
  ahead and behind, last commit, read again every 1.5 s while it is open;
  `Backend::worktrees`), checkpoints (the toolbar's Checkpoint button: the worktree's
  files, untracked ones included, saved as a commit under
  `refs/worktree/tenon/checkpoint` through a private index, and "Changes since the
  checkpoint" diffs it against a fresh snapshot; `Backend::checkpoint` and
  `Backend::snapshot`; the button counts the files changed since after every status or
  file change, one count at a time, through `Backend::checkpoint_changes`, which writes
  its snapshot tree into a scratch object directory it deletes), and requests from the
  command line (`tenon [REPO] --commit REV` or `--diff FROM[..TO]`: a window that is
  already open shows it, `src/handoff.rs`; on Windows an absolute Linux path becomes
  `\\wsl.localhost\<distro>\...`, or `C:\...` for `/mnt/c/...`, when `WSL_DISTRO_NAME`
  reaches the process through `WSLENV`). Missing: the overview's line counts leave out
  untracked files; without `WSL_DISTRO_NAME` in `WSLENV` a Linux path given to the Windows
  executable from a folder outside WSL is not translated (use `wslpath -w`).
- **More git:** stashes, worktrees (add, switch to in the same tab or open in another (a linked worktree's tab has a band naming its main repository), move, lock and unlock, remove,
  prune the ones whose folder is gone, which are listed as missing), submodules (add, update, sync, remove, open), patches,
  git-flow, Git LFS, bisect (mark commits by hand from the band or a commit's menu, or let a
  command decide each step with `git bisect run`), custom commands, the repository's own git config (identity and every
  other entry of `.git/config`: edit, add, remove) and the global identity per place
  (Windows and each WSL distribution).
- **Feedback:** failed git commands are read into a reason (`GitFailure`) and shown as "what
  happened, what to do" notifications; notifications stack like Sonner's. Dialogs share one
  frame (a large title with a hint, labels above the fields, Cancel, then the action, off until
  the input is valid).
- **Avatars:** Gravatar (optional, only a hash is sent) or a generated DiceBear picture in a
  chosen style, or initials; a click on a generated avatar picks another.
- **Preferences** in sections (General, Appearance, Git, Integrations): language, theme (Light,
  Dark, System), code font size, date and time format, sidebar counts, commit order,
  automatic fetch, source folders, custom commands, hosting services.
- **Distribution:** per-user install (`--install`), updates from GitHub Releases with notes,
  CI on Linux and Windows, English and Turkish.

## Planned UI work (2026-12-14)

Ideas from reviewing other git clients, agreed with the user on 2026-12-14. Done in this
order, one at a time:

1. **The git command behind a dialog (done 2026-12-14):** Pull, Push, New branch, New
   tag and Interactive rebase show the command lines their choices make under "Will
   run" (`dialogs::will_run`), with a copy button; the rebase also shows its todo list.
   The lines come from `tenon_git::command_lines`, which uses the same plan the
   operation runs (`plan_from_options`: operations that need no look at the
   repository), so what is shown is what runs. Operations planned from the
   repository's state (checkout, discard, unstage) show nothing yet. The Merge dialog
   (2.) gets it when it is built.
2. **A Merge dialog (done 2026-12-14):** the branch, tag and commit menus and dropping
   a branch on another open `ui/merge_dialog.rs` with the target preselected: a
   searchable picker of local and remote branches, tags and the commit, a preview line
   from `Backend::merge_preview` (`tenon-git/src/merge.rs`: relation, commit and file
   counts, conflicting files from `git merge-tree --write-tree` run against a scratch
   object directory so nothing is written, git's own message from `fmt-merge-msg`;
   conflicts are unknown before git 2.38), a segmented choice of `MergeMode`
   (fast-forward when possible, merge commit, fast-forward only, squash) with a
   sentence on each, the message, "Commit now", `--log` and "Will run".
3. **Push several branches at once (done 2026-12-14):** the Push dialog lists the local
   branches as rows (checkbox, editable remote branch name, what is pending from
   `sync::pending`, Track), with push all tags, force with lease and "Will run" below.
   `Operation::Push` takes `branches: Vec<PushBranch>`: one `git push` with `-u` when
   all track, otherwise `git branch --set-upstream-to` for the tracking ones after it
   (which needs the remote's default fetch refspec).
4. **A fuller status bar (done 2026-12-14):** besides the place and the Live dot, the
   current branch, "↑ 1 to push", "↓ 114 to pull", the number of uncommitted changes and when the last
   fetch was ("last fetch 19 minutes ago"). Parts that do not apply are hidden; the
   arrows push and pull when clicked. The fetch time is `RefsSnapshot::last_fetch`
   (the mtime of `FETCH_HEAD`), `sync::summary` gathers it all, and the bar repaints every
   30 s so the age moves. The watcher ignores `FETCH_HEAD`, so a fetch from outside
   Tenon that changes no ref shows its time only at the next refresh.
5. **Counts on Pull and Push (done 2026-12-14):** small badges with the number of commits
   to pull and to push on the Pull and Push buttons (first on the sync button; see 12).
6. **Search filters (done 2026-12-14):** chips under History's search box
   (`ui/history/filters.rs`): Author (searchable, with counts from `Backend::log_authors`),
   Branch (replaces the sidebar's filter while set), Time (presets), File type, Path and
   Match in (message or diff, the diff through `git log -S`, which reads every commit's
   diff), plus "N commits · X ms" and the order. `LogQuery` gained `authors`, `since`,
   `until`, `file_types` and `search_in`. A filtered list draws its matches on one line,
   since their parents are mostly not listed. Not done: custom dates, the file types a
   repository actually has, a total count beyond the loaded pages.
7. **A commit's card on hover (done 2026-12-14):** resting the pointer on a commit in
   All Commits shows a card (`ui/history/card.rs`) with its full message, author, date
   and SHA without selecting it.
8. **The command palette, richer (done 2026-12-14):** "Actions" with each entry's
   shortcut and "Go to" (branches, tags, commits) as two sections one above the other
   rather than side by side, and prefixes that narrow it to one kind of thing: `>`
   command, `b:` branch, `t:` tag, `#` SHA or message, `@` author (selects their newest
   commit), `/` file (switches to Local Changes). The query is parsed in
   `palette_query.rs`, the jumps are `ui/repo_view/palette_nav.rs`.
9. **A References view:** local branches, remotes, tags, stashes and worktrees as
   sortable tables (name, tracking with ahead/behind, last commit, author, time, SHA)
   in tabs with counts, a filter box, and clean-up buttons ("Delete merged branches
   (N)", "Prune stale worktrees (N)").
   Done (`ui/references.rs`, rows and sorting in `references.rs`, `Backend::ref_details`):
   an entry of the rail (item 12). Branches
   and Worktrees have the clean-up buttons (confirmation lists the items and the git
   commands). Not done: keyboard cursor in the tables, resizable columns.
10. **The Start page's repositories with their state (done 2026-12-14):** the page was
    laid out again: a narrow column on the left (all repositories, the groups, the source
    folders, then Clone, Open a folder and New repository) and the list in a card beside
    it, with its order (recently opened or by name), a filter and Rescan. Each row has a
    tinted initials badge, the name over the path (home as `~`), the branch in a column of
    its own, status chips ("4 changes", "In sync", "↑ 1 ↓ 3", "In a tab", from
    `start/row_state.rs`) and a chevron to the overview and statistics, which now take
    the list's place. Linked worktrees are indented under their repository with a guide
    (`RepoOverview::worktrees`); blocks fold; a bar at the bottom opens the selected one.
11. **Diff navigation (partly done 2026-12-14):** a diff now loads with the whole file
    as context and folds the unchanged stretches into gpui-kit's fold rows ("N unchanged
    lines" with ↑ / ↓ 20 lines and expand all; `patch.rs` keeps hunk and line staging
    on the real hunks). Not done: the side-by-side connector shapes that tie each change
    on the left to its place on the right, since the kit's diff does not tell where its
    rows are drawn.
12. **A narrow icon bar on the left (done 2026-12-14):** the rail (`repo_view/rail.rs`)
    at the left of a repository, under the toolbar: Changes (with the number of changes),
    History and Refs switch the view; Worktrees opens the overview and Terminal a
    terminal there; the gear at its bottom opens Preferences (the repository's own
    settings are in the Repository menu, the tab menu and the branch picker). It
    replaces the toolbar's view switcher and its settings button. With it the toolbar was redone: the current
    branch is a picker at its left (switch, new branch, git-flow), where the sidebar's
    branch card was, and Fetch, Pull and Push are buttons of their own on the right with
    the commits waiting as badges, plus a menu for pull options and stash, instead of
    one Sync split button. The tabs were made easier to read as well: a suffix with the
    folder that tells same-named repositories apart (`tab_titles.rs`), widths that follow
    the name, dimmed narrow tabs for repositories that could not open (with a menu entry
    that closes them), more contrast, and pinned tabs that stay first as a badge.
13. **Several refs at once (done 2026-12-14):** the sidebar picks branches, remote
    branches and tags with Ctrl/Cmd and Shift clicks, Shift+Up/Down and Ctrl+A
    (`ref_selection.rs` for the rules, `repo_view/bulk.rs` for the bar and the bulk
    menu): delete in one confirmation (unmerged branches named, the checked-out one
    kept, tags optionally on a remote too), push branches (the Push dialog with them
    checked) or tags, fast-forward, create local branches, compare two, show only or
    hide in History, pin, copy names. The Branches header selects merged branches or
    those whose upstream is gone.
14. **Huge repositories (done 2026-12-15, tried on the Linux kernel, 1.5M commits):**
    History reads the log through a backend session (`log_start`/`log_next`, the walk
    runs on its own thread and pauses between chunks; `tenon-backend/src/log_session.rs`)
    instead of offset pages, keeps compact rows with lane layout checkpoints
    (`log_rows.rs`, `ui/history/walk.rs`), shows a "Reading history" banner and a
    footer, and lists the walk in the title bar's task indicator (`ui/tasks.rs`,
    `workspace/task_pill.rs`, which also lists fetch, pull, push, clone, bisect and bulk
    actions). An author strip (`authors.rs`, `log_authors` now walks with gix and reads
    authors in parallel) sits over the list. The backend says when it writes a
    commit-graph (`RepoInfo::writing_commit_graph`, `RepoEvent::CommitGraphDone`) and
    History restarts its walk afterwards.
15. **The graph engine in History (done 2026-12-15):** queries without filters no longer
    walk the log in the window. The backend keeps the whole graph (`tenon-graph`, through
    `tenon-backend/src/graph_session.rs`: `graph_open`, `graph_rows`, `graph_find`,
    `graph_close`, `RepoEvent::GraphChanged`), in the agent for WSL repositories, and
    the list holds only the blocks of rows around the view (`graph_rows.rs`,
    `ui/history/graph_walk.rs`). Refs changes run `Graph::update` there and the list
    fetches only what changed in view; a change is taken over once those rows are back,
    keeping the commit on top of the view where it is. Graphs are saved in the cache
    folder and read back on the next open. Filtered queries keep the log session, and so
    does a repository until its commit-graph file is written. Measured through the
    agent's protocol on the Linux kernel (1.5M commits): first rows 11 ms cold and 2 ms
    from the cache, whole graph 89 ms cold and 48 ms from the cache (was 1.6 s and
    11.6 s), a commit on top shows 125 ms after the ref moved (the graph update itself
    55 ms; was a full re-read of ~10 s), 128 rows per fetch in 2 to 18 ms.
16. **Preferences, redesigned from scratch:** the dialog grew page by page (General,
    Appearance, Git, Integrations, AI) and needs one design again: navigation,
    grouping, search across settings, how a setting explains itself, and the same
    controls and spacing on every page.
17. **The AI panels, redesigned:** Preferences > AI, the consent and "What was sent"
    dialogs and above all the place where a commit message is generated (the commit
    box's sparkle menu, streaming, Stop, Undo and the candidates), so writing a message
    with AI feels part of the commit box rather than added to it.
18. **The site and media after the redesigns:** once 16 and 17 land, record the demo
    videos again (`scripts/video/`), retake the screenshots in `docs/images/` and on the
    site, and update the site's sections (AI commit messages, History on huge
    repositories) to match.

## Not done yet

The gaps listed after the design review were closed on 2026-12-11 (View menu options,
Open in, Bisect, SSH keys, the Repository and File menu items, Copy commit info, per-remote
automatic fetch, the Start page's names, colors, groups and folder tree, GitHub avatars,
submodule removal, SVG previews, screen reader names and F6 between panes). What is left:

- **Accessibility:** F6 / Shift+F6 move between the sidebar filter and the active view's
  panes, the commit list, the Start page, the sidebar's rows (a tree with a cursor) and the
  diff (a line cursor, hunk jumps, staging in Local Changes) take the keyboard, and controls
  have screen reader names. Still missing: nothing was tried with a real screen reader; the
  diff's line cursor is not announced (the kit's diff body owns the focused node); a hunk's
  Stage/Discard buttons show only under the pointer (the keys cover them); scrolling the
  cursor into view estimates row heights, so wrapped lines can leave it at the edge.
- **AI commit messages (phase 1, 2026-12-15):** Preferences > AI (off by default; detected
  Claude Code, Codex and Gemini CLI first, then a Claude API key in the system keychain,
  then an OpenAI-compatible or local server with its model picked from the server's list;
  default models per provider, each overridable; consent once per provider; every privacy
  rule listed: staged only, masking always on, the built-in and the user's never-send
  patterns, files named without their diff, "off for remotes matching"; instructions
  global and per repository plus the repository's own files; the optional `Assisted-by:`
  trailer; a monthly soft limit with this month's estimated cost). The commit box has a
  sparkle menu (Generate, Three options, Shorter, More detail, Rephrase mine, Restore my
  text, What was sent, AI settings) and Ctrl/Cmd+Shift+M; text streams into the subject,
  then the description, with Stop and Undo; Amend describes the amended commit; a footer
  line (model, time, cost, files left out, values masked) opens "What was sent" (the
  exact request and every rule that removed or masked something). Missing: Esc does not
  stop a generation (the shortcut and the Stop button do); a "Test" button for CLIs and
  keys; the offline secret warning before Commit; CLIs installed only inside WSL; a
  large-change notice; the eval that should confirm the default models.
- **Accounts:** File > Accounts opens Preferences > Integrations; signing in to hosting
  services (tokens for pull requests) is not there, as git's credential helpers cover pushes.

- **macOS (started 2026-12-12):** the window runs natively with local repositories
  (native menu bar, Cmd shortcuts, Finder/Terminal.app, editors found as app bundles,
  login shell environment), as `Tenon.app` (icon, ad hoc signature, zip and disk image)
  with in-app updates, CI and release jobs, and the dev loop (`run-tenon-macos.sh`).
  Missing: Developer ID signing and notarization, and a review of every screen and
  dialog on macOS.

- **Linux (started 2026-12-13):** the window builds and runs natively (Wayland and X11)
  with local repositories: its own platform texts, the file manager and a terminal
  (`$TERMINAL` or the first one found), the login shell's environment, `--install` into
  `~/.local/bin` with a desktop entry, in-app updates, CI and release jobs
  (`tenon-<v>-linux-x64.tar.gz`), and the dev loop (`run-tenon-linux.sh`, through WSLg
  in WSL). Missing: a look at it on a real desktop (GNOME, KDE) rather than WSLg, where
  the file dialogs, the window's shadow and resizing, the system theme and the file
  manager could not be tried; an aarch64 build; distribution packages (deb, Flatpak).

- **Trying the platforms (parked 2026-12-13):** how the missing looks above could be done
  from the Windows machine, none of it set up yet.
  - Linux desktop, light: a nested GNOME session inside WSL (`gnome-shell --nested`
    through WSLg; systemd is already on), for GNOME's file dialogs, the system theme and
    Nautilus. A few hundred MB of packages; a nested shell may not show shadows and
    resizing the way a real desktop does.
  - Linux desktop, real: Ubuntu Desktop (and Kubuntu for KDE) in a Hyper-V virtual
    machine. Needs the Hyper-V feature turned on (administrator, a restart) and an image
    of about 6 GB. It draws with a software Vulkan driver, so it says nothing about speed.
  - macOS: no virtual machine on Windows; the review of every screen needs a Mac, and
    signing and notarization need a paid Apple Developer account.
  - aarch64 Linux: buildable on GitHub's ARM runners; trying it needs ARM hardware or a
    slow QEMU.
  - deb and Flatpak: can be built in WSL, no virtual machine needed.

## Notes for UI work

- **gpui-kit 1.0 sources:** `~/.cargo/registry/src/index.crates.io-*/gpui-component-1.0.0`,
  `gpui-base-1.0.0`, `gpui-kit-assets-1.0.0` and `gpui-kit-1.0.0` (the driver); GPUI itself
  is the official `gpui-0.3.0` since 1.0. The kit's agent guide is under `skills/gpui-kit/`
  in its repository. From 1.0 the kit's own API follows semantic versioning; GPUI upgrades
  (which can change the GPUI API it re-exports) come only in its minor releases.
- **Driving the window:** `scripts/dev/input.sh` drives the dev window through gpui-kit's
  driver; elements are found by accessible role and label. Tenon's own interactive rows,
  tabs and buttons set `.role(...)`, `.aria_label(...)` and `.test_support()` so selectors
  reach them (`input.sh --find role:listitem`); new ones should too.
- **Menus:** gpui-kit's popup menu finds the shortcut it shows through the focus the menu
  opened from; with nothing focused it only finds it a frame later. The workspace takes
  the focus back whenever it is lost (`on_focus_lost`).
- **Virtualization (checked 2026-12-10):** every long view draws only its visible rows.
  The commit list is a `uniform_list` fed 300 commits per page as it scrolls, and the
  graph lanes are laid out incrementally as pages arrive (`GraphLayout::push`). Diffs
  and the Changes tab use the kit's `Diff`, which is a `ListState` list with syntax
  prepared on the background executor; the conflict editor is a `uniform_list` of aligned
  rows, colored in the background as well. Read-only source text (File
  Tree file content, blame) goes through one component, `ui/code_view.rs` (`CodeView`:
  a `uniform_list` with line numbers, an optional per-line margin such as blame's
  column, the diff's code font metrics and scrolling both ways). File lists, File Tree
  and file history are `uniform_list`s; History without filters fetches only the rows
  around the view from the backend's graph (`graph_rows.rs`). Not virtualized: the sidebar
  and the commit header, which stay short. Very large files are not diffed at all
  (`DiffContent::TooLarge` in `tenon-git/src/diff.rs`).
- **Phosphor names** for later steps (checked to exist): git-pull-request,
  cherries, arrows-merge, magnifying-glass-plus/-minus, lightning, palette,
  cloud-arrow-down/-up, upload-simple, user-circle, globe, link, clipboard, trash,
  pencil-simple, funnel, push-pin, stack, keyboard, question, lock, lock-open. Add them
  with `scripts/fetch-icons.sh`.

## Cross-cutting rules

- **Same path for both worlds:** every feature goes through the `Backend` trait, so Windows
  and WSL repositories behave the same. New backend features get a test that runs against
  both `LocalBackend` and `RemoteBackend` over pipes.
- **Design:** the design system lives in `docs/DESIGN.md` and the theme file in
  `crates/tenon/themes/tenon.json`. Screens follow gpui-kit's design and coding guides: no
  raw colors or pixel values in UI code, stable domain ids for list rows.
- **Tests:** backend features against real repositories created with the git CLI; pure
  logic (graph lanes, list rows) with unit tests; UI flows with gpui-kit's UI integration
  tests on Windows.
- **Performance budgets**, checked with `tenon-probe` extended per feature: change visible
  in the window ≤ 20 ms after a save in WSL; status of a large repository without blocking
  the UI; first log page < 100 ms.
- **i18n:** every new string in both `en-US` and `tr-TR` from the start.

## Decisions

- 2026-12-15: History's graph lives where the repository is: the agent (or the window's
  in-process backend for local repositories) builds and updates it with `tenon-graph`,
  and the window asks only for the rows it shows, in blocks of 128, and holds at most
  64 blocks. The window never holds all rows of an unfiltered history; filtered queries
  read every commit anyway and keep the log session. A repository without a commit-graph
  file keeps the log walk until the background write is done, since the engine would
  read every commit before its first rows.
- 2026-12-09: no MVP cut; the whole everyday workflow is in scope. Themes: Light, Dark, System.
- 2026-12-09: diffs come from the git CLI (`git diff`), not gix: identical output to what
  users know, rename detection and `--no-index` for untracked files for free; gix only
  checks sizes first so huge and binary files never reach the CLI.
- 2026-12-09: a repository without a commit-graph file gets one written in the background
  on open (`git commit-graph write --reachable`): date-order log walks drop from ~500 ms to
  ~2 ms on 100k commits.
- 2026-12-09: the agent reads the login shell's environment (`$SHELL -lic env`) once in the
  background and gives it to every git process, since `wsl.exe --exec` skips the profile
  (no `SSH_AUTH_SOCK`, a short `PATH`).
- 2026-12-09: credential prompts: git and ssh run Tenon's own executable as
  `GIT_ASKPASS`/`SSH_ASKPASS` (`SSH_ASKPASS_REQUIRE=force`); it reaches the backend over a
  loopback TCP port with a random token and the backend turns the prompt into a
  `CredentialRequested` event. TCP because std has no named pipes on Windows and the same
  code then serves both worlds.
- 2026-12-09: interactive rebase writes its todo list into `.git/tenon-rebase/` and sets
  `GIT_SEQUENCE_EDITOR=cp <todo>`; rewording is a `pick` followed by
  `exec git commit --amend --only -F <file>`, so no editor ever opens.
- 2026-12-09: `FilesChanged` events report worktree changes that keep the status the same
  (editing an already modified file), so an open diff reloads.
- 2026-12-09: Open uses the system folder dialog (it browses `\\wsl.localhost` too); typing a
  path stays available through the command palette. Clone is Ctrl+N, New repository Ctrl+Shift+N.
- 2026-12-09: git runs without a console window on Windows (`CREATE_NO_WINDOW`) and in
  its own process group on Unix; cancelling stops the whole tree (`taskkill /T`, `kill
  -- -pgid`), so `git-remote-http`, credential helpers and hooks do not linger.
- 2026-12-09: the credential dialog is verified on Windows too (tenon.exe as
  `GIT_ASKPASS` against an HTTP server asking for Basic auth). A credential helper such as
  Git Credential Manager still takes precedence.
- 2026-12-09: Pull and Push open dialogs; Pull remembers "rebase" and
  "autostash". Push names the remote and refspec explicitly, so new branches work without
  `push.autoSetupRemote`.
- 2026-12-09: file history follows renames in the gix walk: when the file appears in a
  commit, a rewrite-tracking tree diff finds its old name, and older commits are matched
  under that name (`LogPage::paths`).
- 2026-12-09: after every operation the backend refreshes status and refs itself, for
  effects the watcher ignores (e.g. `.git/worktrees`).
- 2026-12-09: git-flow is done with plain git commands (no git-flow extension needed) and
  the settings the git-flow tools use (`gitflow.branch.*`, `gitflow.prefix.*`), so both
  work on the same repository. Finishing merges with `--no-ff`; releases and hotfixes are
  merged into main, tagged, then the branch is merged into develop. After a merge
  conflict is resolved and committed, Finish again continues (merges that are already
  done are no-ops, an existing tag is kept). The UI reads the settings when the
  repository opens and after changing them.
- 2026-12-09: gix reads a repository's config once, when it is opened. Remotes and
  upstreams changed later by git commands would stay stale, so reading refs checks the
  mtime of `.git/config` and reopens the repository when it changed.
- 2026-12-09: installation and updates without an installer framework: `--install` copies
  the executable to `%LOCALAPPDATA%\Programs\Tenon` and registers it under HKCU, so no
  administrator rights are needed. The running executable is renamed to `tenon.exe.old`
  (Windows allows renaming a running executable) and removed by the new version.
- 2026-12-11: releases also ship an Inno Setup installer (`packaging/windows/tenon.iss`, as
  in Re-Link): per user, into the folder `--install` uses, so the updater handles both;
  its "Installed apps" entry is `{<windows-app-id>}_is1` (crates/tenon/Cargo.toml) and
  replaces the one `--install` wrote. After an update Tenon refreshes the version of
  whichever entry points at its folder. `--install` stays for the bare executable.
- 2026-12-10: updates come from GitHub Releases, as in the user's Re-Link project: the
  repository is public so the app needs no token; versions are semver tags; the download
  goes through the system's `curl` (no TLS library) and is checked against `SHA256SUMS`.
  Only builds made by the release workflow (`TENON_RELEASE`) check by themselves, so
  development builds never nag. This replaces the release folder of 2026-12-09.
- 2026-12-10: icons are Phosphor (regular), vendored per icon rather than the whole set.
- 2026-12-10: development builds run as `tenon-dev.exe` with `TENON_CONFIG_DIR` (settings
  and logs of their own), so the user's installed Tenon keeps running and its settings
  stay untouched while Tenon is being developed and screenshotted. They say so: the
  window title is "Tenon Dev" and the title bar shows a DEV badge (every build not made
  by the release workflow).
- 2026-12-10: a fast edit-and-look loop. `run-tenon.sh` took ~90 s for a one-file change
  (thin LTO with one codegen unit, an 8.6 MB agent embedded, a fixed 6 s wait); now ~7 s:
  a `windev` profile (workspace unoptimized and incremental, dependencies at opt-level 2,
  line tables only), sources mirrored to the Windows disk with rsync (9P reads cost ~1 s
  per build), the agent run from its Linux build through `TENON_WSL_AGENT` instead of
  embedded and installed (which also left the installed app's agent alone), and the
  screenshot taken as soon as the window appears. `rust-lld` gained nothing measurable.
- 2026-12-09: design review by Fable of all three themes: consistent. Acted on: tag and
  stash badges are neutral with a colored icon (one accent), the selected mode gets an
  accent icon, worktree rows keep their name, a disabled Commit button is neutral, empty
  Unstaged/Staged panes say so. Checked and kept: commit rows are 28 logical px (the
  review measured 33 physical px at 125% scaling), SHAs are 12px mono.
- 2026-12-10: the UI zoom sets the rem (15 px at 100%); pixel-only APIs go through
  `theme::zoomed`. Ctrl++ zooms in too, since Ctrl+= cannot be typed on the Turkish Q layout.
- 2026-12-11: every tree-sitter grammar gpui-kit ships stays enabled
  (`tree-sitter-languages`), although it doubles `tenon.exe` (46.6 MB to 99.6 MB).
- 2026-12-11: default avatars come from DiceBear's PNG API, cached like Gravatar; Gravatar
  is asked with `d=404` and is a separate preference. A user who dislikes a generated
  picture gets another seed (`<hash>-<n>`, saved per email hash).
- 2026-12-11: git runs with `LC_ALL=C`, so `tenon-git/src/failure.rs` can read its English
  messages into a `GitFailure`; the UI words it, and unknown failures show git's own text
  without the `error:`/`hint:` prefixes.
- 2026-12-11: Tenon's own look, so it does not resemble other clients: its own names
  (Start page, command palette on Ctrl+K, Stash Changes), the repository header with one
  Sync button and a view switcher instead of a toolbar of labeled buttons, the branch card,
  tabs as wide as their names with the place's logo, the Live dot, a teal accent, square
  commit nodes (the tenon), pill ref badges, rounded-square avatars, the commit on one panel
  instead of Commit / Changes / File Tree tabs, and a compact folder tree with guides and
  status badges. The whole-commit diff of the old Commit tab (and `ui/fold_scroll.rs`,
  which folded its details away) went with it; each file's diff is a click away.
- 2026-12-11: notifications stack like Sonner's without patching the kit: the ones behind
  the newest take its height while the stack is closed (`ui/toast.rs`).
- 2026-12-12: Tenon does not bundle git. Windows repositories use the system's Git for
  Windows (its config, credential manager and SSH setup are what users expect), found on
  `PATH`, then where Git for Windows installs itself, or set in Preferences
  (`tenon-git/src/program.rs`); WSL repositories use WSL's git through the agent. Without a
  usable git (2.34 or later), the Start page offers to install it with winget
  (`ui/git_setup.rs`).

## Blocked

- Nothing at the moment.

## Open questions

- Linux and macOS windows are wanted, but later (decided 2026-12-10). Both exist now:
  macOS since 2026-12-12, Linux since 2026-12-13.

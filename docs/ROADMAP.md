# Tenon roadmap

Goal: Tenon replaces other clients completely, with WSL repositories as fast and live as Windows
ones. Everything other clients does is in scope; there is no separate MVP. This plan is based on the
user's other clients setup (screenshots, 2026-12-09); the prototype that proves the architecture is
done (see "Status" in `CLAUDE.md`).

The user's other clients source folder is a folder in WSL (`\\wsl.localhost\Ubuntu\home\<user>\development\`): almost
every repository goes through WSL, so the agent path is the main path, not an edge case.

## Target layout

Close to other clients', because that is the workflow the user knows:

- **Top:** toolbar (Fetch, Pull, Push, Stash, repository/branch picker, Branch, Open in,
  Console) and repository tabs. A dot marks tabs with uncommitted changes.
- **Sidebar:** repository name, Local Changes (N), All Commits, then Branches, Remotes,
  Tags, Stashes, Submodules, with a filter box.
- **Main area, two modes:**
  - *Local Changes:* Unstaged and Staged lists, the diff of the selected file, the commit
    box below (subject, description, Amend).
  - *All Commits:* commit list with graph; below it the Commit / Changes / File Tree tabs.
- **Shortcuts** and browsers: Ctrl+T new tab, Ctrl+W close, Ctrl+Shift+T reopen,
  Ctrl+O open, Ctrl+P Quick Launch, Ctrl+, preferences, Ctrl+Shift+B new branch, F2 rename.

## Milestones

Ordered by dependency and daily value; each one leaves Tenon more useful than before.

### Progress (2026-12-09)

- **Done:** M1 (shell, tabs, Quick Launch, persisted tabs and window), M2 (Local Changes with
  hunk and line staging, commit box, Amend, diff options, conflict editor with ours/theirs
  and a merged result), M3 (History with graph, details tabs, File Tree, search), M4
  (checkout, branch, tag, merge, rebase, cherry-pick, revert, reset, fetch/pull/push with
  progress and cancel, ahead/behind, automatic fetch, remotes, credential prompts in a
  dialog), clone (into a tab with progress) and init, interactive rebase (dialog with
  pick/reword/edit/squash/fixup/drop and reordering), submodules in the sidebar,
  per-repository identity, custom commands, M7 themes and the Preferences dialog, logging to
  a file and no console window, app icon, CI on Linux and Windows.
- **Also done:** blame and file history (follows renames), stashes shown from the sidebar
  (click a branch, tag or stash to show its commit in History), worktrees (list, add from a
  branch, open in a tab, remove), patches (save a commit as a patch, apply a patch file),
  Pull and Push dialogs (remote branch, rebase, autostash, tracking, tags, force with
  lease), new tag dialog (annotated tags, push right away), git-flow (set up, start and
  finish features, releases and hotfixes), Git LFS (track a file or extension from Local
  Changes; fetch, pull, push, prune and install from Quick Launch), Local Changes as a
  folder tree (toggle in the Unstaged header, remembered), recent commit messages to reuse
  (clock button in the subject field), comparing a commit with HEAD or the working tree
  or with the commit selected before the right click (all files in one diff).
  Preferences also cover syntax highlighting on/off, the code font size and the commit
  order (date or topological). Selected files can be stashed on their own from Local Changes.
  Remotes can be renamed and their URL changed (Edit… in the remote's menu).
  Git LFS locks: lock, unlock and force unlock a file from its Local Changes menu.
  Commits open on their hosting service (GitHub, GitLab, Bitbucket and Bitbucket Server,
  Gitea), and branch, remote branch and tag menus copy the name. A branch's menu sets or
  removes its upstream (Track remote branch), and a branch that is only behind its
  upstream can be fast-forwarded without checking it out.
  The HEAD commit's message can be edited from History (Edit message…); staged changes
  stay out of it.
  Installation and updates: `tenon.exe --install` installs for the current user (no
  administrator rights) with a Start menu shortcut and an "Installed apps" entry
  (`--uninstall`). Releases are GitHub Releases made by pushing a version tag
  (`RELEASING.md`); release builds look for a newer one at start and every 12 hours and
  offer it in a dialog with its notes (Update and restart, or Later, which leaves an
  Update badge in the title bar). Quick Launch has "Check for updates".
- **In progress:** M8, the user's UI feedback after using the first releases (below).
  Steps 1 to 8 (icons, window shell, UI zoom, folder pickers, scrollbars, Local Changes
  polish, Preferences in tabs, one diff component) are done, plus a menu on repository
  tabs and one code view; steps 9 (the Commit tab with avatars) and 10 (History context
  menus and search highlight) are done too, step 11 (Sidebar) is next.

### M0: Foundations (short)

- mimalloc as the agent's global allocator, closing the ~1.75x musl slowdown (done:
  status 7.1 ms vs 6.5 ms for glibc; `scripts/musl-gcc.sh` builds it without root).
- No console window for `tenon.exe` (`windows_subsystem = "windows"`); logs go to
  `%LOCALAPPDATA%\tenon\logs`, the agent's stderr is captured into the same place.
- Settings file and persisted app state (open tabs, window bounds) under `%APPDATA%\tenon`.
- App icon and Windows manifest (DPI awareness).
- GitHub Actions: tests and clippy on Linux, a Windows build.

### M1: App shell

- Familiar layout: toolbar, repository tabs, sidebar, the two main modes (empty at first).
- Tabs are restored on start; Ctrl+Shift+T reopens closed ones; the uncommitted-changes dot
  updates live (every open repository is already watched).
- Quick Launch (Ctrl+P): repositories under the configured source folders, scanned by the
  agent on ext4 (fast), plus commands. gpui-kit's `Command` component.
- **Backend:** the per-repository event grows from "status changed" to "repository state
  changed": status, HEAD, branches, remotes, tags, stashes. The watcher already sees
  `refs/`, `packed-refs` and `HEAD`.

### M2: Local Changes

- Unstaged and Staged lists, flat or as a folder tree.
- Diff with gpui-kit's `Diff`: syntax highlighting (tree-sitter), inline word highlights,
  change markers in the scrollbar.
- Stage, unstage and discard files: double click, buttons, context menu.
- Hunk and line staging: build a patch and apply it with `git apply --cached` (other clients does the
  same).
- Commit box: subject, description, Amend.
- **Backend:** the first write operations. They run inside the agent with the git CLI, so
  the user's hooks, config and signing apply unchanged. Diffs are computed with gix
  (blob diff) in the agent; large and binary files are detected and not rendered as text.

### M3: History

- Paged commit log. Target: first page under 100 ms; smooth scrolling on large histories.
- Commit graph: lane layout computed in a pure, tested function in the core, drawn with
  GPUI canvas/paint (gpui-kit has no graph component).
- Commit details: Commit (author, refs, SHA, parents, message), Changes (changed files and
  diff, same component as M2), File Tree (the whole tree at that commit, loaded lazily per
  folder).
- Sidebar lists branches, remotes, tags and stashes, live.

### M4: Branches and remotes

- Checkout; new branch and tag; rename; delete; merge; rebase; cherry-pick; revert; reset
  (soft, mixed, hard). Context menus, with disabled
  items where an action does not apply. Spaces in new branch names become `-`.
- Fetch, pull and push with progress and cancellation; ahead/behind indicators.
- Automatic fetch, run by the agent.
- **Backend:**
  - Protocol: progress messages for long calls and a `Cancel` call.
  - Credential prompt relay: when git needs a username, password or passphrase, a
    `GIT_ASKPASS`/`SSH_ASKPASS` helper in the agent forwards the prompt to the UI and the
    answer back. SSH agents and credential helpers configured in WSL keep working as they
    are.

### M5: History tools

- Stash: save (with message, including untracked), apply, pop, drop, show.
- Blame and file history.
- Commit search (message, author, SHA, path).

### M6: Advanced operations

- Merge conflict editor (ours/theirs/result, per-hunk picks).
- Interactive rebase (reorder, squash, fixup, reword, drop, edit) with a Tenon-run editor
  instead of a separate editor program.
- Submodules: list, update, open as a repository.
- Custom commands (user-defined git/shell commands with placeholders).

### M7: Preferences, polish, distribution

- Themes: Tenon Light, Tenon Dark and System (follows the OS live). All colors come from
  theme tokens; the theme file is embedded.
- Preferences window: theme, language, source folders, diff font size, syntax highlighting
  on/off, commit sort order, automatic fetch.
- Keyboard navigation and focus across all panes; accessibility labels.
- Distribution: an installer and automatic updates.

The theme system itself lands early (with M1) so every screen is built on tokens from the
start; M7 only adds the preferences UI around it.

### M8: UI feedback (2026-12-10)

The user's list after the first releases, compared with other clients side by side (screenshots of
other clients 2.25 taken the same day; see "other clients reference" below). In development order: each
step builds on the ones before it, and each is committed and pushed when it is done.

1. ✅ **Icons:** Phosphor (regular weight, MIT; chosen by the user on 2026-12-10 over Tabler,
   Codicons and Material Symbols), vendored as SVGs.
   - Only the icons Tenon uses go under `crates/tenon/assets/icons/`, together with
     Phosphor's license.
   - `scripts/fetch-icons.sh NAME…` adds icons from the pinned `@iconify-json/ph`
     package.
   - `build.rs` generates a `Ph` enum from that folder; it implements gpui-kit's
     `IconNamed`.
   - Tenon's asset source serves `ph/*.svg` and maps the icon paths gpui-kit's own
     components ask for (chevrons, checks, close, search…) to Phosphor. The kit's window
     buttons keep their own icons, and anything unmapped falls back to the kit.
   - All `IconName::…` uses in Tenon move to `Ph::…`. Only gpui-kit's default icon bundle
     stays registered (`Assets`, not `AllAssets`), so ~1800 unused Lucide icons leave the
     binary.
2. ✅ **Window shell:**
   - Title bar: a horizontal menu bar on the left (File, View, Repository, Window,
     Help, with shortcuts shown), "Tenon" centered, the update badge, theme and window
     buttons on the right.
   - Below it a toolbar whose buttons show an icon and a label.
   - Repository tabs on a row of their own.
   - Done with gpui-kit's `AppMenuBar` (`ui/app_menu.rs`): every item is an action the
     workspace handles, with other clients' shortcuts (Ctrl+Shift+F/L/P/H/B, Ctrl+Alt+O/T); the
     menus hold only what Tenon can already do. The toolbar belongs to the active
     repository and is drawn above the tabs; the repository and branch sit in a box in
     the middle. Not yet from other clients' toolbar: the sidebar toggle, Quick Launch, Open in ▾,
     Appearance ▾ and Work ▾ buttons.
3. ✅ **UI zoom:** Ctrl+= / Ctrl+- / Ctrl+0 and View menu items; the level is remembered.
   - The zoom sets the rem (15 px at 100%) and the code font; nearly every size is in
     rems, the few pixel-only APIs (form label widths, panel sizes, dialog widths) go
     through `theme::zoomed`. Levels from 67% to 250% as in a browser
     (`settings::zoom_step`), saved as `zoom` in the settings.
   - Ctrl++ also zooms in: on the Turkish Q layout "+" is Shift+4 and "=" is Shift+0,
     and Windows never delivers Ctrl+Shift+0, so Ctrl+= cannot be typed there.
4. ✅ **Folder pickers:**
   - Adding or opening a repository uses the system folder dialog instead of asking
     for a path.
   - Path fields (source folders, clone destination) get a folder button, and typing or
     pasting a path still works.
   - The "+" tab and Quick Launch's Open Repository now open the dialog like Ctrl+O; the
     typed-path dialog remains only where there is no system dialog. Source folders get
     a button that appends a folder (`dialogs::pick_folder`, shared with Clone). The
     worktree path stays typed: it names a folder that does not exist yet, in the
     repository's own (Linux, for WSL) syntax.
5. ✅ **Scrollbars everywhere:** every scrollable pane (commit graph, file lists, sidebar,
   diffs, dialogs) has a scrollbar that can be dragged with the mouse.
   - The theme's `scrollbar_mode` is `Always`, so bars do not fade out. Virtualized lists
     (commit list, commit files, File Tree, file content, file history, blame) go through
     `scroll::with_scrollbar` with their scroll handle; plain panes (sidebar, Commit tab,
     dialogs) use `overflow_y_scrollbar`.
   - Code font with zoom: the kit's diff draws at `rem * mono_font_size / 16`, so it
     already follows the zoom through the rem. `mono_font_size` is the preferred size
     times 16/15 (Tenon's rem is 15 px) and not multiplied by the zoom again; before,
     it was zoomed twice.
6. ✅ **Local Changes polish:**
   - The Unstaged/Staged divider snaps to the middle.
   - Larger stage and unstage targets.
   - Ctrl+click and Shift+click selection, and folders can be selected in the tree.
   - Stage All becomes Stage (or Stage N) when files are selected.
   - Rapid repeated double clicks no longer stage files by accident.
   - Done: rows and their stage buttons are a size larger; the pane header
     always has Stage all / Unstage all as an icon with a tooltip, and a Stage (or
     Stage N) button while files are selected. The divider snaps to the middle while it is dragged, within 1.5 rem of it
     (a split of our own with the kit's `resize_handle`; the kit's resizable group
     cannot be moved during a drag). Ctrl and Shift selection already worked; folders
     of the tree now select, stage (button, double click) and have a menu for the files
     inside, and are drawn selected only when clicked themselves.
   - A double click stages only when both clicks hit the same row and only on the
     second click, so a third click on the file that moved up is a plain click.
   - Hunk actions: the hunk under the pointer is tinted and shows Stage and
     Discard… (Unstage for staged files) at its top right; right-click there opens the
     hunk menu. The old `+` in the gutter looked like a second change sign and is gone.
   - A live update of the shown file keeps the diff's scroll position (the line at
     the top) instead of jumping back to the start.
7. ✅ **Preferences in tabs** (General, Appearance, Git, Integrations):
   - Language as a select, not radio buttons.
   - Automatic fetch as a select.
   - Source folders with a folder picker.
   - Show +/− marks in diffs.
   - Commit sort order.
   - Global git identity (`user.name`, `user.email`).
   - Done: General (language and automatic fetch as selects, source folders with a
     folder button), Appearance (theme, code font size, syntax highlighting, +/− marks:
     `DiffChangeIndicator::Signs` or `None` in every diff), Git (commit order as a
     select, global identity), Integrations (custom commands).
   - The global identity is shown per place, since Windows and every WSL distribution
     have their own `~/.gitconfig`: Windows, then each distribution with a repository
     tab or a source folder. New `Backend::global_config` / `set_global_config`
     (`git config --global`, through the agent for WSL; `Router::environment` picks the
     backend). Only changed keys are written; an empty field unsets the key.

8. ✅ **One diff component:**
   - The diff toolbar of Local Changes (its icons and options) is reused in History's
     Changes tab.
   - "Show entire file".
   - The Changes tab gets the folder view.
   - Done: `ui/diff_view.rs` draws every diff (Local Changes, History's Changes tab,
     file history, Compare) with the preferences applied and gives them one header and
     toolbar: previous/next change, ignore whitespace, fewer/more context lines, show
     entire file (git with a context larger than any file), wrap, side by side. The
     options are shared preferences, so every open diff follows a change (and reloads
     when git's options changed). The kit's own three-line folding is off, so the
     context buttons now really change what is shown. The Changes tab has the list /
     tree toggle (the same preference as Local Changes, built with `ref_tree`).
9. ✅ **Commit tab, with avatars:**
   - Author with avatar, name, email and date; refs, SHA (copy) and parents (click to
     jump).
   - The message, then the changed files with diffs that expand inline (Expand All).
   - Gravatar avatars (identicon fallback, cached) here and in the commit list.
   - Done: the top of the tab (author with a large avatar, "committed by" when it is
     someone else, refs, SHA, parents, message) keeps its full height (it only shrinks
     and scrolls when the files would get less than 10 rem); below it the whole commit (against its first parent) is one diff with a
     header per file, folded until opened, with Expand all / Collapse all next to the
     shared diff toolbar. Avatars: `avatar.rs` (SHA-256 of the email, `d=identicon`,
     downloaded with the system curl through the new `net.rs`, cached for 7 days in
     `%LOCALAPPDATA%\tenon\avatars`) and `ui/avatars.rs` (initials on a color of
     their own while loading, offline or with the new "Load avatars from Gravatar"
     preference off). The commit list shows a small avatar before the author. The
     whole file header row opens and folds its file (our own header content through
     the kit's `render_header`, in every diff with several files).
   - Also: `ui/split.rs` holds the draggable dividers that follow the pointer: the
     Unstaged/Staged lists, the Commit tab's details over its files (no longer capped
     at half the height), and the repository sidebar's right edge (12 to 32 rem; the
     width is saved in the settings when the drag ends and shared by every tab).
10. ✅ **History context menus and search highlight:**
    - The commit menu: the commit's refs as submenus (branch: fast-forward,
      pull, push, rename, copy; remote branch: checkout, checkout as worktree, delete,
      copy; tag), then New Branch, New Tag, and Interactive Rebase with its quick
      actions (reword, edit, squash into parent, fixup into parent, drop).
    - Then Checkout, Cherry-pick, Revert, Save as Patch, Compare to Local Changes, Copy
      SHA and Copy Commit Info.
    - The filter text is highlighted in matching commits.
    - Done: the commit menu starts with the commit's refs (icon and name: `main`,
      `origin/main`, `v1.0`), each a submenu with the sidebar's own menu for it. Labels
      are short and name the current branch where it changes (Merge into main, Reset
      main to here); merge and rebase are hidden on `HEAD` itself. An Interactive rebase submenu holds the dialog and quick actions (reword,
      edit, squash or fixup into the parent, drop…) that run as an interactive rebase
      picking every other commit (from the root with `--root` when needed); merge
      commits get none, and melding needs an ordinary parent. Squash offers both messages
      to edit; Drop names the commit. Rewording `HEAD` still edits it in place. After a
      rewrite the selection moves to the commit that took the old one's place, and a
      stopped rebase says what to do next (resolve conflicts, or amend and Continue). Then checkout, merge,
      rebase, cherry-pick, revert, reset ▸, save as patch, compare, copy SHA/message,
      open in browser. Search matches are marked in the message and author (and the
      SHA when it starts with the text). Not yet: other clients' branch submenu items Pull and
      Push, Checkout as Worktree for remote branches, and Copy Commit Info.
11. ✅ **Sidebar:**
    - Drag and drop (2026-12-11): a local branch dropped on another branch opens a menu
      where it was let go, offering Merge into / Rebase / Interactively rebase for the
      checked-out one of the two (nothing when neither is checked out); dropped on a
      remote it offers Push to that remote (the Push dialog with that remote chosen).
      While dragging, the row moves with the pointer from where it was grabbed, as a
      translucent accent-colored ghost.
    - The branch menu, with short labels: Check out, Check out in new
      worktree… | Fast-forward to {upstream}, Pull… (checked-out branch), Push to
      {remote}…, Create pull request (GitHub, GitLab, Bitbucket and Bitbucket Server
      compare pages) | Merge into, Rebase onto, Interactively rebase onto… | New
      branch…, Rename…, Tracking ▸, Copy name | Delete….
    - The remote menu: Fetch | Edit…, Delete… | Open in browser, Add
      remote… | Copy URL. other clients' "Fetch Automatically" per remote is not there (auto
      fetch is per repository in Preferences).
    - The counts next to the section headers are hidden by default; Preferences >
      Appearance > Sidebar shows them.
    - A branch's menu (in the sidebar and in the commit menu's ref submenus) starts with
      the branch name and three toggles that keep the menu open: Pin (pinned branches
      come first in Branches, by full name), Filter (All Commits starts only from the
      filtered branches; `LogQuery::only`) and Hide (All Commits leaves the branch out
      of its starting points; `LogQuery::hidden`; the checked-out branch always shows).
      Filter and Hide exclude each other. Marked branches show the marks' icons. Stored
      per repository path in the settings (`branch_views`); marks follow a rename, and
      refs that no longer exist are ignored. Local branches only for now.
12. ✅ **Hosting services on custom servers:** map a host (e.g. a company Bitbucket Server)
    to its kind, so "Open in browser" and pull request links work for it.
    - Done 2026-12-11: Preferences > Integrations > Hosting services, a list of rows
      (Host, Service as a dropdown: GitHub/Gitea/Forgejo, GitLab, Bitbucket Cloud,
      Bitbucket Server / Data Center, and an optional Web address) with Add server and a
      remove button per row; a pasted remote or web URL in Host keeps only the host. A
      `:port` on the host matches only that port; the web address covers SSH hosts that
      differ from the web host and Bitbucket context paths. Stored as `hosting` in the
      settings and used by every page link (repository, commit, pull request). Without
      a mapping the old guesses stay, and Bitbucket Server HTTP URLs under a context
      path (`/bitbucket/scm/…`) are now recognized too.
13. ✅ **Submodules:** check that the existing support covers adding, init/update, sync,
    removing and opening, and fill the gaps.
    - Done 2026-12-11. There already was the sidebar section (not initialized /
      modified marks), opening by double click and one Update that updated all of them.
      Added: Add submodule… (URL, path that follows the URL's name, optional branch;
      `git submodule add`), Update for just that submodule (`SubmoduleUpdate::paths`),
      Update all, Sync URLs (`git submodule sync --recursive`), Copy path and Remove…
      (`deinit -f` + `git rm -f`, staged, after a confirmation). The Submodules header
      has Add / Update all / Sync, and Repository > Submodules offers the same, so a
      repository without submodules can add one. Checked on screen with a real clone.
    - Not done: `.git/modules/<name>` stays after Remove (git keeps it too; adding the
      same name again then needs `--force`).
- ✅ **Repository tab menu** (the user's request): right-click on a tab offers Copy
  repository path, Copy Linux path (WSL), Open in File Explorer, Open in Console, Open in
  browser (the hosting service's page of the default remote, `hosting::repo_url`), Close
  tab, Close other tabs and Close tabs to the right.
14. ✅ **Repository Manager** (the user's request; other clients opens it from the tab bar's "+"):
    a tab of its own instead of a folder dialog.
    - Left: "Repository Manager" title, a Recent group (recently opened) and a
      Repositories group (everything found in the source folders, as a folder tree).
      Right-click on a repository: Open (Enter), Open in File Explorer (Ctrl+Alt+O),
      Move to Workspace, Rename (F2), Remove… (Delete), Rescan Repositories…, Copy
      Repository Path, and a row of color labels.
    - Right, for the selected repository: name, path with a button that opens it, an
      Open button; a box with Uncommitted Files, Commits, Initial Commit and Last
      Commit (relative dates), and Remotes with links to the hosting service (site,
      Issues, Pull Requests).
    - Two tabs below. Summary: cards for Branches (name, last commit subject, author,
      date), Tags, and the last five Commits. Statistics: a date range picker, Commits
      per month as a line per author, All contributors (author and count) and Top
      contributors as a pie chart.
    - Tenon: "+" and Ctrl+T open it (the folder dialog stays as "Open…" in it and in
      the File menu). Its data comes through the backend per repository, so WSL
      repositories are read by their agent; statistics are computed in the backend
      from the log, not in the UI.
    - Done (2026-12-11): `ui/manager.rs`, a tab of its own (not saved with the open
      tabs) opened by "+", Ctrl+T and File > Repository Manager; Ctrl+O keeps the folder
      dialog. `Backend::overview` / `statistics` (`tenon-git/src/overview.rs`) feed the
      info box, the Branches / Tags / Latest commits cards, commits per month per author
      (top five), all contributors and a donut of the top contributors, with All time /
      last year / 6 months / 30 days. Double-click or Open replaces the manager tab with
      the repository. Row menu: Open, Open in File Explorer, Copy path (and Linux path),
      Remove from Recent, Rescan. Not done: Move to Workspace, Rename, color labels and
      the menu's shortcuts (no workspaces or labels yet); source folders are listed one
      level deep, not as a nested tree.
15. ✅ **Reordering repository tabs** (the user's request): drag a tab left or right to move
    it, with a marker where it will land; the order is saved with the open tabs.
    Done (2026-12-11): the tab follows the pointer as a translucent ghost, an accent bar
    on the side of the tab under the pointer shows where it lands, the active tab stays
    active.
16. ✅ **Syntax highlighting that works** (the user's report, 2026-12-11): diffs show plain
    text even with the preference on (e.g. Rust files in Local Changes). Find out why
    the kit's highlighter gives nothing (language detection from the path, grammars
    not bundled, the background preparation, the theme's highlight colors) and fix
    it for every diff and the code view.
    Done (2026-12-11): the cause was that gpui-kit ships its grammars behind Cargo
    features and none were on, so the highlighter fell back to a stub that colors
    nothing. The workspace now enables `tree-sitter-languages` (about 35 grammars).
    The code view (blame) had no highlighting at all; it now colors lines with the
    same highlighter in the background (`code_view::syntax_styles`, the language from
    `paths::syntax_language`).
17. ✅ **Better default avatars** (the user's report, 2026-12-11): Gravatar's identicons
    (`d=identicon`) look noisy. Ask Gravatar with `d=404` and remember a 404 like a
    download (so offline and "no Gravatar" behave the same), and draw our own default
    locally: initials on a color seeded by the email hash (as now), or a calm generated
    shape in the style of Boring Avatars / DiceBear (seeded by the hash, drawn with
    GPUI paths, no network). GitHub noreply emails (`<id>+<user>@users.noreply.github.com`)
    can use `https://avatars.githubusercontent.com/u/<id>`, which is the person's real
    picture. References: Gravatar's `d=` options (docs.gravatar.com/sdk/images), Gogs
    replacing Gravatar with generated avatars (gogs/gogs#8693), DiceBear styles.
    - Decided (2026-12-11): the default comes from DiceBear (dicebear.com). Which style
      is still to be chosen with the user; then either its HTTP API
      (`api.dicebear.com/9.x/<style>/svg?seed=<hash>`, cached like Gravatar) or the
      style's SVG parts drawn locally, so it works offline.
    - Done (2026-12-11): Gravatar is asked with `d=404`; a 404 leaves a `.no-gravatar`
      marker, and the picture then comes from DiceBear's PNG API
      (`api.dicebear.com/9.x/<style>/png?seed=<hash>&size=96`), cached per style.
      Preferences > Appearance > Default avatar picks the style (Glass by default; also
      Shapes, Rings, Identicon, Thumbs, Notionists, Lorelei, Bots, Emoji, or Initials,
      which downloads nothing). Gravatar is a separate checkbox: with it off, every
      author gets the chosen style. Changing either swaps the avatars at once. GitHub noreply
      pictures are not done yet.
18. ✅ **Commit tab scrolls as one:** the details and message are always shown in full
    (since 2026-12-11 they keep their full height, and only shrink and scroll when the
    pane is too short). The whole tab (details, message, the changed files
    and their diffs) should scroll together, so a long message never pushes the files
    out of reach; this needs the files' diff to sit inside the tab's scroll instead of
    filling a fixed height.
    - Done (2026-12-11): the kit's diff list keeps its scroll position to itself, so
      the details fold instead (`ui/fold_scroll.rs`): the wheel scrolls them away
      before the files, and back once the files stop moving at their top.
19. ✅ **Dialog polish** (the user's request, 2026-12-11): our dialogs need a general pass,
    modeled on other clients' (e.g. Create Branch): the app icon on the left; a bold title with a
    one-line hint under it ("Use '/' as a path separator to create folders"); a form of
    right-aligned labels and fields with icons inside them (branch icon in the name
    field, the base shown as icon + name); options as checkboxes under the fields; the
    primary button disabled until the input is valid, then Cancel, bottom right; a close
    button top right; consistent widths, spacing and Enter/Esc everywhere.
    - Done (2026-12-11): `dialogs::{heading, footer, width, follow_input}` give every
      form and confirmation dialog the app icon, a bold title with a hint, one width,
      and the action (off until the input is valid) before Cancel. New branch is its
      own dialog (name with a branch icon, "Starting at" as icon + name, "Check out"
      option, refuses names git would reject or that exist). Confirmations use the same
      frame instead of the kit's alert. Preferences, Compare, file views and the update
      window are views, not forms, and keep their plain title.
20. ✅ **Repository tab tooltip** (the user's request, 2026-12-11): hovering a repository tab
    shows its full path as opened (e.g. `\\wsl.localhost\Ubuntu\home\ada\src\app`),
   . Done: the tab's tooltip is the path it was opened with;
    the manager tab has none.
21. ✅ **Bigger detail tabs** (the user's request, 2026-12-11): the Commit / Changes / File
    Tree tabs under History (and similar underline tab bars) are small; give them more
    height, padding and a slightly larger font so they read as tabs.
    Done: History's detail tabs and the file view's History / Blame tabs use the kit's
    large underline size (44 px, base font) instead of small; the Preferences and
    repository manager tabs were already the regular size.
22. ✅ **Folder tree alignment** (the user's report, 2026-12-11): in the Local Changes folder
    tree the folder and file icons do not line up per depth: a folder's icon sits at a
    different x than the file icons of the same depth (file rows reserve the status letter
    column, folder rows do not), so `src` looks indented further than its own files. Give
    folder and file rows the same columns so icons at one depth share a left edge.
    Done: the status letters keep one column at the left edge and only the
    icon and name are indented, for files and folders alike; the folder row no longer
    adds an empty spacer at depth 0, whose gap pushed root folders right of root files.
23. ✅ **Remember the page per repository** (the user's request, 2026-12-11): each
    repository opens on Local Changes or All Commits, whichever it was left on (saved
    with its branch marks in `branch_views`).
24. ✅ **Pick another generated avatar** (the user's request, 2026-12-11): someone may not
    like the DiceBear picture their email hash gives them. Let them change it, e.g. a
    "Shuffle" or a small gallery of seeds next to their own avatar (Preferences, or a
    right click on an avatar), remembered per email as a seed override (`seed=<hash>-<n>`)
    in the settings; an avatar from Gravatar stays as it is.
    Done: clicking a generated avatar in the Commit tab gives another one (tooltip
    "Click for another generated avatar"); its right-click menu has Another avatar and
    Back to the first avatar. The count is saved per email hash (`avatar_seeds`) and
    DiceBear's seed becomes `<hash>-<n>`; Gravatar pictures and initials do not react.
25. ✅ **Readable git failures** (the user's report, 2026-12-11): a failed operation
    showed git's raw output ("error: … hint: … fatal: revert failed"). `tenon-git`
    now reads it into a `GitFailure` (local changes or untracked files in the way,
    conflicts, unresolved conflicts, an operation under way, nothing to commit, push
    rejected, diverged, no upstream, authentication, repository not found, network, name
    taken, branch not merged, merge commit, locked index), and the notification says what
    happened and what to do; anything else shows git's words without the prefixes.
26. ✅ **About dialog** (the user's request, 2026-12-11): Help > About Tenon opens a dialog
    with the app icon, the version (marked as a development build outside releases), what
    Tenon is for and what it is written in. "Tenon on GitHub" left the Help menu.

#### Working notes for M8

- **gpui-kit 0.13 sources:** `~/.cargo/registry/src/index.crates.io-*/gpui-component-0.13.0`
  and `gpui-kit-assets-0.13.0`; the kit's agent guide is under `skills/gpui-kit/` in its
  repository.
- **Menus:** gpui-kit's popup menu finds the shortcut it shows through the focus the menu
  opened from; with nothing focused it only finds it a frame later. The workspace takes
  the focus back whenever it is lost (`on_focus_lost`).
- **Virtualization (checked 2026-12-10):** every long view draws only its visible rows.
  The commit list is a `uniform_list` fed 300 commits per page as it scrolls, and the
  graph lanes are laid out incrementally as pages arrive (`GraphLayout::push`). Diffs,
  the conflict editor and the Changes tab use the kit's `Diff`, which is a `ListState`
  list with syntax prepared on the background executor. Read-only source text (File
  Tree file content, blame) goes through one component, `ui/code_view.rs` (`CodeView`:
  a `uniform_list` with line numbers, an optional per-line margin such as blame's
  column, the diff's code font metrics and scrolling both ways). File lists, File Tree
  and file history are `uniform_list`s. Not virtualized: the sidebar
  and the Commit tab, which stay short. Very large files are not diffed at all
  (`DiffContent::TooLarge` in `tenon-git/src/diff.rs`).
- **Phosphor names** for later steps (checked to exist): git-pull-request, git-fork,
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

- 2026-12-09: no MVP cut; all other clients features are in scope. Themes: Light, Dark, System.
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
  path stays available through Quick Launch. Clone is Ctrl+N, New repository Ctrl+Shift+N.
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

## Blocked

- Nothing at the moment.

## Open questions

- Linux and macOS windows are wanted, but later (decided 2026-12-10).

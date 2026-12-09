# Tenon roadmap

Goal: everything the user does in other clients every day, in Tenon, without pressing F5 on WSL
repositories. Feature parity with other clients is not the goal; the daily workflow is. This plan is
based on the user's other clients setup (screenshots, 2026-12-09); the prototype that proves the
architecture is done (see "Status" in `CLAUDE.md`).

The user's other clients source folder is `\\wsl.localhost\Ubuntu\home\deniz\development\`: almost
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

### M0: Foundations (short)

- mimalloc as the agent's global allocator, closing the ~1.75x musl slowdown (needs
  `musl-tools` in WSL to build).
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

- Checkout; new branch and tag; rename; delete. Context menus, with disabled
  items where an action does not apply. Spaces in new branch names become `-`.
- Fetch, pull and push with progress and cancellation; ahead/behind indicators.
- Automatic fetch, run by the agent.
- **Backend:**
  - Protocol: progress messages for long calls and a `Cancel` call.
  - Credential prompt relay: when git needs a username, password or passphrase, a
    `GIT_ASKPASS`/`SSH_ASKPASS` helper in the agent forwards the prompt to the UI and the
    answer back. SSH agents and credential helpers configured in WSL keep working as they
    are.

### M5: Stash, preferences, polish

- Stash: save (with message, including untracked), apply, pop, drop, show.
- Preferences window: source folders, diff font size, syntax highlighting on/off, commit
  sort order, automatic fetch, language.
- Keyboard navigation and focus across all panes; accessibility labels.
- Distribution: an installer and automatic updates.
- With this milestone the user can stop using other clients for daily work.

### After the MVP

Interactive rebase, merge conflict editor, blame, submodules, custom commands, Linux and
macOS windows.

## Cross-cutting rules

- **Same path for both worlds:** every feature goes through the `Backend` trait, so Windows
  and WSL repositories behave the same. New backend features get a test that runs against
  both `LocalBackend` and `RemoteBackend` over pipes.
- **Tests:** backend features against real repositories created with the git CLI; pure
  logic (graph lanes, list rows) with unit tests; UI flows with gpui-kit's UI integration
  tests on Windows.
- **Performance budgets**, checked with `tenon-probe` extended per feature: change visible
  in the window ≤ 20 ms after a save in WSL; status of a large repository without blocking
  the UI; first log page < 100 ms.
- **i18n:** every new string in both `en-US` and `tr-TR` from the start.

## Open questions

- Which other clients features does the user use daily beyond the above (e.g. interactive rebase,
  blame)? That decides what moves into the MVP.
- Dark theme only at first, or follow the system theme?
- Are Linux or macOS windows needed at all?

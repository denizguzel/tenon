# Tenon roadmap

Goal: Tenon replaces other clients completely, with WSL repositories as fast and live as Windows
ones. Everything other clients does is in scope; there is no separate MVP. This plan is based on the
user's other clients setup (screenshots, 2026-12-09); the prototype that proves the architecture is
done (see "Status" in `CLAUDE.md`).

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
- **Not started:** nothing from other clients' feature set is left; see "Open questions".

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
- 2026-12-09: design review by Fable of all three themes: consistent. Acted on: tag and
  stash badges are neutral with a colored icon (one accent), the selected mode gets an
  accent icon, worktree rows keep their name, a disabled Commit button is neutral, empty
  Unstaged/Staged panes say so. Checked and kept: commit rows are 28 logical px (the
  review measured 33 physical px at 125% scaling), SHAs are 12px mono.

## Blocked

- Nothing at the moment.

## Open questions

- Linux and macOS windows are wanted, but later (decided 2026-12-10).

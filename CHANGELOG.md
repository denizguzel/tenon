# Changelog

What changed in each Tenon release, newest first. Each section is also that
release's notes on GitHub (and in Tenon's update dialog): the release workflow
publishes it, and `scripts/release.sh` refuses to tag a version that has none.

## Unreleased

Rename this section to the next version (`## 0.2.0 — <date>`) when releasing.

### New

- **A new look of Tenon's own:** a menu bar (File, View, Repository, Window,
  Help) with shortcuts; repository tabs as wide as their names, marked with the
  Linux or Windows logo of where they live, that can be dragged into a new
  order; a slim header with one **Sync** button (pulls when behind, pushes when
  ahead, fetches otherwise; Fetch, Pull, Push and Stash Changes in its menu)
  and a Local Changes | All Commits switcher; a branch card at the top of the
  sidebar to switch or create branches; a teal accent, square commit nodes in
  the graph and pill-shaped ref badges.
- **Live** in the status bar: its dot lights up whenever a change arrives.
- **Start page** (the **+** tab, Ctrl+T): recent repositories, everything in
  your source folders, an overview and statistics per repository.
- **Command palette** on Ctrl+K (Ctrl+P works too).
- **Zoom** the whole window with Ctrl+= / Ctrl+- / Ctrl+0.
- **A commit on one panel:** the author's picture, message, refs, SHA and
  parents above its changed files (or all files), the selected file's diff or
  content beside them. Avatars come from
  Gravatar (optional) or are generated in a style of your choice; click a
  generated one to get another.
- **Syntax highlighting** in every diff and in blame.
- **One diff toolbar everywhere:** previous/next change, whitespace, context
  lines, the entire file, wrapping, side by side, +/− marks.
- **Richer context menus** for commits, branches, remotes and tabs; drag a
  branch onto another to merge or rebase, or onto a remote to push.
- **Pin, filter and hide branches** in the sidebar.
- **Hosting services on your own servers** (GitHub, GitLab, Bitbucket, Gitea)
  for web and pull request links.
- **Submodules:** add, update one or all, sync and remove.
- **New branch dialog** with a check of the name, and one look for every dialog:
  a soft card with the action's icon next to a large title, labels above the fields,
  and a footer band with Cancel then the action.
- **Help > About Tenon.**

### Changes

- **Failed git commands are explained:** "Local changes are in the way",
  "Push rejected"… with what to do next, instead of git's raw output.
- Notifications stack neatly; hover to see them all.
- Each repository opens on the page you left it on.
- Preferences list their sections on the left and show each as cards of
  settings with switches, a list of source folders, a preview of the default
  avatar (click for another), the date and time format, sidebar counts and
  your global git identity for Windows and each WSL distribution.
- Local Changes' folder tree is compact: a folder holding only a folder shares
  its line (`crates/tenon`), folders close with a caret, guides show the
  levels, and each file's status is a colored badge at the end of its row.

## 0.1.1 — 2026-12-10

### Notes

- A release to try the in-app update: Tenon 0.1.0 offers it in a dialog, and
  **Update and restart** installs it. Nothing else changed.

## 0.1.0 — 2026-12-10

The first release.

### New

- **WSL repositories as fast as Windows ones.** Repositories inside WSL are
  served by an agent running in WSL, so changes show up on their own (no F5)
  and status, history and diffs are read directly from the Linux disk.
- **The everyday git workflow:** Local Changes with hunk and line staging,
  commit and amend, a conflict editor; History with the graph, details, file
  tree and search; branches, tags, remotes, stashes, worktrees and submodules;
  fetch, pull and push with progress and credential prompts; interactive
  rebase, git-flow, Git LFS, blame, file history, patches and custom commands.
- **Light, Dark and System themes**, in English and Turkish.
- **Updates from GitHub.** Tenon looks for a newer release at start and every
  12 hours and offers it in a dialog; **Later** keeps an **Update** badge in
  the title bar.

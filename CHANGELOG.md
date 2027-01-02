# Changelog

What changed in each Tenon release, newest first. Each section is also that
release's notes on GitHub (and in Tenon's update dialog): the release workflow
publishes it, and `scripts/release.sh` refuses to tag a version that has none.

## 0.22.4 — 2027-01-02

### Fixes

- **Diffs in Local Changes no longer lag while files are changing.** Every change in the
  repository started the diff you were waiting for over, so during a build or a test run
  it could take long to appear, or not appear at all. It is now shown as soon as it is
  read, then brought up to date. Clicking another file stops reading the previous one.
- **Large diffs open more smoothly.** They are now read in the background in every view, and
  syntax colors appear sooner, since the highlighters are kept from one diff to the next.

## 0.22.3 — 2026-12-30

### Fixes

- **Expanding a tab group no longer scrolls the tab strip away.** The strip jumped to the
  active tab when a group's tabs appeared; it now stays where you clicked.

## 0.22.2 — 2026-12-30

### Fixes

- **A deleted tag stays deleted.** Delete on a tag only removed it here, so the next fetch
  brought it back. It now asks first and can delete the tag on the remote too, ticked from
  the start when there is one remote that may have it. If the remote refuses, the tag
  stays here as well.

## 0.22.1 — 2026-12-29

### Fixes

- **Full-size app icon on Windows and Linux.** Removed the extra margin around the
  transparent Delta icon and added 20 px and 40 px DPI frames so Tenon matches
  neighboring taskbar icons in visual size.
- **Taskbar, desktop and launcher icons refresh automatically after updates.** Windows
  updates now touch pinned taskbar, Start menu and desktop shortcuts and notify Shell
  directly (`SHChangeNotify`), Linux updates rewrite the per-user hicolor icon and
  refresh the icon cache, and macOS re-registers the updated app bundle with Launch
  Services.

## 0.22.0 — 2026-12-27

### New

- **Calmer Preferences.** The AI page now has everything about the provider in one place:
  which one, whether it is connected, the model and your consent. It shows only what the
  chosen provider needs, and next to nothing while AI is off. The long lists under Privacy
  are folded.
- **Fewer pages.** Custom commands, hosting services and automatic fetch are now under
  **Preferences > Git**, and the Integrations page is gone. Your settings stay as they are,
  and the search in Preferences finds each of them.

### Fixes

- **Preferences work with the keyboard.** Tab reaches every row, and Enter or Space opens it.
- **The model list follows the server.** After a new server address Tenon no longer offers
  the models of the old one.
- **The taskbar shows the new icon after an update on Windows.** Windows kept showing the
  icon of the version before.

## 0.21.1 — 2026-12-27

### New

- **Arrange tabs from the command line.** `tenon group add NAME REPO...` opens repositories
  in a tab group, live in the open window; `tenon tabs --json` tells scripts and coding
  agents what is open. Groups can also be renamed, recolored and collapsed, and tabs closed.
  See [Command line](https://github.com/handcut-sh/tenon/blob/master/docs/COMMAND_LINE.md).
- **Handcut Delta app icon.** Updated the Windows, Linux, macOS and dev build icons and
  release metadata for the `handcut-sh` organization.
- **MIT license.** Tenon is now under the MIT license instead of Apache-2.0, like the
  other Handcut apps.

### Fixes

- **Swipe image comparison no longer bleeds through transparent pixels.** Clipping the
  old version to the left of the handle keeps transparent `.ico` and `.png` diffs clean
  instead of showing the previous image behind the new one.
- **Uninstalling on Windows removes pinned taskbar shortcuts.** The uninstaller and
  `tenon --uninstall` now unpin Tenon from the Windows taskbar and Start menu.

## 0.21.0 — 2026-12-27

### New

- **Crisp pixel art previews.** Small sprites open automatically at a sharp integer scale
  instead of a tiny 100% dot, and magnified raster images use nearest-neighbor scaling
  with an optional 1px **Pixel grid** (at 400%+) and a **Crisp / Smooth** toggle.
- **Switchable backdrops.** Cycle behind transparent pictures between theme checkerboard,
  light checkerboard, solid dark, solid light and neutral gray so dark outlines and bright
  glows both stay legible.
- **Sprite sheet Grid and Animate modes.** Horizontal and vertical sprite strips (such as
  `3936 × 41`) are detected automatically and wrapped into a readable contact-sheet
  **Grid** instead of being crushed to a thin hairline. Switch to **Animate** for
  frame-by-frame synchronized before/after playback with FPS selection, detected frame
  size cycling, per-frame pixel difference and **Next changed frame** navigation.
- **Native `.aseprite` and `.ase` previews.** Inspect Aseprite files directly with
  composited layers (RGBA, grayscale and indexed palettes, group visibility, linked cels
  and blend modes), frame durations, animation tags and full visual diffing.
- **Drag-to-pan, synchronized side-by-side scrolling and jump to change.** Pan zoomed
  pictures by dragging (or Shift + wheel horizontally), scroll Before and After together,
  and jump straight to the changed pixel region in Difference mode.

### Fixes

- **Ctrl + wheel zoom now steps smoothly from the current fitted scale** instead of
  jumping from 100%.

## 0.20.3 — 2026-12-27

### Fixes

- **Pushing large files shows how far it really is.** The percentage follows the bytes sent
  instead of git's count of objects, which stood still during a large file and reached 100%
  before anything was sent. The task list and the status bar add the size and the speed:
  `111 MB / ~382 MB · 11 MB/s`.
- **Git LFS transfers show their progress.** Uploads and downloads, also those in a pull or
  a clone, have a percentage, a size and a speed.
- **Fetching a large file shows what arrived.** Git does not say how large a download will
  be, so you see the size so far and the speed, without a percentage that stands still.
- **The title bar names the task.** With one task running it says "Pushing · 29%" instead of
  "1 task · 29%".
- **The commit card in History no longer stays open** when the pointer leaves the window or
  you switch to another one.

### Notes

- Fetch and pull now keep what they receive as a pack, also when it is small; git joins
  these packs in its automatic maintenance. Set `fetch.unpackLimit` in your git config to
  choose otherwise.

## 0.20.2 — 2026-12-26

### Fixes

- **Windows "Installed apps" now shows Tenon's size and publisher.** Copies installed with
  `--install` record their size and publisher, and in-app updates keep the size current
  for both `--install` and the Windows installer.

## 0.20.1 — 2026-12-24

### Fixes

- **Long values in the Keys preview no longer run into each other.** In a changed JSON,
  YAML or TOML file, the old and the new value stay on one line and are cut short to fit.
- **Long values show what changed.** When both begin the same, they start shortly before
  the first difference, instead of being cut off before it and looking equal.

## 0.20.0 — 2026-12-24

### New

- **Force push in one click after a rebase or amend.** When you rewrote a branch you had
  already pushed, the Pull button becomes **Force push**, and Ctrl+Shift+P and "Commit and
  push" do the same. Before, it offered to pull your own old commits back. `main`,
  `master` and `develop` ask first.
- **Safer force pushes.** A force push only replaces the commit Tenon showed you. If someone
  pushed in the meantime it stops and offers Fetch, also when an automatic fetch has
  already seen their commits.
- **The commit box is under the diff, in one row.** Unstaged and Staged have the whole
  height of their column again. Click the message and it opens into one card with the
  description and Amend; without a message it folds back when you go on to a file or
  press Esc. Notifications come up above it, so they do not cover Commit.

## 0.19.0 — 2026-12-22

### New

- **A commit's files have the full height in History.** The commit's details moved into
  a strip above the files and the diff: subject, branches and tags, author, date, SHA and
  parents. There is no slider between the details and the files to drag any more.
- **Show message opens the rest of the commit message** in that strip; a click anywhere on
  the strip does the same. It stays open or closed as you go from commit to commit.

## 0.18.0 — 2026-12-22

### New

- **The commit box sits under the file lists.** The diff has the full height, and
  notifications no longer cover the Commit button. The button says what it commits
  ("Commit 2 files"), and its arrow has **Commit and push**.
- **A branch picker you can search.** Click the branch name and type: recent branches
  come first with what they are ahead and behind, remote branches are found too, and
  Enter creates the branch when the name is new. git-flow and the repository's settings
  are in the Repository menu and the command palette.
- **The command palette has every command of the menus** (Stash, New branch, New tag,
  bisect and more), puts the better match first, and opens a path you type or paste.
- **Keyboard shortcuts in one list:** F1, or Help > Keyboard shortcuts. References got
  Ctrl+3, and the Sync menu shows its shortcuts.
- **Delete discards the selected files** in the Unstaged list, after asking. The files'
  menu shows the key.
- **Repositories that were not found fold into one row** at the end of the Start page.
  Show lists them; Remove from the list takes them all off, with Undo.

### Fixes

- **The Stage and Discard buttons of a hunk show again** when the pointer is over it.
- **A repository without a remote offers to add one** instead of asking to fetch first.
- **Changes arriving in a clean repository open the first file** in Local Changes.
- While files conflict, "Stage resolved" replaces "Stage all", which would have staged
  them unresolved.
- **A stalled computer can no longer cut git's answer short.** Tenon now waits for all of
  it or says that it failed, instead of acting on part of a list.
- Worktrees have an icon of their own, and Turkish hints name buttons as they are shown.

## 0.17.0 — 2026-12-19

### New

- **Fetch is a button of its own.** It sits in the toolbar after the branch, beside
  the Sync button, which now pulls, pushes or publishes (and says Pull when there is
  nothing waiting). Fetch left the Sync menu.
- **See the real count behind 999+.** Hovering a count shown as 999+ (Local Changes,
  the Unstaged and Staged lists, toolbar buttons) shows the full number.

### Fixes

- **Switching to a worktree whose folder is gone no longer loses the tab.** The tab
  keeps its repository and a notification says why the switch failed.
- **Tenon reopens on the Start page if that was the active tab** when it closed,
  instead of showing the last repository of a tab group, even a collapsed one.
- **The active tab is no longer cut off at the end of the tab strip** when tabs grow
  as they finish opening.

## 0.16.0 — 2026-12-17

### New

- **Notifications, redone.** When several come at once they stack in the bottom right
  corner with a count, Show all and Clear all. Show all lists them in one card that
  scrolls inside the window instead of running off the screen. The same message again
  shows "×2" instead of another card. They stay while the pointer is over them or the
  list is open, and slide in and out as before.
- **Fold folders on the Start page.** Each folder under a source folder has a chevron,
  and the Start page's sidebar lists them: a click jumps to that folder.
- **Compact tabs.** A tab's menu has Compact tab: it shrinks to its badge like a pinned
  tab but stays where it is and in its group. A group's menu compacts all its tabs.
- **Copy a file's path from the diff header.** A copy button sits right after the path.
- **Arrow keys in the sidebar.** After clicking a branch, remote branch or tag, Up and
  Down move to the next row and show its commit in History.

### Fixes

- **Double-clicking a repository on the Start page no longer closes Tenon** when the
  repository's tab belongs to a tab group; it opens in its group.
- **Delete merged branches no longer counts a branch that is on the current commit.**
  Such a branch (an environment branch in step with the current one) was never merged.

### Notes

- The authors strip above History is now hidden unless you turn it on: Author filter >
  Top authors over the commit list.

## 0.15.1 — 2026-12-16

### Fixes

- **Right-click menus in the sidebar are back.** A right click on a branch, remote
  branch, tag, stash, submodule or worktree opened its menu only on the last row of its
  kind; it now opens on every row, as does the menu for several picked refs.

## 0.15.0 — 2026-12-16

### New

- **A new look throughout.** Every view, dialog and menu is built from one set of
  components, so spacing, buttons, lists and colors match everywhere.
- **Preferences, redone.** A fixed-size window with the sections in a list on the left
  (search at its top, this repository's settings below a divider) and compact rows on
  the right; long sections scroll inside it. Settings were regrouped and reworded, and a
  click anywhere on a row with a switch flips it.
- **Choose how views are switched.** Preferences > Appearance > View switcher: tabs in
  the toolbar, rows at the top of the sidebar (the default), or an icon rail.
- **Writing commit messages with AI.** A Write button beside Commit; after a message is
  written, Shorter, More detail, Other options and Undo sit right under it, and a
  message you typed yourself can be rewritten in the repository's style. Three options
  shows every option at once. Esc stops a message being written.
- **"What was sent", clearer.** One line with the model, size and time, what was kept
  back as plain sentences with counts, and the request in sections you can fold, each
  with its size and its own copy button.
- **A new diff header.** Named Stage file / Discard… buttons (or Stage N lines with a
  selection), the change you are on ("2 / 5"), Unified / Side by side, and an Options
  panel with switches for whitespace, the entire file and wrapping, and a context lines
  stepper. A ··· menu holds file history, blame, open and copy path.
- **Fewer steps.** Push pushes at once (Publish for a branch without an upstream; the
  dialog is still in the Sync menu as Push with options…). Stash stashes without
  asking. Commit all commits every change when nothing is staged. Double-clicking a
  stash applies it. Deleting a merged branch asks nothing and offers Undo.
- **Notifications that help.** A rejected push offers Pull; a checkout blocked by local
  changes offers Stash and switch.

### Changes

- Fetch, Pull, Push and Checkpoint sit on the left of the toolbar, next to the branch.
- History's filter chips are hidden until you open them with the funnel at the end of
  the search box; a dot on it shows when filters still narrow the list.
- Dates are shown as day/month/year by default (a format you picked stays).
- Fetch, pull and push no longer show a notification when they succeed.

### Fixes

- Menus open next to the button or the pointer that opened them, flipping up or left
  near the window's edges, instead of covering the button.
- Keyboard shortcuts in menus are there as soon as the menu opens.
- Rewrite in this repository's style works while Amend is on.
- The change count on the rail's Local Changes icon is no longer cut off.

## 0.14.2 — 2026-12-15

### Fixes

- The splits you drag are kept: the commit list's height above the commit details in
  History, the commit beside its diff, and the file lists beside the diff in Local
  Changes. They no longer go back to their default when you switch views or tabs, and
  they are the same after a restart.

## 0.14.1 — 2026-12-15

### Fixes

- A repository refresh that failed once no longer leaves a warning in the status bar for
  good (and hides the Live mark): it goes away with the next refresh that works. A click
  on the warning shows what went wrong, and its text no longer points to details that
  were not there.

## 0.14.0 — 2026-12-15

### New

- **See what is only local.** Branches and tags that no remote has are faded in the
  sidebar and in History, with a crossed-out cloud. For tags Tenon asks the remote which
  ones it has after each fetch, pull and push.

### Changes

- Tabs show their whole name instead of cutting it short; when they do not all fit, the
  tab strip scrolls.
- A commit's file list no longer cuts file names short while there is room for them.
- More contrast between the window's regions: the title bar, tab strip and status bar are
  darker, the sidebar stands apart from the lists, and borders and selections are easier
  to see.

## 0.13.0 — 2026-12-15

### Changes

- **Fast-forward includes the checked-out branch.** When several branches are picked
  in the sidebar, Fast-forward now also brings the checked-out branch up to its
  upstream (as `git merge --ff-only`, which updates the files too); the other branches
  still move without a checkout.

### Fixes

- The menu of the picked refs' bar at the bottom of the sidebar opens above its button
  instead of covering it.
- Tab titles no longer run into the next tab when the tabs are narrow; they end with an
  ellipsis.

## 0.12.0 — 2026-12-15

### New

- **See the git command before it runs.** The Pull, Push, New branch, New tag and
  Interactive rebase dialogs show the exact git command their choices make, under
  **Will run**, and it changes as you change them; a button copies it. The interactive
  rebase also shows the todo list it gives git.
- **A Merge dialog.** Merging a branch, tag or commit now opens a dialog instead of
  running at once. Pick what to merge from a searchable list, and see before you merge
  what it would do: how many commits and files it brings, whether it is a fast-forward,
  and which files would conflict (with git 2.38 or newer). Choose how to merge
  (fast-forward when possible, always a merge commit, fast-forward only or squash),
  edit the message, add the merged commits' summaries (`--log`) or leave the result
  uncommitted.
- **Push several branches at once.** The Push dialog lists every local branch with
  what it has to push ("↑ 2", "new branch", "up to date"). Check the ones to send,
  rename their remote branch if you like and choose which should track it; they go in
  one push.
- **A fuller status bar.** It now shows the current branch, how many commits there are
  to push and to pull (click to push or pull), the number of uncommitted changes and
  when the last fetch was. The Pull and Push buttons show the same counts.
- **Search filters in All Commits.** Under the search box, narrow the history by
  author, branch, time, file type and path, or search the changes themselves instead
  of the messages. The list says how many commits it found and how long it took.
- **A commit's card on hover.** Rest the pointer on a commit in All Commits to read its
  full message, author, date and SHA without selecting it.
- **A richer command palette.** Actions show their shortcuts, and the palette also goes
  to branches, tags and commits. Start with `>` for commands only, `b:` for branches,
  `t:` for tags, `#` for a SHA or message, `@` for an author or `/` for a file.
- **A References view.** Local branches,
  remotes, tags, stashes and worktrees as sortable tables with their tracking, last
  commit, author and date, a filter, and buttons that delete merged branches or prune
  stale worktrees after showing what they will remove.
- **A new Start page.** Repositories are listed in wide rows with their branch and
  state at a glance ("4 changes", "In sync", "↑ 1 ↓ 3", "In a tab"), linked worktrees
  under their repository, and a filter and order above them. Groups and source folders
  are on the left; the arrow at a row's end shows the repository's overview and
  statistics.
- **Views on a rail.** A narrow column at the left of a repository switches between
  Changes (with the number of changes), History and Refs, opens the Worktrees overview
  and a terminal, and opens Preferences from the gear at its bottom. It replaces the
  switcher in the toolbar. A repository's own settings are in the Repository menu, the
  tab's menu and the branch picker's menu.
- **A cleaner toolbar.** The current branch sits at its left; click it to switch
  branches, create one or start a git-flow branch. Fetch, Pull and Push are separate
  buttons, with the number of commits to pull and to push on them. The branch card at
  the top of the sidebar is gone; the current branch's row there shows how far it is
  from its upstream.
- **Easier to read tabs.** Tabs of repositories with the same name show the folder
  that tells them apart. A tab is as wide as its name, the open tab a little wider and
  in bold. Tabs that could not open are dimmed and narrow, and the tab menu closes them
  all at once. Pin a tab from its menu to keep it first as a small badge; Close others
  leaves pinned tabs open.
- **Unchanged lines fold in diffs.** The stretches between changes fold into a line
  that says how many there are; show them 20 lines at a time upwards or downwards, or
  all at once.
- **Pick several refs in the sidebar.** Ctrl+click (Cmd on macOS) adds a branch, remote
  branch or tag, Shift+click or Shift+Up/Down picks a range, Ctrl+A all of them, and
  Escape lets go. A bar under the rows says how many are picked. Their menu deletes them
  in one go (with the tags on a remote too, if you like), pushes the branches or the
  tags, fast-forwards the branches that are behind, creates local branches for remote
  ones, compares two of them, shows only them in History or hides them, pins them and
  copies their names. The Branches header picks the branches already merged, or those
  whose upstream was deleted.
- **History opens instantly, even on huge repositories.** All Commits no longer reads
  the whole history into the window: the repository's side keeps the commit graph and
  the list fetches only the rows you look at, so the newest commits show at once and
  jumping to the oldest one is just as quick. New commits, branches and tags appear on
  top without reading the history again, and the rows you are looking at stay where
  they are. On the Linux kernel (1.5 million commits) the list shows in about 10
  milliseconds and a new commit within a fraction of a second, through WSL too.
  Searches and filters read the history in the background while you scroll: a banner
  says how far they are, and the end of the list how many commits they found.
- **Running tasks in the title bar.** Fetches, pulls, pushes, clones, a bisect run,
  actions on several refs and reading a long history show as a small indicator with
  their progress ("2 tasks · 34%"); click it to see each one, go to its repository or
  cancel it.
- **Top authors over the commit list.** A line of the most active authors with their
  commit counts; click one to show only their commits, or open the full list. Hide it
  from its menu.
- **Faster history on large repositories without a commit-graph.** Tenon writes one in
  the background when a repository has none and lists it as a running task; History
  starts over once it is there.
- **Commit messages written by AI (optional, off by default).** Turn it on under
  Preferences > AI and pick a provider: Claude Code, Codex or Gemini CLI if they are
  installed, a Claude API key (kept in the system keychain), or an OpenAI-compatible or
  local server. The sparkle button in the commit box writes a subject and description
  from the staged changes as they stream in; stop it, undo it or ask for three options.
  Nothing is sent before you agree once per provider, secrets are masked, untracked
  files are never sent, and you can see exactly what was sent. Add your own
  instructions, leave out files or remotes, show the cost per request with an optional
  monthly limit, and optionally add an `Assisted-by:` trailer.

### Fixes

- A dialog now closes when you click the title bar, as it does anywhere else around
  it; a double click there no longer maximizes or restores the window behind it.
- Diff rows sometimes kept their old width after the view grew, leaving an empty strip
  on the right until the mouse moved.
- The About dialog describes Tenon in the same words as its website.
- Branch, tag and stash badges in History are easier to read in both themes: each kind
  has its own calm color instead of a gray pill that melted into selected rows.

## 0.11.0 — 2026-12-14

### New

- **Packages for Debian, Ubuntu, Mint, Fedora and openSUSE.** Each release now has a
  `.deb` and an `.rpm`. They bring the libraries Tenon needs and add Tenon's signed
  package repository, so later versions come with the system's updates; a Tenon
  installed this way leaves updating to the system. Every release is checked on Ubuntu
  22.04, 24.04 and 26.04, Debian 12, Fedora, openSUSE Tumbleweed and Arch.

### Changes

- **gpui-kit 1.0.** Tenon now runs on gpui-kit 1.0, the first stable release of the UI
  toolkit, on the official GPUI. It brings many fixes to lists, menus, dialogs, tooltips
  and text input, better scrolling (the wheel passes on to the surrounding area at a
  list's edge, focus moved with the keyboard scrolls into view) and names for icon-only
  buttons, menus and selects for screen readers. Pasting several lines into a one-line
  field, such as a branch name, now puts spaces between them instead of joining them.
- **New branch: a taken name is shown as an error**, with an icon, in place of the field's
  hint.
- **On macOS an update is offered once its macOS files are published.** Releases no
  longer wait for the macOS build: Windows and Linux get them first, and macOS follows.
- **Git 2.34 is enough** (it was 2.35), so the git that Ubuntu 22.04 ships works without a
  newer one from elsewhere.

## 0.10.1 — 2026-12-14

### Fixes

- **Linux: installing tells you which library is missing.** On systems without
  `libxkbcommon-x11` (or the Vulkan loader), the install script stopped with a loader
  error. It now names the packages and the command that installs them, for example
  `sudo apt-get install libxkbcommon-x11-0`; the archive's README lists them too.
- **Linux: Add folder works without a folder dialog.** Where the desktop offers no folder
  dialog, adding a source folder, or choosing the folder to clone into, did nothing; Tenon
  now asks for the path as text, as Open repository already did.
- **Linux: the window has its icon on X11.** Task bars and window switchers of X11
  desktops showed a generic icon.

## 0.10.0 — 2026-12-13

### New

Three things for working alongside coding agents:

- **Worktrees overview** (View menu, the Worktrees header in the sidebar, or
  Ctrl+Shift+W): every worktree of the repository at a glance, with its branch, how many
  files and lines changed (untracked files count as files, not lines), how far it is
  from its upstream and its last commit. It stays up to date while it is open, and a
  click switches the tab to a worktree.
- **Checkpoints**: the new Checkpoint button in the toolbar saves the files as they are
  now, without touching what you staged, and then shows how many files changed since.
  **Changes since the checkpoint** (Ctrl+Shift+K) shows in one diff everything that
  changed since, new files included. Each worktree has its own checkpoint.
- **Show a commit or a diff from the command line**: `tenon REPO --commit REV` selects a
  commit in History, `tenon REPO --diff FROM..TO` (or `--diff FROM`, against the working
  tree) opens the comparison. From a WSL shell, `tenon.exe` also takes Linux paths
  (`tenon.exe ~/work/repo`) when `WSL_DISTRO_NAME` is listed in `WSLENV`.

And one for hunting down a bug:

- **Let a command find the bad commit**: while bisecting, **Run a command…** in the
  bisect band runs a command line of yours on each step (exit code 0 good, 125 skip, 1 to
  127 bad) until git names the first bad commit, which History then selects. It can be
  cancelled, and the last command is offered again while the tab stays open.

And for the very first start:

- **A welcome screen**, shown once when Tenon has nothing to restore: open a repository,
  clone one or open one in WSL, then check the name and email git writes into your
  commits, with a preview of how a commit will look. The Start page, while it has no
  repository to list, offers Clone, Create and Add an existing one as three cards, and a
  folder dropped onto the window opens as a repository.

### Changes

- **Worktrees open in the tab you are in.** A double click on a worktree in the sidebar
  switches the tab to it, like switching branches, instead of opening another tab; **Open
  in new tab** is still in its menu.
- **A linked worktree says so.** Its tab is named after the main repository and itself,
  and a band along the top names the main repository, with a button to switch back.
- "Forget missing worktrees" is now called **Clean up deleted worktrees**.
- A website page lists every release: the Changelog.
- `tenon REPO` now opens the repository in the window that is already open instead of
  starting a second one.
- **The sidebar and the diff work from the keyboard.** In the sidebar, Down from the
  filter enters the rows; Up/Down, Home/End move, Left/Right fold and unfold (Left on a row
  goes to its folder), Enter does what a double click does, Space selects, Shift+F10 or
  the Menu key opens the row's menu and Escape goes back to the filter. F6 now also stops
  at the diff, where Up/Down move a line cursor, Shift+Up/Down extend it, Page Up/Down and
  Home/End jump, and F7/Shift+F7 go to the next or previous change. In Local Changes,
  Space or Enter stages (or unstages) the selected lines, Shift+Space or Shift+Enter the
  whole hunk, Delete discards the lines and Shift+Delete the hunk, after asking. The
  buttons' tooltips show these keys.

## 0.9.1 — 2026-12-13

### Changes

- **The active tab stands out** among tabs that carry a repository color: it is washed
  with its accent, has a thicker line along its top and a bolder title, and the tabs
  in the background show their color more quietly.

## 0.9.0 — 2026-12-13

### New

- **Tenon runs on Linux** (x86_64, Wayland and X11). Download
  `tenon-0.9.0-linux-x64.tar.gz`, unpack it and run `./tenon`, or `./tenon --install`
  to copy it to `~/.local/bin` and add it to your application menu, without root. It
  opens repositories on the computer with the same live updates, opens your file manager
  and terminal, and updates itself like the other versions. It needs a Vulkan driver.
- **Worktrees can be moved and locked** from their menu in the sidebar. A locked
  worktree cannot be moved or removed until it is unlocked.
- A worktree whose folder is gone is listed as **folder missing**; **Clean up deleted
  worktrees** (its menu, or the Worktrees header's) clears them away.

### Fixes

- A worktree that git recorded with a relative path shows its real path instead of one
  running through `.git/worktrees/…/../..`.
- In a commit's file list the folder no longer touches the file name.

### Notes

- The Linux version is new and was tried under WSLg only, not yet on a GNOME or KDE
  desktop; file dialogs and the window's edges are the likeliest rough spots.

## 0.8.0 — 2026-12-13

### New

- **Markdown previews draw a README's header like a browser does:** a centered logo, a
  row of badges, a screenshot that follows the light or dark theme. Pictures that live
  on the web are loaded and shown.
- The commit box spans the full width of Local Changes and the diff's toolbar is larger.
- The sidebar is quieter: **Tags** start closed and show how many there are, and a
  repository without tags has no such section.
- The Start page marks recent repositories whose folder was moved or deleted, and a tab
  whose folder could not be opened says so before you click it.

### Fixes

- **Stage lines**, **Discard lines** and **Unstage lines** in the diff's toolbar act on
  the selected lines; pressing them used to clear the selection first, so nothing happened.
- A window left idle with the caret in a text field no longer redraws twice a second: the
  caret stops blinking, and stays visible, five seconds after the last input.

## 0.7.0 — 2026-12-12

### New

- **File previews.** Changed files with a preview of their own get a switch between
  the text diff and the preview, in Local Changes, History and the file view.
- **Images** are compared side by side, with a slider, faded over each other or as a difference;
  zoom, and animated GIFs play. Pictures kept in Git LFS are shown instead of their
  pointer, and SVG files show their pictures over the text diff.
- **Markdown** is shown rendered, or before and after next to each other, scrolled together.
- **JSON, YAML and TOML** files show the keys that were added, removed or changed.
- **CSV and TSV** files show a table of the changed rows; an inserted row does not mark every
  row after it.
- **Lockfiles** (Cargo, npm, Bun, pnpm, Yarn, Go, Bundler, Composer, Poetry, uv) show
  the packages that were added, removed, upgraded or downgraded, your direct
  dependencies first and major upgrades marked.
- **Jupyter notebooks** are compared cell by cell: added, removed and edited cells with a line diff
  of their source and outputs, unchanged cells folded away, and a switch to ignore
  outputs.
- **Binary files** get a card with their kind and size change: a PDF's pages and
  title, a font's name with a sample in the font itself, an archive's (zip, tar,
  tar.gz) added, removed and changed files, and the length, resolution, frame rate
  and codecs of audio and video files (MP4, MOV, WebM, MKV, WAV, MP3, FLAC, Ogg).
  A hex view shows the bytes that differ.
- A file whose mode changed (executable or not), a symlink, a Git LFS file or a
  submodule says so above its diff; a submodule lists the commits it moved by.

### Fixes

- A file whose only change is its mode no longer shows as unchanged.
- A submodule that moved to another commit shows its change in Local Changes.

### Notes

- Media files larger than 10 MB show no card yet.

## 0.6.1 — 2026-12-12

### Fixes

- **Preferences > Git** shows your name and email when they are kept in a file your
  global git config includes (for example a per-machine `~/.config/git/macos.conf` of a
  dotfiles setup); they showed as empty though git used them. Changing them there
  updates that file, so the change takes effect instead of being overridden.

## 0.6.0 — 2026-12-12

### New

- **Tenon runs on macOS.** Download `tenon-0.6.0-macos-universal.dmg` (Apple Silicon and
  Intel) and drag **Tenon** to Applications. It opens repositories on the Mac with the
  same live updates as on Windows, and updates itself like the Windows version.
- On macOS the menus are in the menu bar at the top of the screen, under an
  application menu with **About Tenon**, **Preferences** (⌘,), **Hide** and **Quit**
  (⌘Q). Shortcuts use ⌘ where Windows uses Ctrl: ⌘K for the command palette, ⌘T for
  a new tab, ⌘O to open a repository and so on.
- **Open in** shows the repository in Finder, Terminal or an installed editor (Visual
  Studio Code, Cursor, Windsurf); **Show in Finder** reveals a changed file.
- Tenon reads your shell's environment at start, so git finds Homebrew tools, git-lfs
  and your ssh-agent even when Tenon is started from the Dock.

### Notes

- The macOS app is not signed with an Apple Developer ID yet. The first time, open it
  with right click > **Open** (or allow it in System Settings > Privacy & Security);
  later updates start without asking.

## 0.5.0 — 2026-12-12

### Changes

- **Preferences** has **Close** and **Save**: Save keeps the dialog open and says the
  preferences were saved, so you can save and look at one change after another. Save
  is only enabled when something changed.
- A tab whose repository **cannot be opened** explains why in words: a folder that
  is gone offers **Remove from recent**, a folder that is not a repository offers
  **Create a repository here**, and the others offer **Try again**. git's own message
  waits behind **Show details**, with a button to copy it.
- **Repository > Measure performance** times status, branches, history, a diff and a
  live update (a file written and removed again) for the open repository, shows its
  size, packs and watched folders, and suggests what would make it faster, such as
  `git gc` or git's untracked cache, with an **Apply** button. **Copy results** puts
  the whole report on the clipboard.
- The hunk under the pointer in Local Changes is marked with a bar beside its lines
  instead of a tint, which made red and green lines harder to read.
- The commit message in a commit's details has a divider under it: drag it to give the
  message or the list of files more room.
- Tenon checks **which git** repositories on the Windows disk use. Without Git for
  Windows, or with one older than 2.35, the Start page says so and offers **Install
  with winget** (or **Update with winget**), **Download Git**, **Choose git…** and
  **Check again**; a git installed while Tenon runs is found without restarting.
  **Preferences > Git > Git program** sets the git to use and shows the one found.
  WSL repositories keep using the git inside WSL.

## 0.4.3 — 2026-12-12

### Changes

- The update dialog shows the notes of **every release since yours**, newest first,
  not only the latest one's.

## 0.4.2 — 2026-12-11

### Changes

- In All Commits, the commit's subject and description can be selected and
  copied.

## 0.4.1 — 2026-12-11

### New

- **Stage resolved** in the Unstaged header stages every conflicted file you are
  done with in one go: files whose conflicts are all picked in the conflict
  editor, and files with no conflict markers left (resolved in another editor).
  Binary files and files deleted on one side still need **Take ours** or
  **Take theirs**.

### Changes

- The conflict editor keeps your choices per file, so moving to another file and
  back no longer starts over.

## 0.4.0 — 2026-12-11

### New

- **A side-by-side conflict editor,** like JetBrains' merge tool: your version on
  the left, the result in the middle and the incoming version on the right,
  lined up and scrolled together. Beside each conflict, `»` / `«` take a side
  into the result (taking the second side adds it after the first) and `×`
  leaves a side out; in the middle you can edit the result by hand or undo your
  choices. The arrows in the header jump between unresolved conflicts, and
  **Mark resolved** saves and stages the file once every conflict is resolved.
- **Per-repository git config:** **Repository > Settings for this repository…**
  now lists every entry of the repository's own `.git/config` besides the user
  name and email: change a value, remove an entry, or add a new one.

### Changes

- In All Commits, drag the line between the commit details and the diff to
  give either side more room.

## 0.3.1 — 2026-12-11

### Fixes

- **Pull no longer crashes Tenon.** In 0.3.0 the Pull button closed the app.
- **Adding a tab to a group** by dropping it on one of the group's tabs works
  again; the tab gets the group's color. To put a tab between groups, drop it
  on the left edge of a group's chip (or after the last group's tabs).

### Changes

- **Updates no longer restart Tenon by themselves.** After you click Update,
  Tenon downloads and installs it while you keep working; the button at the
  top right then says **Restart to update**. Click it when it suits you, or the
  new version starts the next time you open Tenon. (This takes effect from the
  update after 0.3.1.)

## 0.3.0 — 2026-12-11

### New

- **Tab colors and groups:** give a repository tab a color and put tabs in
  groups (the same colors and groups as on the Start page). A group sits behind
  a colored chip: click it to collapse or expand the group; its menu renames,
  recolors, ungroups or closes it. Drag a tab onto a chip to add it to the
  group, onto a chip's left edge to put it between groups, or drag a chip to
  move the whole group. On the Start page, drag a repository onto a group.
- **A Windows installer** (`tenon-0.3.0-windows-x64-setup.exe`): per user, no
  administrator rights, a Start menu entry, an optional desktop shortcut and an
  uninstaller. The in-app updater keeps working for both kinds of install.
- **Pull in one click:** Pull no longer opens a dialog; it pulls from the
  branch's upstream, merging or rebasing as set in **Preferences > Git > Pull**
  (and stashing local changes, if you like). **Pull with options…** in the Sync
  menu still asks.
- **Old branches and tags in the sidebar:** a click reads the history as far as
  needed and scrolls to the commit.
- **Double-click a ref badge** in All Commits to check out that branch, remote
  branch or tag.
- **Collapse a remote** in the sidebar with a click.

### Changes

- Ref badges are easier to read: a darker HEAD badge, full-contrast remote
  branches and a clearer pill around every badge.

## 0.2.1 — 2026-12-11

### Changes

- **Double-click a commit** in All Commits to check it out: its branch (a
  remote branch becomes a local one that tracks it) or the commit itself.

### Known issues

- After updating from 0.1.x the taskbar can keep showing the old app icon, which
  Windows keeps in Explorer's icon cache. Deleting
  `%LOCALAPPDATA%\Microsoft\Windows\Explorer\iconcache_*.db` while Explorer is
  stopped, then starting Explorer again, shows the new one.

## 0.2.0 — 2026-12-11

### New

- **A new look of Tenon's own:** a menu bar (File, View, Repository, Window,
  Help) with shortcuts; repository tabs as wide as their names, marked with the
  Linux or Windows logo of where they live, that can be dragged into a new
  order; a slim header with one **Sync** button that names what it will do
  (Push 3, Pull 2 or Fetch; Fetch, Pull, Push and Stash changes in its menu)
  and a Local Changes | All Commits switcher; a branch card at the top of the
  sidebar to switch or create branches; a teal accent, square commit nodes in
  the graph and pill-shaped ref badges; a new app icon: two cards, Windows and
  WSL, pinned together by a square that is both a tenon and a commit node.
- **Live** in the status bar: its dot lights up whenever a change arrives; the
  bar also shows where the repository lives and when it was last fetched.
- **Images in diffs:** a changed picture shows before and after side by side,
  with their sizes, instead of "binary file".
- **Start page** (the **+** tab, Ctrl+T): recent repositories, everything in
  your source folders, an overview and statistics per repository.
- **Command palette** on Ctrl+K (Ctrl+P works too): commands first in a
  repository, with their shortcuts; repositories with where they live.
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
- **View menu options:** hide the sidebar (Ctrl+B) or the commit details
  (Ctrl+Shift+D), Show HEAD (Ctrl+Alt+H), hide tags or stashes in the commit
  list, show lost commits from the reflog, collapse merges to their first
  parent, and filter by the active branch (Ctrl+Shift+A). The choices are
  remembered.
- **Open in ▾** in the header: File Explorer, a terminal, or Visual Studio
  Code, Cursor or Windsurf when installed (WSL repositories open through the
  editor's WSL remote).
- **Bisect** (Repository > Bisect): a band over the view marks the checked-out
  commit good, bad or skipped; a commit's menu marks any commit; Tenon selects
  the first bad commit once git finds it.
- **Configure SSH keys** (File menu): the public keys of Windows and each WSL
  distribution in use, each with Copy, and a button that makes a new ed25519
  key without overwriting one. **Accounts** opens the hosting services.
- **Repository menu:** New tag (Ctrl+Shift+G), New worktree, a Git Flow
  submenu and Repository statistics.
- **Copy commit info** (Ctrl+Shift+C) puts a commit's SHA, author, date and
  message on the clipboard; remote branches can be checked out in a new
  worktree.
- **Fetch automatically** per remote, in each remote's menu.
- **Start page:** give a repository a name of its own (F2), a color, or move
  it to a group; repositories nested a few folders deep in a source folder
  show as a tree; the arrow keys, Enter and Delete work in the list.
- **SVG files** show their pictures above the text diff.
- **Keyboard and screen readers:** F6 / Shift+F6 move between panes, and
  icon buttons, tabs and list rows have names for screen readers.

### Changes

- **Failed git commands are explained:** "Local changes are in the way",
  "Push rejected"… with what to do next, instead of git's raw output.
- Notifications stack neatly; hover to see them all.
- Each repository opens on the page you left it on.
- **Commit dates read as "Today 14:25", "Yesterday" or "Dec 11"**; the full
  date is in the tooltip.
- Local Changes: the Staged pane folds away while nothing is staged, the
  headers say **Stage all** and **Unstage all**, the subject counts its
  characters, and the diff toolbar groups its options under **View** next to
  a unified | side by side switch.
- A commit's details are more compact (SHA and parent on one line), and its
  file tree folds like the one in Local Changes.
- The Start page shows the branch and how far it is from its upstream, opens a
  repository in Explorer or a terminal, and marks Windows and WSL folders with
  their logos.
- Menus use sentence case throughout.
- Authors with a GitHub private address (`…@users.noreply.github.com`) get
  their GitHub picture.
- Removing a submodule also removes its copy in `.git/modules`, so it can be
  added again under the same name.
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

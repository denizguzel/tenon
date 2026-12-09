# Tenon user interface strings: English, the fallback language.
#
# Message ids are checked at compile time against this file. Every other locale must
# define exactly the same messages with the same variables; a test enforces this.
#
# Guidelines:
# - One message per complete piece of UI text. Never build sentences by joining messages.
# - Use selectors for anything that depends on a number.
# - Prefer phrasings where variables stand alone (`Branch: { $branch }`), so languages
#   that inflect words, such as Turkish, need no suffix on the variable.

app-name = Tenon

## Where HEAD points

head-branch = Branch: { $branch }
head-unborn = Branch: { $branch } (no commits yet)
head-detached = Detached HEAD: { $commit }

## Working tree status

status-clean = Nothing to commit, working tree clean
status-summary = { $count ->
    [one] { $count } changed file
   *[other] { $count } changed files
}
status-staged = Staged
status-unstaged = Not staged
# One line of a change list, e.g. "Modified: src/main.rs".
status-line = { $change }: { $path }

## Kinds of file changes

change-added = Added
change-modified = Modified
change-deleted = Deleted
change-renamed = Renamed (was { $from })
change-copied = Copied (from { $from })
change-type-changed = Type changed
change-untracked = Untracked
change-conflicted = Conflicted
change-intent-to-add = Intent to add

## Errors and warnings

error-not-a-repository = Not inside a git repository: { $path }
error-bare-repository = This is a bare repository, which has no working tree: { $path }
error-unknown-repo = This repository is no longer open.
error-watch-limit = The system's file watch limit ({ $limit }) was reached, so some changes may not show up on their own. Raise fs.inotify.max_user_watches to fix this.
error-watch-limit-unknown = The system's file watch limit was reached, so some changes may not show up on their own.
error-watch-unavailable = Changes in this repository cannot be watched, so they will not show up on their own.
error-agent-start-failed = Could not start the Tenon agent in the WSL distribution { $distro }.
error-protocol-mismatch = The WSL agent speaks protocol version { $theirs }, but this version of Tenon needs { $ours }. Restart Tenon to update the agent.
error-agent-disconnected = Lost the connection to the WSL agent.
error-git-failed = git { $command } failed:
    { $message }
error-git-not-found = git was not found. Install git and make sure it is on the PATH.
error-cancelled = Cancelled.
error-not-found = Not found: { $what }
error-internal = Something went wrong. The details below may help.
error-details = Details: { $detail }

## Window

open-button = Open
open-in-progress = Opening the repository…

## Window and tabs

operation-failed = The operation failed
dialog-cancel = Cancel
open-dialog-title = Open repository
open-dialog-description = A folder on Windows (C:\src\project) or in WSL (\\wsl.localhost\Ubuntu\home\me\project).
tab-new-tooltip = Open repository (Ctrl+T)
welcome-title = No repository open
welcome-description = Open a repository on Windows or in WSL to get started.
welcome-recent = Recent
theme-menu = Theme
theme-light = Light
theme-dark = Dark
theme-system = System
location-windows = Windows
location-wsl = WSL: { $distro }

## Toolbar

toolbar-fetch = Fetch
toolbar-pull = Pull
toolbar-push = Push
toolbar-stash = Stash
toolbar-branch = Branch
toolbar-terminal = Open a terminal here
toolbar-explorer = Show in File Explorer
# A toolbar button with a count, e.g. "Pull 3".
toolbar-with-count = { $label } { $count }
toolbar-cancel-tooltip = Click to cancel
head-detached-short = Detached at { $commit }
progress-fetching = Fetching…
progress-pulling = Pulling…
progress-pushing = Pushing…
# e.g. "Fetching… 45%"
progress-percent = { $action } { $percent }%

## Sidebar

sidebar-filter-placeholder = Filter
sidebar-local-changes = Local Changes
sidebar-all-commits = All Commits
sidebar-branches = Branches
sidebar-remotes = Remotes
sidebar-tags = Tags
sidebar-stashes = Stashes
state-merging = A merge is in progress.
state-rebasing = A rebase is in progress.
state-cherry-picking = A cherry-pick is in progress.
state-reverting = A revert is in progress.
state-bisecting = A bisect is in progress.
state-applying-patches = Patches are being applied.
state-continue = Continue
state-abort = Abort

## Branch, tag and stash actions

menu-checkout = Check out { $name }
menu-merge-into-head = Merge { $name } into the current branch
menu-rebase-onto = Rebase the current branch onto { $name }
menu-new-branch-from = New branch from { $name }…
menu-rename = Rename…
menu-delete-branch = Delete { $name }…
menu-delete-remote-branch = Delete { $name } from the remote…
menu-push-tag = Push to { $remote }
menu-delete-tag = Delete tag { $name }
menu-stash-apply = Apply
menu-stash-pop = Apply and delete
menu-stash-drop = Delete
branch-new-title = New branch
branch-new-description = Starts at { $start }.
branch-new-ok = Create and check out
branch-rename-title = Rename branch
branch-rename-ok = Rename
branch-delete-title = Delete branch
branch-delete-description = Delete the branch { $name }? Commits that are on no other branch can be lost.
branch-delete-remote-description = Delete the branch { $name } from the remote repository?
branch-delete-ok = Delete
stash-title = Stash changes
stash-ok = Stash

## Quick Launch and preferences

quick-launch-placeholder = Open a repository or run a command…
quick-launch-repositories = Repositories
quick-launch-commands = Commands
preferences-title = Preferences
preferences-tooltip = Preferences (Ctrl+,)
preferences-theme = Theme
preferences-language = Language
preferences-language-system = System
preferences-language-restart = Takes effect after restarting Tenon.
preferences-folders = Source folders
preferences-folders-placeholder = C:\src; \\wsl.localhost\Ubuntu\home\me\src
preferences-folders-description = Quick Launch (Ctrl+P) lists the repositories in these folders. Separate folders with semicolons.
preferences-fetch = Fetch automatically
preferences-fetch-off = Off
preferences-fetch-minutes = { $minutes ->
    [one] Every minute
   *[other] Every { $minutes } minutes
}
preferences-save = Save

## Console view (until the window exists)

console-watching = Watching { $path }. Press Ctrl+C to quit.
console-usage = Usage: tenon --console REPO_PATH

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

open-placeholder = Repository path, e.g. C:\src\project or \\wsl.localhost\Ubuntu\home\me\project
open-button = Open
open-empty = Open a repository to see its changes.
open-in-progress = Opening the repository…

## Console view (until the window exists)

console-watching = Watching { $path }. Press Ctrl+C to quit.
console-usage = Usage: tenon --console REPO_PATH

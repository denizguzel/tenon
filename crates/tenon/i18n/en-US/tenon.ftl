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
# Window title and title bar badge of a development build (not from the release workflow).
app-name-dev = Tenon Dev
dev-badge = dev
dev-badge-revision = dev · { $branch } · { $commit }
dev-info-title = Development build
dev-info-revision = Branch: { $branch }, commit: { $commit }
dev-info-dirty = Built with uncommitted changes (*)
dev-info-built = Built: { $age }
dev-info-settings = Settings: { $path }
dev-info-agent = WSL agent: { $path }
dev-info-agent-embedded = WSL agent: embedded
dev-info-driver = Driver: { $transport }
dev-info-driver-off = Driver: off
dev-menu-open-settings = Open settings folder
dev-menu-open-logs = Open logs folder
dev-menu-copy-info = Copy build info
dev-menu-restart = Restart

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
change-conflict-both-modified = Conflict: both modified
change-conflict-both-added = Conflict: both added
change-conflict-both-deleted = Conflict: both deleted
change-conflict-added-by-us = Conflict: added by us
change-conflict-added-by-them = Conflict: added by them
change-conflict-deleted-by-us = Conflict: deleted by us
change-conflict-deleted-by-them = Conflict: deleted by them
change-intent-to-add = Intent to add

## Errors and warnings

error-path-not-found = This folder does not exist: { $path }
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
error-git-not-found = git was not found. Install git (Git for Windows for repositories on the Windows disk), or choose the git program in Preferences > Git.
error-git-not-found-macos = git was not found. Install git (the Xcode Command Line Tools or Homebrew), or choose the git program in Preferences > Git.
error-git-not-found-linux = git was not found. Install git with your distribution's package manager, or choose the git program in Preferences > Git.
error-cancelled = Cancelled.
error-not-found = Not found: { $what }
error-internal = Something went wrong.
status-problem-title = Problem with this repository
status-problem-details = Show the details
error-details = Details: { $detail }

## Window

open-button = Open
failure-missing-title = Folder not found
failure-missing-body = Tenon can't find this folder. It may have been moved, renamed or deleted.
failure-not-repo-title = Not a git repository
failure-not-repo-body = This folder is not inside a git repository. Create one here to start tracking its files.
failure-bare-title = Bare repository
failure-bare-body = This repository has no working tree, so there are no files to show.
failure-title = This repository could not be opened
failure-init = Create a repository here
failure-retry = Try again
failure-forget = Remove from recent
failure-close = Close tab
failure-show-details = Show details
failure-hide-details = Hide details
failure-copy-details = Copy details
open-in-progress = Opening the repository…

## Window and tabs

operation-failed = The operation failed
git-failed-title = git { $command } failed
files-and-more = { $files } and { $count } more
git-failure-local-changes-title = Local changes are in the way
git-failure-local-changes = Your uncommitted changes would be overwritten. Commit or stash them first, then try again.
git-failure-local-changes-files = Your uncommitted changes to { $files } would be overwritten. Commit or stash them first, then try again.
git-failure-untracked-title = Untracked files are in the way
git-failure-untracked = Untracked files would be overwritten. Move, delete or commit them first, then try again.
git-failure-untracked-files = Untracked files would be overwritten: { $files }. Move, delete or commit them first, then try again.
git-failure-conflicts-title = Conflicts to resolve
git-failure-conflicts = Some changes conflict. Resolve the conflicts in Local Changes, then continue or abort.
git-failure-conflicts-files = { $count ->
    [one] { $files } has conflicts.
   *[other] { $count } files have conflicts: { $files }.
} Resolve them in Local Changes, then continue or abort.
git-failure-unresolved-title = Unresolved conflicts
git-failure-unresolved = Some conflicts are not resolved yet. Resolve them in Local Changes first, or abort.
git-failure-in-progress-title = Another operation is under way
git-failure-in-progress = A merge, rebase, cherry-pick or revert has not finished yet. Continue or abort it first.
git-failure-nothing-to-commit-title = Nothing to commit
git-failure-nothing-to-commit = There are no staged changes. Stage the changes to commit first.
git-failure-rejected-title = Push rejected
git-failure-rejected = The remote branch has commits this branch does not have. Pull first, then push again.
git-failure-remote-moved-title = Force push stopped
git-failure-remote-moved = The remote branch has changed since your last fetch, so nothing was overwritten. Fetch to see its new commits.
git-failure-diverged-title = Branches have diverged
git-failure-diverged = Both this branch and its remote branch have new commits. Pull with merge or rebase to bring them together.
git-failure-no-upstream-title = No upstream branch
git-failure-no-upstream = This branch does not track a remote branch. Push it with an upstream, or set one in the branch's menu.
git-failure-authentication-title = Authentication failed
git-failure-authentication = The server did not accept your user name, password, token or SSH key.
git-failure-remote-not-found-title = Repository not found
git-failure-remote-not-found = The remote repository does not exist, or your account cannot access it.
git-failure-network-title = Cannot reach the server
git-failure-network = Check your network connection and the remote's address, then try again.
git-failure-exists-title = Name already taken
git-failure-exists = { $name } already exists. Choose another name.
git-failure-not-merged-title = Branch not merged
git-failure-not-merged = { $branch } has commits that no other branch has. Merge it first if you want to keep them.
git-failure-merge-commit-title = Merge commit
git-failure-merge-commit = This is a merge commit, which needs a parent to compare with. Tenon cannot revert or cherry-pick merge commits yet.
git-failure-locked-title = Repository is busy
git-failure-locked = Another git process is working in this repository. Wait for it to finish; if none is running, delete .git/index.lock.
bisect-run-not-ready-title = Bisect cannot run yet
bisect-run-not-ready = Mark a good and a bad commit first; the command takes over from there.
bisect-run-skipped-title = Bisect could not decide
bisect-run-skipped = { $count ->
    [one] Only skipped commits are left. The first bad commit is the one left.
   *[other] Only skipped commits are left. The first bad commit is one of { $count } commits.
}
bisect-run-failed-title = The command stopped the bisect
bisect-run-failed = The command exited with code { $code }, which is neither good, bad nor skip, so the run stopped. Check that the command works in the repository; the bisect is still on.
dialog-cancel = Cancel
dialog-will-run = Will run
dialog-copy-command = Copy the command
open-dialog-title = Open repository
open-dialog-description = A folder on Windows (C:\src\project) or in WSL (\\wsl.localhost\Ubuntu\home\me\project).
open-dialog-description-macos = A folder on this Mac (~/src/project).
open-dialog-description-linux = A folder on this computer (~/src/project).
tab-new-tooltip = Start page (Ctrl+T)
tab-new-tooltip-macos = Start page (⌘T)
tab-all-tooltip = All tabs
tab-menu-copy-path = Copy repository path
tab-menu-copy-linux-path = Copy Linux path
tab-menu-open-web = Open in browser
tab-menu-close = Close tab
tab-menu-close-others = Close other tabs
tab-menu-close-right = Close tabs to the right
tab-group-collapse = Collapse group
tab-group-expand = Expand group
tab-group-compact = Compact tabs
tab-group-show-titles = Show tab titles
tab-group-rename = Rename group…
tab-group-rename-title = Rename group
tab-group-rename-description = Every repository in the group moves to the new name.
tab-group-rename-ok = Rename
tab-group-ungroup = Ungroup
tab-group-close = Close group
welcome-title = No repository open
welcome-description = Open a repository on Windows or in WSL to get started.
welcome-description-macos = Open a repository on this Mac to get started.
welcome-description-linux = Open a repository on this computer to get started.
welcome-recent = Recent
theme-menu = Theme
theme-light = Light
theme-dark = Dark
theme-system = System
location-windows = Windows
location-windows-macos = macOS
location-windows-linux = Linux
status-live = Live
status-live-tooltip = Changes show up as they happen, without refreshing. The dot lights up when one arrives.
location-wsl = WSL: { $distro }
status-fetched = Last fetch: { $age }
status-repositories = { $count ->
    [one] One repository in your recent list and source folders
   *[other] { $count } repositories in your recent list and source folders
}

## Menu bar ("…" when a dialog follows)

menu-file = File
menu-init = Init new repository…
menu-clone = Clone…
menu-open = Open repository…
menu-start-page = Start page
menu-palette = Command palette…
menu-close-tab = Close tab
menu-reopen-tab = Restore closed tab
menu-check-updates = Check for updates…
menu-preferences = Preferences…
menu-exit = Exit
menu-view = View
menu-local-changes = Show Local Changes
menu-all-commits = Show All Commits
menu-references = Show References
menu-zoom = Zoom
menu-zoom-in = Zoom in
menu-zoom-out = Zoom out
menu-zoom-reset = Actual size
menu-repository = Repository
menu-fetch = Fetch
menu-pull = Pull
menu-pull-options = Pull with options…
menu-push-options = Push with options…
menu-push = Push
menu-stash = Stash changes
menu-stash-message = Stash with message…
menu-bar-new-branch = New branch…
menu-lfs = Git LFS
menu-lfs-fetch = Fetch
menu-lfs-pull = Pull
menu-lfs-push = Push
menu-lfs-prune = Prune old objects
menu-lfs-install = Install in this repository
menu-apply-patch = Apply patch…
menu-open-explorer = Open in File Explorer
menu-open-explorer-macos = Open in Finder
menu-open-explorer-linux = Open in the file manager
menu-open-console = Open in console
menu-repo-settings = Settings for this repository…
menu-window = Window
menu-next-tab = Next tab
menu-previous-tab = Previous tab
menu-help = Help
menu-shortcuts = Keyboard shortcuts
menu-about = About Tenon
# macOS menu bar
menu-mac-services = Services
menu-mac-hide = Hide Tenon
menu-mac-hide-others = Hide Others
menu-mac-show-all = Show All
menu-mac-quit = Quit Tenon
menu-mac-minimize = Minimize
menu-log-folder = Open log folder
about-version = Version { $version }
about-development = { $version } (development build)
about-description = The git client that keeps up: every change shows up the moment it's made, in WSL repositories too.
about-description-macos = The git client that keeps up: every change shows up the moment it's made.
about-description-linux = The git client that keeps up: every change shows up the moment it's made.
about-built-with = Written in Rust with GPUI and gpui-kit.
about-license = Licensed under the MIT License.
about-licenses = Open source licenses
licenses-title = Open source licenses
licenses-hint = Tenon's license and those of the software it is built on. Click an entry to read it.
licenses-search = Search by name

## Toolbar

toolbar-fetch = Fetch
toolbar-pull = Pull
toolbar-push = Push
toolbar-cancel-tooltip = Click to cancel
header-fetch = Fetch
header-pull = Pull
header-push = Push
header-publish = Publish
header-publish-tooltip = Push this branch to { $remote } and track it there
head-detached-short = Detached at { $commit }
progress-fetching = Fetching…
progress-pulling = Pulling…
progress-pushing = Pushing…
# e.g. "Fetching… 45%"
progress-percent = { $action } { $percent }%
# An action or git's phase with the bytes moved, e.g. "Pushing… 45% · 35.9 MB / ~76.3 MB"
progress-transfer = { $action } · { $transfer }
# Bytes moved, of about how many, and per second; sizes come with their unit.
transfer-total-speed = { $done } / ~{ $total } · { $speed }/s
transfer-total = { $done } / ~{ $total }
transfer-speed = { $done } · { $speed }/s

## Running tasks: the title bar's pill and its list

# The title bar's pill while work runs, e.g. "2 tasks · 34%".
tasks-pill = { $count ->
    [one] 1 task
   *[other] { $count } tasks
}
tasks-pill-percent = { $count ->
    [one] 1 task · { $percent }%
   *[other] { $count } tasks · { $percent }%
}
# The pill while one task runs, e.g. "Pushing · 34%".
tasks-pill-single = { $task } · { $percent }%
# The pill once the last task ended while its list was open.
tasks-none = No tasks
tasks-tooltip = Running tasks
tasks-title = Running tasks
tasks-empty = Nothing is running.
tasks-percent = { $percent }%
tasks-cancel = Cancel
tasks-fetching = Fetching
tasks-pulling = Pulling
tasks-pushing = Pushing
tasks-cloning = Cloning
tasks-bisect = Running git bisect
tasks-reading-history = Reading history
tasks-searching-history = Searching history
tasks-commit-graph = Speeding up history
tasks-commit-graph-detail = Writing a commit-graph; large histories load slowly until it is done

## Sidebar

sidebar-filter-placeholder = Filter branches and tags
sidebar-local-changes = Local Changes
sidebar-all-commits = All Commits
sidebar-branches = Branches
sidebar-remotes = Remotes
sidebar-tags = Tags
sidebar-local-only = On no remote: not pushed yet, or deleted there
sidebar-stashes = Stashes
sidebar-tree-label = Branches, remotes and tags

## Several refs picked in the sidebar
sidebar-picked = { $count ->
    [one] 1 selected
   *[other] { $count } selected
}
sidebar-picked-actions = Actions for the selected refs
sidebar-picked-clear = Clear the selection
sidebar-none-merged = No branch is merged into the current branch.
sidebar-none-gone = No branch has an upstream that was deleted.
menu-select-merged = Select merged branches
menu-select-gone = Select branches whose upstream was deleted
bulk-push-branches = { $count ->
    [one] Push 1 branch
   *[other] Push { $count } branches
}
bulk-fast-forward = { $count ->
    [one] Fast-forward 1 branch to its upstream
   *[other] Fast-forward { $count } branches to their upstreams
}
bulk-local-branches = { $count ->
    [one] Create 1 local branch
   *[other] Create { $count } local branches
}
bulk-push-tags = { $count ->
    [one] Push 1 tag to { $remote }
   *[other] Push { $count } tags to { $remote }
}
bulk-compare = Compare { $from } with { $to }
bulk-show-only = Show only these in History
bulk-hide = Hide from History
bulk-pin = { $count ->
    [one] Pin 1 branch
   *[other] Pin { $count } branches
}
bulk-unpin = { $count ->
    [one] Unpin 1 branch
   *[other] Unpin { $count } branches
}
bulk-copy-names = Copy names
bulk-delete = { $count ->
    [one] Delete 1 ref…
   *[other] Delete { $count } refs…
}
bulk-delete-tags-remote = Delete, and the tags on { $remote } too…
bulk-delete-title = { $count ->
    [one] Delete 1 ref
   *[other] Delete { $count } refs
}
bulk-delete-description = Local branches are deleted even if they are not merged. What is deleted on a remote is gone for everyone.
bulk-delete-list = To delete
bulk-delete-unmerged = Not merged into the current branch, so their commits may be lost: { $names }
bulk-delete-head = { $name } is checked out and stays.
bulk-delete-ok = Delete
bulk-deleted = { $count ->
    [one] Deleted 1 ref
   *[other] Deleted { $count } refs
}
bulk-item-branch = Branch { $name }
bulk-item-remote-branch = Remote branch { $name }
bulk-item-tag = Tag { $name }
state-merging = A merge is in progress.
state-rebasing = A rebase is in progress.
state-cherry-picking = A cherry-pick is in progress.
state-reverting = A revert is in progress.
state-bisecting = A bisect is in progress.
state-applying-patches = Patches are being applied.
state-continue = Continue
state-abort = Abort

## Branch, tag and stash actions

menu-checkout = Check out
menu-merge-into-head = Merge '{ $name }' into '{ $head }'…
menu-rebase-onto = Rebase '{ $head }' onto '{ $name }'
menu-delete = Delete…
menu-branch-pull = Pull…
menu-branch-force-push = Force push to '{ $remote }'
menu-branch-push = Push to '{ $remote }'
menu-branch-pull-request = Create pull request
branch-mark-pinned = Pin to the top of the list
branch-mark-filtered = Filter: All Commits shows only filtered branches
branch-mark-hidden = Hide from All Commits
menu-interactive-rebase-onto = Interactively rebase '{ $head }' onto '{ $name }'…
menu-rename = Rename…
menu-push-tag = Push to '{ $remote }'
menu-stash-apply = Apply
menu-stash-pop = Apply and delete
menu-stash-drop = Delete
branch-new-title = New branch
branch-new-hint = Use '/' as a path separator to create folders.
branch-new-name = Name
branch-new-start = Starting at
branch-new-checkout = Check out the new branch
branch-new-create = Create branch
branch-new-exists = A branch with this name already exists.
branch-rename-title = Rename branch
branch-rename-ok = Rename
branch-delete-title = Delete branch
branch-delete-description = Delete the branch { $name }? Commits that are on no other branch can be lost.
branch-delete-remote-description = Delete the branch { $name } from the remote repository?
branch-delete-ok = Delete
branch-deleted = Deleted { $name }
toast-undo = Undo
toast-pull = Pull
toast-stash-and-switch = Stash and switch
stash-title = Stash changes
stash-ok = Stash

## The command palette and preferences

palette-placeholder = Open a repository or path, or run a command…
palette-repositories = Repositories
palette-commands = Commands
preferences-title = Preferences
preferences-tooltip = Preferences (Ctrl+,)
preferences-tooltip-macos = Preferences (⌘,)
preferences-theme = Theme
preferences-language = Language
preferences-language-system = System
preferences-language-restart = Takes effect after restarting Tenon.
preferences-folders = Source folders
preferences-folders-empty = No folders yet.
preferences-folders-remove = Remove from the list
preferences-folders-add = Add folder…
preferences-folders-description = Repositories in these folders appear in the command palette (Ctrl+K).
preferences-folders-description-macos = Repositories in these folders appear in the command palette (⌘K).
update-check = Check for updates
update-none = Tenon is up to date.
update-package-managed = Tenon was installed with your package manager, so its updates come with the system's updates.
update-failed = Could not check for updates. Details are in the log.
update-badge = Update
update-badge-tooltip = Tenon { $version } is available
update-installing = Updating…
update-title = Tenon { $version } is available
update-current = You have { $current }. Tenon downloads the update, checks it and installs it while you work; restart when it suits you. Open tabs come back.
update-no-file = This release has no download for this computer. Get it from the release page.
update-later = Later
update-install = Update
update-open-page = Release page
update-install-failed = Could not install the update. Details are in the log.
update-ready = Restart to update
update-ready-tooltip = Tenon { $version } is installed. Click to restart into it; open tabs come back.
update-ready-toast = The update is installed. Click "Restart to update" at the top right when it suits you.
update-restart-failed = Could not restart Tenon. Close and open it again to use the update.
preferences-fetch = Automatic fetch
preferences-fetch-off = Off
preferences-fetch-minutes = { $minutes ->
    [one] Every minute
   *[other] Every { $minutes } minutes
}
preferences-tab-general = General
preferences-tab-appearance = Appearance
preferences-tab-git = Git
preferences-tab-integrations = Integrations
preferences-general-hint = Language and repositories.
preferences-appearance-hint = Theme, layout, code and avatars.
preferences-git-hint = Your identity, pulling and the git program.
preferences-integrations-hint = Custom commands and hosting services.
preferences-change-signs = + and − marks
preferences-change-signs-description = At the start of added and removed lines, besides the colors.
preferences-avatars = Avatars
preferences-gravatar = Load pictures from Gravatar
preferences-gravatar-description = Sends a hash of the author's email. GitHub's private addresses use GitHub instead.
preferences-avatar-style = Default avatar
preferences-avatar-style-description = Used when Gravatar is off or has no picture for the author. Generated styles are downloaded from DiceBear with a hash of the email; Initials downloads nothing.
avatar-style-initials = Initials (no download)
avatar-style-glass = Glass
avatar-style-shapes = Shapes
avatar-style-rings = Rings
avatar-style-identicon = Identicon
avatar-style-thumbs = Thumbs
avatar-style-notionists = Notionists
avatar-style-lorelei = Lorelei
avatar-style-bottts = Bots
avatar-style-fun-emoji = Emoji
preferences-sidebar-counts = Sidebar counts
preferences-sidebar-counts-description = How many items each section holds.
preferences-commit-order = Commit order
preferences-git-program = Git program
preferences-git-program-description = Used for repositories on the Windows disk. Empty finds git on PATH or in Git for Windows' folder. Repositories in WSL use the git inside WSL.
preferences-git-program-description-macos = Empty finds git on PATH (Homebrew, or the Xcode Command Line Tools).
preferences-git-program-description-linux = Empty finds git on PATH.
preferences-git-program-placeholder = Find automatically
preferences-git-program-browse = Browse…
preferences-program = Program
preferences-git-program-pick = Choose git.exe
git-status-checking = Looking for git…
git-status-path = Git { $version } from PATH.
git-status-at = Git { $version }: { $program }
git-status-old = Git { $version } is too old. Tenon needs { $min } or later.
git-status-broken = This program does not run as git: { $program }
git-status-missing = No git was found.
git-missing-title = Git is not installed
git-missing-body = Repositories on the Windows disk need Git for Windows. Repositories in WSL use the git inside WSL and work without it.
git-missing-body-macos = Install git with the Xcode Command Line Tools (xcode-select --install) or Homebrew (brew install git).
git-missing-body-linux = Install git with your distribution's package manager (for example: sudo apt install git).
git-old-title = Git { $version } is too old
git-old-body = Repositories on the Windows disk need Git { $min } or later.
git-old-body-macos = Tenon needs Git { $min } or later.
git-old-body-linux = Tenon needs Git { $min } or later.
git-broken-title = The git program in Preferences does not run
git-broken-body = Tenon could not run { $program }. Choose another one, or leave the setting empty to find git automatically.
git-install-winget = Install with winget
git-update-winget = Update with winget
git-download = Download Git
git-set-path = Choose git…
git-check-again = Check again
git-not-now = Not now
git-winget-started = winget is running in its own window. Tenon looks for git again when it closes.
git-winget-failed = winget could not be started. Download Git from git-scm.com instead.
preferences-pull = Pull
preferences-pull-mode = Pull method
preferences-pull-merge = Merge
preferences-pull-rebase = Rebase
preferences-pull-autostash = Stash before pulling
preferences-pull-autostash-description = Sets uncommitted changes aside and reapplies them afterwards.
preferences-order-date = By date
preferences-order-topological = Topological
preferences-commit-order-description = Topological keeps each branch's commits together.
preferences-windows = Windows
preferences-windows-macos = macOS
preferences-windows-linux = Linux
preferences-identity = Identity
preferences-identity-description = Used for commits in repositories that do not set their own (user.name and user.email). Windows and each WSL distribution keep their own.
preferences-identity-description-macos = Used for commits in repositories that do not set their own (user.name and user.email).
preferences-identity-description-linux = Used for commits in repositories that do not set their own (user.name and user.email).
preferences-identity-failed = Could not save the git identity
avatar-shuffle = Another avatar
avatar-shuffle-tooltip = Click for another generated avatar
avatar-reset = Back to the first avatar

## History

history-search-placeholder = Search commits (message, author, SHA)
history-filters-show = Show filters
history-filters-hide = Hide filters
history-uncommitted = Uncommitted changes ({ $count })
history-empty-title = No commits yet
history-empty-description = The history appears here after the first commit.
history-no-results-title = No matching commits
history-no-results-description = Try a different search term.
history-failed-title = The history could not be read
history-retry = Retry
history-more-refs = +{ $count }
history-files-all = All files
history-select-commit = Select a commit to see its details.
history-uncommitted-description = { $count ->
    [one] One file has uncommitted changes.
   *[other] { $count } files have uncommitted changes.
}
history-show-local-changes = Show Local Changes
history-new-tag-title = New tag
tag-hint = Names a commit, e.g. a release.
history-new-tag-ok = Create tag
history-reset-hard-title = Hard reset
history-reset-hard-description = Reset the current branch to { $commit } and discard all uncommitted changes? This cannot be undone.
history-reset-hard-ok = Reset and discard
commit-detail-author = Author
commit-detail-committer = Committer
commit-detail-sha = SHA
commit-detail-parent-label = { $count ->
    [one] Parent
   *[other] Parents
}
commit-detail-when = { $date } { $offset }
commit-detail-person = { $name } <{ $email }>
commit-detail-copy-sha = Copy SHA
commit-detail-show-message = Show message
commit-detail-hide-message = Hide message
commit-detail-committed-by = Committed by { $name } { $date }
commit-detail-root = Root commit, no parents.
commit-detail-files = { $count ->
    [one] One file changed
   *[other] { $count } files changed
}
commit-detail-no-files = No files changed.
commit-detail-select-file = Select a file to see its changes.
commit-detail-select-tree-file = Select a file to see its content.
commit-detail-binary = This is a binary file; there is no preview.
commit-detail-too-large = This file is too large to show ({ $size } bytes).
commit-detail-unchanged = The content did not change.
size-bytes = { $n } B
size-kilobytes = { $n } KB
size-megabytes = { $n } MB
size-gigabytes = { $n } GB
image-before = Before
image-after = After
image-added = Added
image-deleted = Deleted
preview-changes = Changes
preview-rendered = Preview
preview-before-after = Before and after
preview-keys = Keys
preview-table = Table
preview-change-counts = { $added } added · { $changed } changed · { $removed } removed
preview-same-data = The data is the same; only the formatting changed.
preview-data-root = (whole document)
preview-unreadable-old = The old version is not valid { $format }.
preview-unreadable-new = The new version is not valid { $format }.
preview-cut = Only the first { $count } changes are listed.
preview-rows-cut = Only the first { $rows } rows are shown.
preview-all-rows = All rows
preview-changed-rows = Changed rows
preview-packages = Packages
preview-cells = Cells
notebook-code-cell = Code cell { $number }
notebook-markdown-cell = Markdown cell { $number }
notebook-raw-cell = Raw cell { $number }
notebook-code = Code cell
notebook-markdown = Markdown cell
notebook-raw = Raw cell
notebook-was = was cell { $number }
notebook-added = Added
notebook-removed = Removed
notebook-edited = Edited
notebook-outputs-changed = Outputs changed
notebook-output = Output
notebook-unchanged-cells = { $count ->
    [one] 1 unchanged cell
   *[other] { $count } unchanged cells
}
notebook-image = Image · { $format } · { $size }
notebook-other-output = { $mime } output
notebook-with-outputs = With outputs
notebook-without-outputs = Without outputs
notebook-all-cells = All cells
notebook-changed-cells = Changed cells
notebook-same = The cells are the same.
notebook-only-outputs = Only the outputs changed.
notebook-unreadable-old = The old version is not a readable notebook.
notebook-unreadable-new = The new version is not a readable notebook.
preview-package-counts = { $added } added · { $updated } updated · { $removed } removed
preview-same-packages = The same packages are locked; only the file's details changed.
preview-unreadable-lockfile-old = The old version of this lockfile could not be read.
preview-unreadable-lockfile-new = The new version of this lockfile could not be read.
preview-major = major
preview-direct = direct
preview-mode = Mode
preview-now-executable = now executable
preview-no-longer-executable = no longer executable
preview-symlink = Symbolic link to
preview-lfs = Stored in Git LFS
preview-submodule = Submodule commit
preview-submodule-dirty = has uncommitted changes
preview-submodule-added = { $count ->
    [one] 1 new commit
   *[other] { $count } new commits
}
preview-submodule-removed = { $count ->
    [one] 1 commit no longer included
   *[other] { $count } commits no longer included
}
preview-submodule-commits-missing = The commits in between are not in the submodule's checkout. Update the submodule to list them.
preview-submodule-no-move = The submodule points at the same commit.
binary-kind-pdf = PDF document
binary-kind-zip = ZIP archive
binary-kind-tar = Tar archive
binary-kind-gzip = Gzip archive
binary-kind-7z = 7-Zip archive
binary-kind-rar = RAR archive
binary-kind-font = Font
binary-kind-web-font = Web font
binary-kind-wasm = WebAssembly module
binary-kind-sqlite = SQLite database
binary-kind-elf = Linux executable
binary-kind-exe = Windows executable
binary-kind-macho = macOS executable
binary-kind-unknown = Binary file
binary-kind-video = Video
binary-kind-audio = Audio
binary-format = Format
binary-duration = Duration
binary-resolution = Resolution
binary-frame-rate = Frame rate
binary-fps = { $fps } fps
binary-video-codec = Video codec
binary-audio-codec = Audio codec
binary-sample-rate = Sample rate
binary-khz = { $khz } kHz
binary-channels = Channels
binary-channel-count = { $count ->
    [1] Mono
    [2] Stereo
   *[other] { $count } channels
}
binary-bit-depth = Bit depth
binary-bits = { $bits } bit
binary-bitrate = Bitrate
binary-kbps = { $kbps } kbit/s
binary-size-change = { $change } ({ $percent }%)
binary-pages = Pages
binary-title = Title
binary-pdf-version = PDF version
binary-font-family = Family
binary-font-version = Version
binary-font-glyphs = Glyphs
binary-contents = Contents
binary-sample = Sample
binary-hex = Hex
binary-same-contents = The archive holds the same files.
binary-same-bytes = The bytes are the same.
binary-differing-rows = { $count ->
    [one] 1 row differs, starting at { $offset }
   *[other] { $count } rows differ, the first at { $offset }
}
binary-font-pangram = The quick brown fox jumps over the lazy dog
binary-font-in-use = This font has the same name as one Tenon uses, so it is not shown.
binary-font-unreadable = This font could not be loaded.
image-mode-side-by-side = Side by side
image-mode-swipe = Swipe
image-mode-onion = Onion skin
image-mode-difference = Difference
image-zoom-in = Zoom in
image-zoom-out = Zoom out
image-zoom-fit = Fit
image-zoom-toggle = Switch between fitting the pane and actual size (Ctrl + wheel zooms)
image-zoom-toggle-macos = Switch between fitting the pane and actual size (⌘ + scroll zooms)
image-play = Play animation
image-pause = Pause animation
image-size = { $width } × { $height }
image-frames = { $count ->
    [one] 1 frame
   *[other] { $count } frames
}
image-layers = { $count ->
    [one] 1 layer
   *[other] { $count } layers
}
image-view-image = Image
image-view-grid = Grid
image-view-animate = Animate
image-pixel-crisp = Crisp pixels (nearest-neighbor)
image-pixel-smooth = Smooth pixels
image-pixel-grid = Pixel grid (400%+)
image-backdrop-checker = Backdrop: Checkerboard
image-backdrop-checker-light = Backdrop: Light checkerboard
image-backdrop-solid-dark = Backdrop: Dark
image-backdrop-solid-light = Backdrop: Light
image-backdrop-solid-neutral = Backdrop: Neutral gray
image-jump-change = Focus changed area
image-next-changed-frame = Next changed frame
image-changed-frames = { $count ->
    [one] 1 frame changed
   *[other] { $count } frames changed
}
image-frame-counter = { $current } / { $total }
image-prev-frame = Previous frame
image-next-frame = Next frame
image-fps = { $fps } fps
image-fps-tooltip = Animation speed (click to change)
image-sheet-grid = { $width } × { $height } · { $count }f
image-sheet-grid-tooltip = Sprite frame size (click to cycle detected sizes)
image-tag-all = All frames
image-tag-tooltip = Animation tag (click to switch)
image-difference-comparing = Comparing pixels…
image-difference-none = No pixels changed
image-difference-changed = { $count ->
    [one] 1 pixel changed ({ $percent }%)
   *[other] { $count } pixels changed ({ $percent }%)
}
image-difference-unavailable = These pictures can't be compared pixel by pixel
menu-commit-checkout = Check out
menu-commit-new-branch = New branch…
menu-commit-new-tag = New tag…
menu-commit-cherry-pick = Cherry-pick
menu-commit-revert = Revert
menu-commit-reset = Reset '{ $head }' to here
menu-commit-reset-soft = Soft: keep all changes
menu-commit-reset-mixed = Mixed: keep changes unstaged
menu-commit-reset-hard = Hard: discard all changes
menu-commit-copy-sha = Copy SHA
commit-reword-title = Edit commit message
commit-reword-ok = Save
menu-commit-open-in-browser = Open in browser
menu-commit-copy-message = Copy message

## Console view (until the window exists)

console-watching = Watching { $path }. Press Ctrl+C to quit.
console-usage = Usage: tenon --console REPO_PATH

## Local Changes

changes-unstaged = Unstaged
changes-staged = Staged
changes-stage-all = Stage all
changes-unstage-all = Unstage all
changes-stage-selected = { $count ->
    [one] Stage
   *[other] Stage { $count }
}
changes-unstage-selected = { $count ->
    [one] Unstage
   *[other] Unstage { $count }
}
changes-stage-tooltip = Stage (Enter)
changes-unstage-tooltip = Unstage (Enter)
changes-menu-stage = Stage
changes-menu-unstage = Unstage
changes-menu-discard = Discard changes…
changes-menu-copy-path = Copy path
file-header-copy-path = Copy path
changes-menu-show-in-explorer = Show in Explorer
changes-menu-show-in-explorer-macos = Show in Finder
changes-menu-show-in-explorer-linux = Show in the file manager
changes-discard-title = Discard changes
changes-discard-description = { $count ->
    [one] Discard the changes in { $count } file? This cannot be undone.
   *[other] Discard the changes in { $count } files? This cannot be undone.
}
changes-discard-ok = Discard
changes-empty-title = No local changes
changes-empty-description = The working tree is clean.
changes-select-title = No file selected
changes-select-description = Select a file to see its changes.

diff-hunk-stage = Stage
diff-hunk-unstage = Unstage
diff-hunk-discard = Discard…
diff-stage-hunk = Stage hunk
diff-unstage-hunk = Unstage hunk
diff-discard-hunk = Discard hunk…
diff-stage-lines = Stage selected lines
diff-unstage-lines = Unstage selected lines
diff-discard-lines = Discard selected lines
diff-discard-hunk-title = Discard hunk
diff-discard-hunk-description = Discard this hunk from the working tree? This cannot be undone.
diff-discard-lines-title = Discard lines
diff-discard-lines-description = Discard the selected lines from the working tree? This cannot be undone.
diff-discard-ok = Discard
diff-previous-change = Previous change
diff-next-change = Next change
diff-wrap-lines = Wrap lines
diff-side-by-side = Side by side
diff-binary-title = Binary file
diff-binary-description = A binary file cannot be shown as text.
diff-too-large-title = File too large
diff-too-large-description = This file is too large to show as text.
diff-unchanged-title = No textual changes
diff-unchanged-description = Only the file mode or other metadata changed.
diff-error-title = The diff could not be loaded
diff-patch-unavailable = This change cannot be split into hunks.

commit-subject-placeholder = Subject
commit-description-placeholder = Description
commit-amend = Amend last commit
commit-button = Commit
commit-all-button = Commit all ({ $count })
commit-staged-button = { $count ->
    [one] Commit { $count } file
   *[other] Commit { $count } files
}
commit-amend-button = Amend commit
commit-and-push = Commit and push
commit-more = More commit actions
commit-tooltip = Commit (Ctrl+Enter)
commit-tooltip-macos = Commit (⌘↩)
commit-disabled-no-subject = Enter a subject first.
commit-disabled-nothing-staged = Stage some changes first.
changes-unstaged-empty = No changes
changes-staged-empty = Nothing staged

## Credentials

credential-title = Authentication
credential-ok = Continue
credential-host-title = Unknown host
credential-host-trust = Trust and connect

## Clone and init

clone-title = Clone
clone-hint = Copies a remote repository to this computer.
clone-url = URL
clone-url-placeholder = https://github.com/owner/repository.git
clone-folder = Folder
clone-browse = Choose a folder
folder-path-title = Folder path
folder-path-description = There is no system folder dialog here. Type the folder's path.
clone-name = Name
clone-recursive = Clone submodules too
clone-ok = Clone
clone-in-progress = Cloning into { $path }…
init-title = New repository
init-failed = Could not create the repository

## Submodules

sidebar-submodules = Submodules
submodule-not-initialized = not initialized
submodule-modified = modified
menu-submodule-open = Open
menu-submodule-update = Update
menu-submodule-remove = Remove…
menu-submodule-add = Add submodule…
menu-submodules-update = Update all
menu-submodules-sync = Sync URLs
submodule-add-title = Add submodule
submodule-add-hint = Adds another repository inside this one.
submodule-add-ok = Add
submodule-path = Path
submodule-path-description = Where it goes, relative to the repository root.
submodule-branch = Branch
submodule-branch-placeholder = Optional: the branch to follow
submodule-remove-title = Remove submodule
submodule-remove-description = Remove the submodule “{ $path }” from the working tree, the index and .gitmodules? The removal is staged; commit it to finish.
submodule-remove-ok = Remove

## Remotes

menu-remote-add = Add remote…
menu-remote-copy-url = Copy URL
menu-copy-name = Copy name
menu-branch-track = Tracking
menu-branch-untrack = Stop tracking
menu-branch-fast-forward = Fast-forward to '{ $upstream }'
remote-add-title = Add remote
remote-name = Name
remote-url = URL
remote-add-ok = Add
remote-remove-title = Remove remote
remote-remove-description = Remove the remote { $remote } and its remote branches? The repository on the server is not touched.
remote-remove-ok = Remove

conflict-summary = { $count ->
    [one] { $count } conflict, { $resolved } resolved
   *[other] { $count } conflicts, { $resolved } resolved
}
conflict-none-left = No conflict markers left
conflict-none-left-description = Mark the file resolved to stage it as it is.
merge-ours = Yours
merge-result = Result
merge-theirs = Theirs
merge-take-ours = Take this change into the result
merge-append-ours = Add this change after the one taken
merge-take-theirs = Take this change into the result
merge-append-theirs = Add this change after the one taken
merge-ignore = Leave this change out
merge-edit = Edit the result
merge-reset = Undo the choices for this conflict
merge-edit-title = Edit the result
merge-edit-hint = This text replaces the conflict in the merged file.
merge-edit-ok = Apply
merge-previous = Previous conflict
merge-next = Next conflict
conflict-take-ours = Take ours
conflict-take-ours-tooltip = Resolve the whole file with the version from the current branch
conflict-take-theirs = Take theirs
conflict-take-theirs-tooltip = Resolve the whole file with the version from the incoming branch
conflict-mark-resolved = Mark resolved
conflict-mark-resolved-tooltip = Save the merged file and stage it
conflict-stage-resolved = Stage resolved
conflict-stage-resolved-tooltip = Stage every conflicted file whose conflicts are all resolved: picked in the conflict editor, or with no conflict markers left
conflict-stage-resolved-none = No resolved conflicted files to stage
conflict-resolve-all-first = Resolve every conflict first
conflict-binary-title = Binary file in conflict
conflict-too-large-title = File in conflict is too large
conflict-opaque-description = Choose which version to keep.
conflict-missing-title = Deleted on one side
conflict-missing-description = Choose whether to keep the file or delete it.

## Diff options

diff-ignore-whitespace = Ignore whitespace
diff-less-context = Fewer context lines
diff-more-context = More context lines
diff-entire-file = Show entire file
diff-unified = Unified
diff-options = Options
diff-options-title = Diff options
diff-options-scope = Applies to every diff
diff-options-saved = Saved with your preferences
diff-options-reset = Reset
diff-ignore-whitespace-hint = Hide changes that only touch spaces and tabs
diff-entire-file-hint = Not only the changes and their context
diff-wrap-lines-hint = Long lines continue on the next row
diff-context-label = Context lines
diff-context-hint = Unchanged lines around each change
diff-context-hint-entire = Not used while the entire file is shown
diff-layout = Layout
diff-change-position = { $current } / { $total }
diff-change-position-label = Change { $current } of { $total }
diff-more-actions = File actions
diff-stage-file = Stage file
diff-unstage-file = Unstage file
diff-stage-lines-count = { $count ->
    [one] Stage 1 line
   *[other] Stage { $count } lines
}
diff-unstage-lines-count = { $count ->
    [one] Unstage 1 line
   *[other] Unstage { $count } lines
}

## Repository settings

repo-settings-name = User name
repo-settings-email = Email
repo-settings-identity-description = Used for commits in this repository only. Leave empty to use your global git identity.
repo-config-entries = Other entries in .git/config
repo-config-empty = No other entries.
repo-config-value = Value
repo-config-add = Add entry
repo-config-remove = Remove entry
repo-config-invalid-key = Keys look like section.name, for example core.autocrlf.
repo-config-duplicate-key = This key is already in the list.
repo-config-description = These apply to this repository only and override your global git config. An empty value removes the key. Keys with several values can only be removed here.

## Custom commands

palette-custom = Custom commands
palette-hint-move = ↑↓ to move
palette-hint-run = Enter to run
palette-hint-close = Esc to close
preferences-commands = Custom commands
preferences-commands-placeholder = Last week = log --oneline --since="1 week ago"
preferences-commands-description = One per line: a name, "=", then git's arguments. ${"{"}branch{"}"} is the current branch, ${"{"}head{"}"} the current commit. Run them from the command palette (Ctrl+K).
preferences-commands-description-macos = One per line: a name, "=", then git's arguments. ${"{"}branch{"}"} is the current branch, ${"{"}head{"}"} the current commit. Run them from the command palette (⌘K).
preferences-hosting = Hosting services
preferences-hosting-description = Self-hosted servers, such as a company GitLab or Bitbucket Server, so Open in browser and Create pull request lead to the right pages. Fill in the web address only if the site is not at https://host.
preferences-hosting-host = Host
preferences-hosting-host-placeholder = git.example.com
preferences-hosting-kind = Service
preferences-hosting-web = Web address
preferences-hosting-web-placeholder = Optional
preferences-hosting-add = Add server
preferences-hosting-remove = Remove
hosting-kind-github = GitHub, Gitea or Forgejo
hosting-kind-gitlab = GitLab
hosting-kind-bitbucket = Bitbucket Cloud
hosting-kind-bitbucket-server = Bitbucket Server / Data Center
custom-command-invalid = The command has an unclosed quote.
custom-command-no-output = The command printed nothing.
dialog-close = Close

## Interactive rebase

menu-commit-merge = Merge into '{ $head }'…
menu-commit-rebase = Rebase '{ $head }' onto this
menu-commit-interactive-rebase = Interactive rebase…
rebase-title = Interactive rebase
rebase-hint = Reorder, squash, reword or drop commits, then replay them.
rebase-description = { $count ->
    [one] { $count } commit after the selected one, oldest first. Pick what happens to it.
   *[other] { $count } commits after the selected one, oldest first. Pick what happens to each and reorder them.
}
rebase-start = Rebase
rebase-todo = Todo list
rebase-pick = Pick
rebase-reword = Reword
rebase-edit = Edit
rebase-squash = Squash
rebase-fixup = Fixup
rebase-drop = Drop
rebase-move-up = Move up
rebase-move-down = Move down
rebase-nothing = There are no commits to rebase after this one on the current branch.
rebase-problem-all-dropped = Every commit is dropped; keep at least one.
rebase-problem-first-melds = The first kept commit cannot be squashed or fixed up: there is nothing before it to meld into.

## Patches

menu-commit-save-patch = Save as patch…
patch-saved = Patch saved to { $path }
patch-save-failed = Could not save the patch
patch-apply-title = Apply patch…
patch-apply-failed = Could not read the patch

## Worktrees

sidebar-worktrees = Worktrees
menu-new-branch = New branch…
menu-new-worktree = New worktree…
menu-branch-worktree = Check out in new worktree…
menu-worktree-switch = Switch to this worktree
menu-worktree-open = Open in new tab
menu-worktree-remove = Remove worktree…
menu-worktree-move = Move…
menu-worktree-lock = Lock
menu-worktree-unlock = Unlock
menu-worktrees-prune = Clean up deleted worktrees
worktree-switch-failed = Could not switch to the worktree
worktree-missing = folder missing
worktree-move-title = Move worktree
worktree-move-description = Move the worktree at { $path } to:
worktree-move-ok = Move
worktree-add-title = New worktree
worktree-add-description = Check out { $branch } in a new worktree at:
worktree-add-ok = Create worktree
worktree-new-title = New worktree with a new branch
worktree-branch = Branch
worktree-path = Path
worktree-remove-title = Remove worktree
worktree-remove-description = Remove the worktree at { $path }? Its folder is deleted; the branch stays.
worktree-remove-ok = Remove

## Pull and push dialogs

pull-title = Pull
pull-hint = Brings the remote branch's new commits into the current branch.
pull-ok = Pull
pull-remote-branch = Remote branch
pull-choose-branch = Choose a branch
pull-rebase = Rebase instead of merge
pull-autostash = Stash and reapply local changes
pull-no-remote-branches = There are no remote branches to pull from. Fetch first.
# Fetch, Pull or Push in a repository without any remote.
sync-no-remote = This repository has no remote yet.
push-title = Push
push-hint = Sends the commits of the checked local branches to the remote repository.
push-ok = Push
push-branches = Branches
push-to = To
push-track = Track
push-pending-new = new branch
push-pending-up-to-date = up to date
push-pending-ahead = ↑ { $ahead }
push-pending-behind = ↓ { $behind }
push-pending-diverged = ↑ { $ahead } ↓ { $behind }
push-tags = Push all tags
push-force = Force push
push-force-description = Overwrites the remote branch, unless someone else pushed to it since your last fetch (--force-with-lease).
# Asked before forcing main, master or develop.
push-force-shared = Overwrite { $branch } on the remote? You rewrote its history, and others may have work based on the commits this replaces.
# A rejected push of a branch that was rebased or amended; the button is push-force.
push-rewritten = You rewrote this branch's history since you pushed it. A force push replaces the old commits on the remote.
push-no-remote = This repository has no remotes.
push-detached = Check out a branch to push.
file-menu-history = File history
file-menu-blame = Blame
file-tab-history = History
file-tab-blame = Blame
file-history-empty = No commit changed this file.
file-history-select = Select a commit to see how it changed this file.
file-blame-empty = This file is empty.
file-blame-uncommitted = Not committed yet
file-blame-tooltip = { $summary } ({ $author }, { $date })

## Ignoring files

changes-menu-open = Open
changes-menu-ignore = Ignore
changes-ignore-file = Ignore this file
changes-ignore-extension = Ignore all { $pattern } files
changes-ignore-folder = Ignore folder { $folder }

## New tag dialog

tag-commit = Commit
tag-name = Name
tag-message = Message
tag-message-description = Optional; with a message the tag is annotated.
tag-push = Push to { $remote }

## git-flow

toolbar-git-flow = Git Flow
flow-init-title = Set up git-flow
flow-settings-title = git-flow settings
flow-init-ok = Save
flow-main-branch = Main branch
flow-develop-branch = Develop branch
flow-feature-prefix = Feature prefix
flow-release-prefix = Release prefix
flow-hotfix-prefix = Hotfix prefix
flow-tag-prefix = Version tag prefix
flow-start-feature = Start feature…
flow-start-release = Start release…
flow-start-hotfix = Start hotfix…
flow-start-feature-title = Start feature
flow-start-release-title = Start release
flow-start-hotfix-title = Start hotfix
flow-feature-name = Name
flow-version = Version
flow-start-description = Creates { $branch } from { $base }.
flow-start-ok = Start
flow-finish-title = Finish { $branch }
flow-finish-description = Merges { $branch } into { $develop }.
flow-finish-tagged-description = Merges { $branch } into { $main }, tags it as { $tag } and merges it into { $develop }.
flow-tag-message = Tag message
flow-keep-branch = Keep the branch
flow-finish-ok = Finish

## Git LFS

changes-menu-lfs = Git LFS
changes-lfs-file = Track this file
changes-lfs-extension = Track all { $pattern } files
changes-lfs-lock = Lock this file
changes-lfs-unlock = Unlock this file
changes-lfs-unlock-force = Force unlock (another user's lock)
lfs-fetch = Git LFS: Fetch
lfs-pull = Git LFS: Pull
lfs-push = Git LFS: Push
lfs-prune = Git LFS: Prune old objects
lfs-install = Git LFS: Install in this repository

## Local Changes view

changes-view-tree = Show as a folder tree
changes-view-list = Show as a list
commit-recent-messages = Recent commit messages

## Comparing

menu-commit-compare-head = Compare with HEAD
menu-commit-compare-worktree = Compare with local changes
compare-head-title = { $commit } → HEAD
compare-worktree-title = { $commit } → working tree
compare-same = No differences.
menu-commit-compare-selected = Compare with { $commit }
compare-commits-title = { $commit } → { $other }
preferences-diff = Code and diffs
preferences-syntax-highlight = Syntax highlighting
preferences-code-font-size = Code font size
time-am = AM
time-pm = PM
date-today = Today { $time }
date-yesterday = Yesterday { $time }
date-day-month = { $month ->
    [1] Jan
    [2] Feb
    [3] Mar
    [4] Apr
    [5] May
    [6] Jun
    [7] Jul
    [8] Aug
    [9] Sep
    [10] Oct
    [11] Nov
   *[12] Dec
} { $day }
preferences-date-format = Date and time
changes-menu-stash = Stash
menu-remote-edit = Edit…
remote-edit-title = Edit remote
remote-edit-ok = Save

# The commit menu: the refs on the commit and the interactive rebase quick actions.
menu-commit-interactive-rebase-submenu = Interactive rebase
menu-commit-quick-reword = Reword…
menu-commit-quick-edit = Edit
menu-commit-quick-squash = Squash into parent
menu-commit-quick-fixup = Fixup into parent
menu-commit-quick-drop = Drop…
rebase-quick-not-on-branch = This commit is not on the current branch's first-parent line, so it cannot be rebased here.
rebase-drop-title = Drop commit
rebase-drop-description = Remove { $commit } “{ $subject }” from the current branch? Its changes are lost.
rebase-drop-ok = Drop
state-hint-conflicts = Resolve the conflicts in Local Changes, stage them, then Continue.
state-hint-rebase-stopped = Stopped at { $commit }. Change what you need, amend the commit, then Continue.
rebase-squash-title = Squash into parent
rebase-squash-ok = Squash

## Start page

start-title = Start
start-open-folder = Open a folder… (Ctrl+O)
start-open-folder-macos = Open a folder… (⌘O)
start-no-repositories = No repositories yet. Open one, or add source folders in Preferences.
start-recent = Recent
start-open = Open
start-menu-forget = Remove from Recent
# The row that stands for the repositories whose folder is gone.
start-missing = { $count ->
    [one] { $count } repository was not found
   *[other] { $count } repositories were not found
}
start-missing-show = Show
start-missing-hide = Hide
start-missing-forget = Remove from the list
start-missing-forgotten = { $count ->
    [one] { $count } repository removed from the list
   *[other] { $count } repositories removed from the list
}
start-menu-rescan = Rescan repositories
start-tab-summary = Summary
start-tab-statistics = Statistics
start-branch = Branch
start-uncommitted = Uncommitted files
start-commits = Commits
start-first-commit = Initial commit
start-last-commit = Last commit
start-remotes = Remotes
start-none = None
start-branches = Branches
start-tags = Tags
start-recent-commits = Latest commits
start-commit-by = { $author }, { $age }
start-range-all = All time
start-range-year = Last year
start-range-half-year = Last 6 months
start-range-month = Last 30 days
start-no-commits = No commits in this period.
start-commits-per-month = Commits per month
start-all-contributors = All contributors
start-top-contributors = Top contributors
start-others = Others
start-author-commits = { $count ->
    [one] { $count } commit
   *[other] { $count } commits
}
age-just-now = just now
age-minutes = { $count ->
    [one] { $count } minute ago
   *[other] { $count } minutes ago
}
age-hours = { $count ->
    [one] { $count } hour ago
   *[other] { $count } hours ago
}
age-days = { $count ->
    [one] { $count } day ago
   *[other] { $count } days ago
}
age-months = { $count ->
    [one] { $count } month ago
   *[other] { $count } months ago
}
age-years = { $count ->
    [one] { $count } year ago
   *[other] { $count } years ago
}

## Feedback for actions without a visible result

copied-to-clipboard = Copied to the clipboard
start-rescan-done = { $count ->
    [one] Found { $count } repository in the source folders
   *[other] Found { $count } repositories in the source folders
}
start-rescan-no-folders = No source folders to look in. Add them in Preferences > General.
op-done-fetch = Fetch finished
op-done-pull = Pull finished
op-done-push = Push finished
op-done-push-tag = Tag pushed: { $name } → { $remote }
op-done-submodule-update = Submodules updated
op-done-submodule-sync = Submodule URLs synced
op-done-lfs-install = Git LFS set up for this repository
op-done-lfs-fetch = LFS objects downloaded
op-done-lfs-pull = LFS files downloaded and checked out
op-done-lfs-push = LFS objects uploaded
op-done-lfs-prune = Old LFS objects removed
op-done-lfs-lock = Locked: { $path }
op-done-lfs-unlock = Unlocked: { $path }
launch-failed = Cannot start { $program }

## View menu toggles, the header's sidebar button and Open in menu, bisect, SSH keys

menu-hide-sidebar = Hide sidebar
menu-hide-details = Hide commit details
menu-show-head = Show HEAD
menu-hide-tags = Hide tags
menu-hide-stashes = Hide stashes in commit list
menu-lost-commits = Show lost commits (reflog)
menu-first-parent = Collapse all merges (first parent)
menu-active-branch = Filter by active branch
menu-bar-new-tag = New tag…
menu-flow-finish = Finish current branch…
menu-flow-setup = git-flow settings…
menu-bisect = Bisect
menu-bisect-start = Start bisect
menu-bisect-good = Mark checked-out commit as good
menu-bisect-bad = Mark checked-out commit as bad
menu-bisect-skip = Skip checked-out commit
menu-bisect-reset = Stop bisect
menu-statistics = Repository statistics
menu-ssh-keys = Configure SSH keys…
menu-accounts = Accounts…
menu-commit-copy-info = Copy commit info
header-show-sidebar = Show sidebar
header-hide-sidebar = Hide sidebar
header-open-in = Open in
header-open-in-tooltip = Open the repository in File Explorer, a terminal or an editor
header-open-in-tooltip-macos = Open the repository in Finder, a terminal or an editor
header-open-in-tooltip-linux = Open the repository in the file manager, a terminal or an editor
header-open-terminal = Terminal
flow-finish-none = The checked-out branch is not a git-flow feature, release or hotfix branch.
bisect-not-running = No bisect is running. Start one from Repository > Bisect.
bisect-started = Bisect started. Mark a good and a bad commit.
bisect-waiting = Marked. Now mark a commit of the other kind.
bisect-testing = { $revisions ->
    [one] One commit left to check
   *[other] { $revisions } commits left to check
}; the next one is checked out. { $steps ->
    [0] This is the last step.
    [one] About one more step.
   *[other] About { $steps } more steps.
}
bisect-found-title = First bad commit found
bisect-found = { $commit } { $subject }
bisect-stopped = Bisect stopped; back where it started.
bisect-band = Bisecting: test the checked-out commit, then mark it.
bisect-good = Good
bisect-bad = Bad
bisect-skip = Skip
bisect-reset = Stop
bisect-mark-good = Bisect: mark as good
bisect-mark-bad = Bisect: mark as bad
bisect-run = Run a command…
bisect-run-title = Run a command for each step
bisect-run-hint = Its exit code marks the checked-out commit: 0 good, 125 skip, 1 to 127 bad.
bisect-run-ok = Run
bisect-running = Bisecting: running the command on each step…
bisect-run-cancel = Cancel
bisect-run-cancelled = The command was stopped; the bisect is still on.
ssh-title = SSH keys
ssh-hint = Git signs in with the keys of the place a repository is in: Windows or a WSL distribution.
ssh-hint-macos = Git signs in with the keys in ~/.ssh.
ssh-hint-linux = Git signs in with the keys in ~/.ssh.
ssh-place-windows = Windows
ssh-place-windows-macos = macOS
ssh-place-windows-linux = Linux
ssh-comment-placeholder = Comment, usually your email address
ssh-new-key = New key
ssh-generate = Generate key
ssh-generated = Created { $file }. Add it to your hosting service's SSH settings.
ssh-generate-failed = Could not create the key
ssh-list-failed = Could not read the keys: { $error }
ssh-no-keys = No SSH keys here yet.
ssh-no-comment = No comment
ssh-copy = Copy
ssh-add-hint = Add the public key to your account:
ssh-open-github = GitHub SSH settings
menu-remote-auto-fetch = Fetch automatically
start-menu-rename = Rename…
start-menu-folder-name = Use the folder's name
start-menu-color = Color
start-menu-no-color = No color
start-menu-group = Move to group
start-menu-new-group = New group…
start-menu-no-group = No group
start-new-group-title = New group
start-new-group-description = The Start page lists the group's repositories under its name.
start-new-group-ok = Move
start-rename-title = Rename repository
start-rename-description = Only the Start page shows this name; the folder keeps its own.
start-rename-ok = Rename
label-red = Red
label-orange = Orange
label-yellow = Yellow
label-green = Green
label-blue = Blue
label-purple = Purple
menu-next-pane = Next pane

## Repository > Measure performance
menu-measure-performance = Measure performance…
perf-title = Measure performance
perf-hint = How fast Tenon reads this repository, measured the way the window reads it.
perf-start = Start
perf-again = Measure again
perf-running = Measuring { $step }…
perf-live-option = Also time a live update (writes a small file into the repository and removes it)
perf-intro = Times the status, branches, history and a diff a few times each, then looks at how big the repository is. Takes a few seconds.
perf-step-status = Status
perf-step-refs = Branches and tags
perf-step-log = History
perf-step-diff = Diff
perf-step-live = Live update
perf-ms = { $n } ms
perf-median = Median
perf-slowest = Slowest
perf-skipped = Skipped
perf-live-timeout = The change did not come back within 3 seconds. The repository may not be watched, or it ignores the test file.
perf-rating-fast = Fast
perf-rating-fine = Fine
perf-rating-slow = Slow
perf-timings = Timings
perf-repository = Repository
perf-tips = Suggestions
perf-no-tips = Nothing to improve: this repository is in good shape.
perf-apply = Apply
perf-copy-command = Copy command
perf-applied = Applied: { $title }
perf-tip-applied = Applied
perf-apply-failed = Could not apply the suggestion
perf-copy = Copy results
perf-fact-tracked = Tracked files
perf-fact-changed = Changed files
perf-fact-untracked = Untracked files
perf-fact-commits = Commits on HEAD
perf-fact-loose = Loose objects
perf-fact-packed = Packed objects
perf-fact-objects = { $count } ({ $size })
perf-fact-packs = { $packs ->
        [one] { $count } in 1 pack ({ $size })
       *[other] { $count } in { $packs } packs ({ $size })
    }
perf-fact-watched = Watched folders
perf-fact-watched-of = { $watched } of { $limit }
perf-fact-watched-recursive = The whole folder, with one watch
perf-fact-system = Read on
perf-summary-title = Tenon { $version } performance check
perf-summary-path = Repository: { $path }
perf-summary-timing = median { $median }, slowest { $slowest }
perf-summary-failed = failed: { $reason }
perf-tip-pack-title = Pack the object store
perf-tip-pack-body = { $packs ->
        [0] { $loose } objects are stored one file each. git gc packs them, which makes reading history and diffs faster.
        [one] { $loose } objects are stored one file each, next to 1 pack. git gc packs them together, which makes reading history and diffs faster.
       *[other] { $loose } objects are stored one file each, and the rest is spread over { $packs } packs. git gc packs them together, which makes reading history and diffs faster.
    }
perf-tip-untracked-cache-title = Turn on the untracked cache
perf-tip-untracked-cache-body = git remembers which folders have no new files, so the status does not have to look through all of them every time.
perf-tip-many-files-title = Use git's settings for many files
perf-tip-many-files-body = feature.manyFiles switches on the index format and caches git recommends for repositories this large.
perf-tip-fsmonitor-title = Turn on git's file system monitor
perf-tip-fsmonitor-body = On Windows, git can ask the system which files changed instead of checking every one, which makes the status much faster in large repositories.
perf-tip-fsmonitor-body-macos = On macOS, git can ask the system which files changed instead of checking every one, which makes the status much faster in large repositories.
perf-tip-untracked-title = Many untracked files
perf-tip-untracked-body = { $count } files are untracked, and every status lists them. Add build output and dependencies to .gitignore.
perf-tip-watch-limit-title = Close to the file watch limit
perf-tip-watch-limit-body = { $watched } of the { $limit } folders the system lets Tenon watch are in use. Past the limit, changes in some folders are missed. Raising it needs administrator rights.

## Checkpoints and the Worktrees overview

checkpoint = Checkpoint
checkpoint-tooltip = Save the files as they are now, to see later what changed since
checkpoint-tooltip-saved = Checkpoint saved { $age }
checkpoint-tooltip-changed = { $count ->
    [one] Checkpoint saved { $age }. 1 file changed since.
   *[other] Checkpoint saved { $age }. { $count } files changed since.
}
checkpoint-show = Changes since the checkpoint
checkpoint-set = Set a checkpoint here
checkpoint-move = Move the checkpoint here
checkpoint-clear = Clear the checkpoint
menu-checkpoint-set = Set a checkpoint here
checkpoint-saved = Checkpoint saved. Changes from now on show under “Changes since the checkpoint”.
checkpoint-cleared = Checkpoint cleared.
checkpoint-changes-title = Changes since the checkpoint
checkpoint-same = Nothing changed since the checkpoint.
menu-worktrees-overview = Worktrees overview
worktrees-title = Worktrees
worktrees-hint = Every worktree of this repository, kept up to date while work goes on in them.
worktrees-current = this tab
worktrees-clean = no changes
worktrees-changes = { $count ->
    [one] 1 changed file
   *[other] { $count } changed files
}
worktrees-open = Switch

## Requests from the command line

cli-usage =
    Usage:
      tenon [REPO] [--commit REVISION | --diff FROM[..TO]]
      tenon tabs [--json]
      tenon group add NAME REPO... [--color COLOR] [--json]
      tenon group remove REPO... [--json]
      tenon group rename NAME NEW_NAME [--json]
      tenon group color NAME COLOR|none [--json]
      tenon group collapse|expand NAME [--json]
      tenon close REPO... [--json]
    Colors: red, orange, yellow, green, blue, purple
cli-no-folder = There is no folder “{ $path }”.
cli-no-settings = Tenon found no folder for its settings.
cli-no-answer = The open Tenon did not answer. It may be an older version: update it, or close it and try again.
cli-unknown-group = There is no group named “{ $name }”.
cli-unknown-repo = “{ $path }” is not open in Tenon.
requested-unknown-revision = There is no commit named “{ $revision }” in this repository.
worktree-band = Linked worktree · main repository: { $repo }
worktree-band-open-main = Switch to the main repository
worktree-band-all = All worktrees

## First start

welcome-first-title = Welcome to Tenon
welcome-first-lead = A git client that keeps up: every change shows up the moment it is made.
welcome-first-open = Open a repository
welcome-first-open-hint = A folder on this computer that already is one.
welcome-first-clone = Clone a repository
welcome-first-clone-hint = Download one from GitHub, GitLab or any git server.
welcome-first-wsl = Open a repository in WSL
welcome-first-wsl-hint = Tenon reads it from inside Linux, as fast as one on Windows.
welcome-first-skip = Skip for now
welcome-step = Step { $step } of { $count }
welcome-identity-title = Who makes the commits?
welcome-identity-lead = Git writes a name and an email into every commit. Tenon saves them in your global git config.
welcome-identity-name = Name
welcome-identity-name-placeholder = Your name
welcome-identity-email = Email
welcome-identity-email-placeholder = you@example.com
welcome-identity-later = You can change them in Preferences at any time.
welcome-identity-preview = How your commits will look
welcome-identity-subject = Your first commit
welcome-identity-now = just now
welcome-continue = Continue
welcome-back = Back
start-empty-title = Open your first repository
start-empty-lead = Tenon keeps it up to date while you work. No refresh needed.
start-empty-clone = Clone
start-empty-clone-hint = Download a repository from a git server.
start-empty-create = Create
start-empty-create-hint = Start a new repository in a folder.
start-empty-add = Add an existing one
start-empty-add-hint = Open a folder that already is a repository.
start-empty-drop = Or drop a folder onto the window.

## Merge dialog

merge-title = Merge into '{ $head }'
merge-hint = Brings a branch, tag or commit into the current branch.
merge-ok = Merge
merge-what = What to merge
merge-pick = Choose a branch, tag or commit
merge-search = Search
merge-mode = How
merge-mode-fast-forward = Fast-forward
merge-mode-fast-forward-description = Moves the branch forward when it has no commits of its own, and makes a merge commit otherwise.
merge-mode-merge-commit = Merge commit
merge-mode-merge-commit-description = Always makes a merge commit, even when the branch could move forward.
merge-mode-ff-only = Fast-forward only
merge-mode-ff-only-description = Only moves the branch forward, and stops when both sides have new commits.
merge-mode-ff-only-impossible = Both sides have commits of their own, so this cannot fast-forward.
merge-mode-squash = Squash
merge-mode-squash-description = Brings all the changes in as one commit that does not link to the merged branch.
merge-message = Commit message
merge-message-squash = Left empty, git lists the squashed commits
merge-commit-now = Commit now
merge-log = Add the merged commits' summaries (--log)
merge-preview-loading = Checking what the merge would do…
merge-preview-failed = Could not check what the merge would do.
merge-preview-up-to-date = Already up to date: there is nothing to merge.
merge-preview-unrelated = The two histories share no commit, so they cannot be merged.
merge-preview-fast-forward = Fast-forward · { $commits ->
    [one] { $commits } commit
   *[other] { $commits } commits
} · { $files ->
    [one] { $files } file
   *[other] { $files } files
}
merge-preview-clean = Merges cleanly · { $commits ->
    [one] { $commits } commit
   *[other] { $commits } commits
} · { $files ->
    [one] { $files } file
   *[other] { $files } files
}
merge-preview-conflicting = Has conflicts · { $commits ->
    [one] { $commits } commit
   *[other] { $commits } commits
} · { $files ->
    [one] { $files } file
   *[other] { $files } files
}
merge-preview-counts = { $commits ->
    [one] { $commits } commit
   *[other] { $commits } commits
} · { $files ->
    [one] { $files } file
   *[other] { $files } files
}
merge-preview-conflict-files = { $count ->
    [one] This file will conflict
   *[other] These { $count } files will conflict
}

## Status bar

status-never-fetched = Never fetched
status-to-push = { $count } to push
status-to-pull = { $count } to pull
status-changes = { $count ->
    [one] { $count } uncommitted change
   *[other] { $count } uncommitted changes
}

# History: search filter chips
history-filter-author = Author
history-filter-author-value = Author: { $value }
history-filter-author-more = Author: { $value } +{ $count }
history-filter-branch = Branch
history-filter-branch-value = Branch: { $value }
history-filter-time = Time
history-filter-time-value = Time: { $value }
history-filter-type = File type
history-filter-type-value = File type: { $value }
history-filter-path = Path
history-filter-path-value = Path: { $value }
history-filter-match-message = Match: message
history-filter-match-diff = Match: diff
history-filter-clear = Remove this filter
history-author-placeholder = Find an author
history-author-none = No authors found
# The strip of top authors over the commit list. $count in -more is already formatted
# with digit grouping; $count in -chip is a plain number.
history-authors-loading = Counting authors…
history-authors-more = +{ $count } more…
history-authors-more-tooltip = All authors, with a search
history-author-chip = { $name }, { $count ->
    [one] { $count } commit
   *[other] { $count } commits
}
history-author-chip-tooltip = { $name } <{ $email }>
history-authors-hide = Hide top authors
history-authors-show = Top authors over the commit list
# Put between groups of three digits in large counts (18,539).
number-group-separator = ,
history-branch-all = All branches
history-time-any = Any time
history-time-week = Last 7 days
history-time-month = Last 30 days
history-time-quarter = Last 90 days
history-time-year = Last year
history-type-placeholder = Type an extension and press Enter
history-path-placeholder = Folder or file, such as src/ui
history-path-hint = Press Enter to apply. Follows renames for a file.
history-match-message = Message, author or SHA
history-match-diff = Changes in the diff
history-match-diff-hint = Finds commits that added or removed the text. Slower on large histories.
history-result = { $count ->
    [one] { $shown } commit · { $ms } ms
   *[other] { $shown } commits · { $ms } ms
}
history-result-more = { $shown }+ commits · { $ms } ms
history-order-date = Newest first
history-order-topological = Branches together
# History's commit list while the log is read in the background. $loaded, $total,
# $matches, $walked and $shown are numbers already written with thousands separators;
# $count is the plain number, for plurals.
history-walk-title = Reading history
history-walk-title-search = Searching history
history-walk-newest = The newest { $loaded } of { $total } commits are in
history-walk-newest-uncounted = The newest { $loaded } commits are in
history-walk-matches = { $count ->
    [one] One match found · { $walked } of { $total } commits searched
   *[other] { $matches } matches found · { $walked } of { $total } commits searched
}
history-walk-matches-uncounted = { $count ->
    [one] One match found · { $walked } commits searched
   *[other] { $matches } matches found · { $walked } commits searched
}
history-walk-percent = { $percent }%
history-walk-view-tasks = View tasks
history-footer-walking = { $count ->
    [one] One commit loaded · still walking…
   *[other] { $shown } commits loaded · still walking…
}
history-footer-searching = { $count ->
    [one] One match so far · still searching…
   *[other] { $shown } matches so far · still searching…
}
history-footer-done = { $count ->
    [one] One commit
   *[other] { $shown } commits
}
history-footer-matches = { $count ->
    [one] One matching commit
   *[other] { $shown } matching commits
}

# A commit's hover card in History
card-when = { $date } { $offset } · { $age }

## Start page rows
start-chip-changes = { $count ->
    [one] { $count } change
   *[other] { $count } changes
}
start-chip-in-sync = In sync
start-chip-in-tab = In a tab

## Command palette: sections and prefixes
palette-actions = Actions
palette-go-to = Go to
palette-commits = Commits
palette-authors = Authors
palette-files = Changed files
palette-branch-current = Current
palette-commit-detail = { $id } · { $author }
palette-author-detail =
    { $count ->
        [one] { $email } · { $count } commit
       *[other] { $email } · { $count } commits
    }
palette-hint-prefixes = > commands · b: branches · t: tags · # commits · @ authors · / files
# A command of a submenu, such as "Bisect: Stop bisect".
palette-submenu-command = { $menu }: { $command }
# Beside a menu command that is switched on.
palette-toggle-on = On
# A path typed or pasted into the palette.
palette-open-path = Open this folder

## Help > Keyboard shortcuts
shortcuts-title = Keyboard shortcuts
shortcuts-general = Everywhere
shortcuts-files = File lists in Local Changes
shortcuts-commit = Commit box
shortcuts-diff = Diff in Local Changes
shortcuts-history = History
shortcuts-start = Start page
shortcuts-commit-run = Commit
shortcuts-commit-write = Write the message with AI
shortcuts-stage-files = Stage or unstage the selected files
shortcuts-discard-files = Discard the selected unstaged files
shortcuts-stage-lines = Stage or unstage the selected lines
shortcuts-stage-hunk = Stage or unstage the hunk
shortcuts-discard-lines = Discard the selected lines
shortcuts-discard-hunk = Discard the hunk
shortcuts-history-search = Search commits
shortcuts-start-open = Open the selected repository
shortcuts-start-rename = Rename it
shortcuts-start-remove = Remove it from the list

# The References view
references-view = References
references-filter-placeholder = Filter references
references-col-name = Name
references-col-tracking = Tracking
references-col-branch = Branch
references-col-message = Last commit
references-col-stash-message = Message
references-col-author = Author
references-col-time = Date
references-col-sha = SHA
references-upstream-gone = gone
references-empty = Nothing here yet.
references-no-match = Nothing matches the filter.
references-delete-merged = Delete merged branches ({ $count })
references-delete-merged-title = Delete merged branches
references-delete-merged-description =
    { $count ->
        [one] Delete this branch? It is already merged into the checked-out branch.
       *[other] Delete these { $count } branches? They are already merged into the checked-out branch.
    }
references-delete-merged-list = Branches
references-delete-merged-ok = Delete
references-deleted-merged =
    { $count ->
        [one] { $count } branch deleted
       *[other] { $count } branches deleted
    }
references-prune = Prune stale worktrees ({ $count })
references-prune-title = Prune stale worktrees
references-prune-description =
    { $count ->
        [one] Forget this worktree? Its folder is gone; nothing on disk is touched.
       *[other] Forget these { $count } worktrees? Their folders are gone; nothing on disk is touched.
    }
references-prune-list = Worktrees
references-prune-ok = Prune

start-nav-all = All repositories
start-nav-groups = Groups
start-nav-folders = Source folders
start-nav-new = New
start-nav-clone = Clone…
start-nav-open = Open a folder…
start-nav-init = New repository…
start-sort-recent = Most recently opened
start-sort-name = Name
start-filter-placeholder = Filter repositories
start-rescan = Rescan
start-back = Repositories
start-show-details = Overview and statistics
start-open-named = Open { $name }
start-no-matches = No repository matches the filter.

## The rail at the left of a repository
rail-label = Views
rail-changes = Changes
rail-changes-tooltip = Local Changes (Ctrl+1)
rail-changes-tooltip-macos = Local Changes (⌘1)
rail-history = History
rail-history-tooltip = All Commits (Ctrl+2)
rail-history-tooltip-macos = All Commits (⌘2)
rail-references = Refs
rail-references-tooltip = References (Ctrl+3)
rail-references-tooltip-macos = References (⌘3)
rail-worktrees = Worktrees
rail-worktrees-tooltip = Worktrees overview
rail-terminal = Terminal

## The toolbar's branch picker and sync buttons
header-branch-tooltip = Switch branch or create one
## The toolbar's branch picker
branch-picker-placeholder = Find or create a branch…
branch-picker-recent = Recent
branch-picker-all = All branches
branch-picker-local = Branches
branch-picker-remote = Remote branches
branch-picker-new = New branch
branch-picker-create = Create “{ $name }”
# After it: where the new branch starts.
branch-picker-from = from { $start }
branch-picker-empty = No branch matches, and this is not a valid name for a new one.
branch-picker-hidden = { $count ->
    [one] { $count } more branch; type to find it
   *[other] { $count } more branches; type to find them
}
header-fetch-tooltip = Fetch the remotes' new commits
header-add-remote-tooltip = This repository has no remote yet. Add one to pull and push.
header-pull-tooltip = { $count ->
        [0] Pull into the current branch
        [one] Pull 1 commit into the current branch
       *[other] Pull { $count } commits into the current branch
    }
header-force-push-tooltip = { $count ->
        [one] You rewrote this branch's history. Replaces 1 old commit on { $upstream }.
       *[other] You rewrote this branch's history. Replaces { $count } old commits on { $upstream }.
    }
header-push-tooltip = { $count ->
        [0] Push branches
        [one] Push 1 commit, or more branches
       *[other] Push { $count } commits, or more branches
    }

## Pinned tabs and tabs that could not open
tab-menu-pin = Pin tab
tab-menu-unpin = Unpin tab
tab-menu-compact = Compact tab
tab-menu-expand = Show tab title
tab-menu-close-unopened = Close tabs that could not open

## Language model providers and their failures
ai-provider-anthropic = Claude API
ai-provider-openai-compatible = OpenAI-compatible server
ai-provider-claude-code = Claude Code
ai-provider-codex = Codex
ai-provider-gemini-cli = Gemini CLI
error-ai-no-key = No API key is set for { $provider }.
error-ai-keychain = The system keychain cannot be used to read or store the API key.
error-ai-auth-rejected = { $provider } did not accept the API key.
error-ai-forbidden = { $provider } refused the request: { $message }
error-ai-rate-limited-for = { $provider } is limiting requests. Try again in { $seconds } s.
error-ai-rate-limited = { $provider } is limiting requests. Try again in a moment.
error-ai-quota = The { $provider } account is out of credit or reached its spending limit.
error-ai-model-not-found = { $provider } does not offer the model { $model }.
error-ai-context-too-large = The changes are too large for the model. Lower the context budget or commit fewer files at once.
error-ai-overloaded = { $provider } is overloaded. Try again in a moment.
error-ai-server-error = { $provider } failed with a server error ({ $status }).
error-ai-request-rejected = { $provider } rejected the request ({ $status }): { $message }
error-ai-unreachable = Cannot reach { $host }. If it is a local server, check that it is running.
error-ai-tls = The secure connection to { $host } failed.
error-ai-timed-out = { $provider } stopped answering.
error-ai-refused = The model declined to answer.
error-ai-invalid-response = The answer from { $provider } could not be read.
error-ai-empty-response = The model answered with no text.
error-ai-cli-missing = { $program } was not found.
error-ai-cli-not-signed-in = { $program } is not signed in. Sign in to it in a terminal, then try again.
error-ai-cli-failed-code = { $program } failed (exit code { $code }): { $message }
error-ai-cli-failed = { $program } failed: { $message }

## AI commit messages: the footer and "What was sent"
ai-footer-model = { $provider }: { $model }
ai-footer-seconds = { $seconds } s
ai-cost = ~${ $cost }
ai-footer-left-out = { $count ->
        [one] 1 file left out
       *[other] { $count } files left out
    }
ai-footer-masked = { $count ->
        [one] 1 value masked
       *[other] { $count } values masked
    }
ai-left-out-never-send-built-in = Content not sent: matches { $pattern } in the built-in never-send list
ai-left-out-never-send-user = Content not sent: matches your never-send pattern { $pattern }
ai-left-out-binary = Binary file: diff not sent
ai-left-out-lockfile = Lockfile: diff not sent
ai-left-out-generated = Generated or minified file: diff not sent
ai-left-out-truncated = Too large: only the first { $lines } lines of its diff sent
ai-left-out-over-budget = Did not fit the size limit: only its name and line counts sent
ai-masked-in-file = { $path }, line { $line }
ai-masked-in-file-removed = { $path }, removed line { $line }
ai-masked-in-amended = Message of the amended commit, line { $line }
ai-masked-in-recent = Recent commit message { $number }, line { $line }
ai-secret-private-key = Private key
ai-secret-token = Token in a known format
ai-secret-assignment = Password or secret value
ai-secret-high-entropy = Random-looking value
ai-sent-system = System prompt
ai-sent-user = Request
ai-sent-assistant = Earlier answer

## AI commit messages: the commit box
ai-button = AI commit message
ai-button-tooltip = AI commit message ({ $shortcut })
ai-write = Write
ai-more = More ways to write
ai-esc-stops = Esc stops
ai-chip-options = Other options
ai-chip-rewrite = Rewrite in this repository's style
ai-shortcut = Ctrl+Shift+M
ai-shortcut-macos = ⌘⇧M
ai-stop = Stop
ai-stop-tooltip = Stop writing ({ $shortcut })
ai-menu-candidates = Three options
ai-menu-shorter = Shorter
ai-menu-more-detail = More detail
ai-menu-rephrase = Rephrase mine
ai-menu-sent = What was sent
ai-menu-settings = AI settings…
ai-writing = Writing the message with { $provider }…
ai-writing-candidates = Writing three options with { $provider }…
ai-stopped = Stopped before the message was finished.
ai-undo = Undo
ai-undo-tooltip = Put back what the box held before
ai-footer-tooltip = Show what was sent
ai-candidates-title = Pick a message
ai-candidates-close = Close the options
ai-failed-title = Could not write the commit message
ai-nothing-staged-title = Nothing is staged
ai-nothing-staged = Stage the changes the message should describe, then try again.
ai-limit-title = Monthly AI limit
ai-limit-warning = This month's estimated cost is { $spent } of your { $limit } limit.
commit-disabled-ai-running = Wait until the message is written, or stop it.
ai-blocked-setup-title = Set up AI commit messages
ai-blocked-disabled = AI commit messages are off. Turn them on in Preferences > AI.
ai-blocked-no-provider = Pick where messages are written in Preferences > AI.
ai-blocked-no-model = Pick one of the server's models in Preferences > AI.
ai-blocked-repo-title = AI is off for this repository
ai-blocked-repo-off = It was turned off for this repository in Preferences > AI.
ai-blocked-remote = Its remote { $url } matches the rule { $pattern } in Preferences > AI.

## AI commit messages: consent and "What was sent"
ai-consent-title = Send your changes to { $provider }?
ai-destination-claude-api = They go to Anthropic's Claude API, with your API key.
ai-destination-cli = They go to { $program } on this computer, which sends them to its service with your sign-in.
ai-destination-local = They go to the server at { $host } on this computer.
ai-destination-server = They go to the server at { $host }.
ai-consent-what = To write a commit message, Tenon sends:
ai-consent-diff = The staged changes, with values that look like secrets masked
ai-consent-files = The names of the staged files, including those whose content is left out
ai-consent-history = The branch name and the repository's recent commit messages
ai-consent-instructions = Your instructions, and the repository's instruction files if you allow them
ai-consent-never = Untracked and unstaged files are never sent. After each message, its footer shows exactly what was sent. Tenon asks once per provider.
ai-consent-allow = Allow and continue
ai-sent-title = What was sent
ai-sent-fact-model = { $provider } ({ $model })
ai-sent-fact-tokens = ~{ $tokens } tokens
ai-sent-fact-characters = { $count ->
        [one] { $count } character
       *[other] { $count } characters
    }
ai-sent-staged = { $count ->
        [one] Only staged changes were sent ({ $count } file).
       *[other] Only staged changes were sent ({ $count } files).
    }
ai-sent-staged-why = Untracked and unstaged files are never sent.
ai-sent-none-left-out = No file was left out.
ai-sent-left-out = { $count ->
        [one] { $count } file was left out or reduced: { $kinds }.
       *[other] { $count } files were left out or reduced: { $kinds }.
    }
ai-sent-left-out-why = Their diffs are not in the request, or only in part.
ai-sent-no-secrets = No value looked like a secret.
ai-sent-no-secrets-why = Masking is always on.
ai-sent-masked = { $count ->
        [one] { $count } value was masked before sending.
       *[other] { $count } values were masked before sending.
    }
ai-sent-masked-why = Each is replaced with [masked: …] in the request; the real values never left your machine.
ai-sent-show = Show
ai-sent-kind-never-send = never-send rule
ai-sent-kind-binary = binary
ai-sent-kind-lockfile = lockfile
ai-sent-kind-generated = generated
ai-sent-kind-truncated = cut to fit
ai-sent-kind-over-budget = over the size limit
ai-sent-request = The request, in the order it was sent
ai-sent-section-style = Repository style
ai-sent-section-recent = Recent messages
ai-sent-section-repo-instructions = Repository instructions
ai-sent-section-user-instructions = Your instructions
ai-sent-section-diff = Staged diff
ai-sent-section-task = Task
ai-sent-section-follow-up = Follow-up
ai-sent-section-left-out = Left out
ai-sent-section-masked = Masked
ai-sent-section-tokens = ~{ $tokens } tokens
ai-sent-section-not-sent = not in the request
ai-sent-copy-section = Copy this section
ai-sent-copied = Copied
ai-sent-copied-characters = { $count ->
        [one] { $count } character copied to the clipboard
       *[other] { $count } characters copied to the clipboard
    }
ai-sent-diff-cut = The diff was cut to fit.
ai-sent-diff-cut-why = ~{ $used } of { $limit } tokens used; what did not fit is cut, or listed under Left out.
ai-sent-file-cut = Truncated
ai-sent-lines-shown = Showing the first { $shown } of { $total } lines. Copy the section to get all of it.
ai-sent-no-diff-text = No diff text was sent, only the file names and line counts.
ai-sent-copy = Copy the request

## Preferences > AI
preferences-tab-ai = AI
preferences-ai-enabled = Write commit messages with AI
preferences-ai-enabled-description = Nothing is sent until you pick a provider and agree to send your changes there.
preferences-ai-show-button = AI button in the commit box
preferences-ai-show-button-description = Ctrl+Shift+M writes a message either way.
preferences-ai-show-button-description-macos = ⌘⇧M writes a message either way.
preferences-ai-provider = Provider
preferences-ai-detecting = Looking for Claude Code, Codex and Gemini CLI on this computer…
preferences-ai-cli-found = Found: { $path }
preferences-ai-cli-found-version = Found: { $path }, version { $version }
preferences-ai-cli-missing = Not found on this computer any more
preferences-ai-cli-not-found = Not found on this computer: { $names }
preferences-ai-claude-api = Claude API key
preferences-ai-claude-api-detail = Your own key from the Claude Console, billed per request
preferences-ai-openai = OpenAI-compatible or local server
preferences-ai-openai-detail = OpenAI, OpenRouter, or a server on this computer such as Ollama, LM Studio or llama.cpp
preferences-ai-cli-sign-in = Your own sign-in
preferences-ai-cli-sign-in-description = Tenon runs { $program } as you installed and signed in to it, and never reads its credentials. It runs in an empty folder, without tools, and only sees what Tenon sends.
preferences-ai-model = Model
preferences-ai-model-cli = Leave empty for { $model }. Passed to { $program } as its model.
preferences-ai-model-api = Leave empty for { $model }, about { $cost } per message.
preferences-ai-model-default = Leave empty for { $model }.
preferences-ai-model-openai = Load the models the server offers, then pick one.
preferences-ai-models-loaded = { $count ->
        [one] The server offers 1 model.
       *[other] The server offers { $count } models.
    }
preferences-ai-load-models = Load models
preferences-ai-pick-model = Pick a model
preferences-ai-models-first = Load the server's models first
preferences-ai-models-none = The server lists no models
preferences-ai-server = Server
preferences-ai-server-description = Its address, ending in /v1.
preferences-ai-presets = Presets
preferences-ai-key = API key
preferences-ai-key-optional = API key (optional)
preferences-ai-key-placeholder = Paste a key
preferences-ai-key-save = Save key
preferences-ai-key-remove = Remove key
preferences-ai-key-checking = Checking the system keychain…
preferences-ai-key-missing = No key is stored. It is kept in the system keychain, never in Tenon's settings.
preferences-ai-key-stored = A key is stored in the system keychain.
preferences-ai-key-environment = The key comes from the { $name } environment variable.
preferences-ai-consent = Sending changes
preferences-ai-consent-given = You agreed to send changes here.
preferences-ai-consent-ask = Tenon asks before the first request.
preferences-ai-consent-revoke = Revoke
preferences-ai-privacy = Privacy
preferences-ai-staged-only = Only staged changes are sent
preferences-ai-staged-only-description = Untracked and unstaged files are never sent, not even their names.
preferences-ai-masking = Secrets are always masked
preferences-ai-masking-description = Private keys, tokens in known formats, password and secret values, and long random-looking strings are replaced with [masked: …] before anything is sent. This goes by patterns, so check what was sent when it matters.
preferences-ai-never-send-built-in = Never sent: the built-in list
preferences-ai-never-send-built-in-description = Files matching these are named, but their content is never sent. Except: { $exceptions }.
preferences-ai-never-send = Never sent: your patterns
preferences-ai-never-send-description = One pattern per line, written like .gitignore lines.
preferences-ai-never-send-placeholder = secrets/**
preferences-ai-names-only = Named without their diff
preferences-ai-names-only-description = Lockfiles, generated or minified files and binary files: the model learns that they changed, not how.
preferences-ai-off-remotes = Off for these remotes
preferences-ai-off-remotes-description = One per line. A remote whose URL contains the text matches; * stands for any text.
preferences-ai-off-remotes-placeholder = git.example.com
preferences-ai-instructions = Instructions
preferences-ai-instructions-global = For every repository
preferences-ai-instructions-global-description = Sent with every request, and followed before the repository's own files.
preferences-ai-instructions-placeholder = Write the message in English.
preferences-ai-repo-files = Read the repository's instruction files
preferences-ai-repo-files-description = { $files }
preferences-ai-this-repo = This repository: { $name }
preferences-ai-repo-on = Use AI in this repository
preferences-ai-instructions-repo = Instructions for this repository
preferences-ai-instructions-repo-description = Added after the ones for every repository.
preferences-ai-assisted-by = Assisted-by trailer
preferences-ai-assisted-by-description = Ends generated messages with a line such as "Assisted-by: Claude Code:haiku", for projects that ask contributors to say when AI helped.
preferences-ai-limit = Monthly limit (USD)
preferences-ai-limit-description = Tenon warns when this month's estimated cost reaches 80% of it. Requests are never blocked.
preferences-ai-limit-placeholder = None
preferences-ai-usage-title = This month
preferences-ai-usage-none = No requests yet.
preferences-ai-usage = { $requests ->
        [one] { $cost } for 1 request ({ $unpriced } without a known price).
       *[other] { $cost } for { $requests } requests ({ $unpriced } without a known price).
    }
preferences-ai-prices = Estimated from the Claude API's list prices of { $date }; CLI subscriptions and other servers show no cost.

# Preferences: search, restart strip, counts and the repository tab
preferences-search = Search settings
preferences-search-show = Show
preferences-search-none = No settings match “{ $query }”.
preferences-language-pending = Changes to { $language } when Tenon restarts.
preferences-language-pending-system = Changes to the system language when Tenon restarts.
preferences-restart-to = Tenon switches to { $language } when it restarts. Open tabs come back.
preferences-restart-system = Tenon switches to the system language when it restarts. Open tabs come back.
preferences-restart-now = Restart now
preferences-restart-failed = Could not restart Tenon. Close it and open it again to switch the language.
preferences-repositories = Repositories
preferences-layout = Layout
preferences-history = History
preferences-nav-repository = This repository
preferences-applies-at-once = Changes apply at once
preferences-search-results = Search results
preferences-ai-hint = Commit messages written by a language model.
preferences-ai-month-value = { $count ->
        [one] 1 message
       *[other] { $count } messages
    } · { $cost }
preferences-folders-count = { $count ->
        [0] None
        [one] 1 folder
       *[other] { $count } folders
    }
preferences-code-font-smaller = Smaller code font
preferences-code-font-larger = Larger code font
preferences-identity-repo-link = Set one for { $name } only
preferences-commands-count = { $count ->
        [0] None
        [one] 1 command
       *[other] { $count } commands
    }
preferences-hosting-count = { $count ->
        [0] None
        [one] 1 server
       *[other] { $count } servers
    }
preferences-commands-summary = Git commands you run from the command palette.
preferences-hosting-summary = Self-hosted servers, for Open in browser and pull requests.
preferences-hosting-empty = No servers yet.
preferences-repo-hint = Only for this repository. These win over the other tabs.
preferences-repo-identity = Identity
preferences-repo-git-config = Git config
preferences-repo-config-count = { $count ->
        [0] None
        [one] 1 entry
       *[other] { $count } entries
    }
preferences-ai-status-on = Writing with { $provider }, model { $model }.
preferences-ai-status-on-default = Writing with { $provider }.
preferences-ai-status-no-provider = On, but no provider is picked yet.
preferences-ai-provider-none = None
preferences-ai-provider-value = { $provider } · { $model }
preferences-ai-what = What is sent
preferences-ai-how = Writing
preferences-ai-privacy-summary = { $count ->
        [one] Only staged changes, secrets masked, 1 pattern never sent.
       *[other] Only staged changes, secrets masked, { $count } patterns never sent.
    }
preferences-ai-patterns-count = { $count ->
        [0] None
        [one] 1 pattern
       *[other] { $count } patterns
    }
preferences-ai-lines-count = { $count ->
        [0] None
        [one] 1 line
       *[other] { $count } lines
    }
preferences-ai-always = Always
preferences-ai-look-again = Look again
preferences-ai-found = Found

image-swipe-position = Swipe position
image-opacity = Opacity of the new version
palette-empty = No matches
palette-loading = Loading commits…
rebase-drag = Drag to reorder
header-sync-more = More sync actions
preferences-views = View switcher
preferences-views-hint = Where you switch between Local Changes, History and References.
preferences-views-toolbar = Toolbar
preferences-views-sidebar = Sidebar
preferences-views-rail = Rail

## The notification stack
toasts-count = { $count ->
        [one] 1 notification
       *[other] { $count } notifications
    }
toasts-show-all = Show all
toasts-clear-all = Clear all
toasts-collapse = Collapse

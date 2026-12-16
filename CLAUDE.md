# Tenon

A desktop git client that live-refreshes git repositories on Windows and in WSL at the same speed, without pressing F5. Written in Rust with GPUI ([gpui-kit](https://github.com/longbridge/gpui-kit)).

Name: *tenon*, the projecting piece of a mortise-and-tenon joint that locks two pieces of wood together. Here it stands for the piece that joins Windows and WSL.

## Conventions

- Talk to the user in Turkish.
- **Development happens on Windows. Every window runs on Windows, never on Linux.** The source lives in WSL, but anything that opens a window (the Tenon dev window, the tenon-kit gallery, any other GUI) is built and run on Windows through `scripts/dev/` (`run-tenon.sh`, `wincargo.sh`, the gallery's Windows script) and looked at through gpui-kit's driver from there. Do not start a GUI on Linux/WSLg: no `cargo run -p tenon` (except `--console`), no `target/debug/tenon`, no `run-tenon-linux.sh`, no gallery under WSLg, even though they build there. Only when the user explicitly asks to look at the Linux build is "Building on Linux" below the way. Commands that open no window (tests, clippy, `--console`, `--list`) run in WSL as usual. Put this rule in every subagent brief that may run the UI.
- Everything in the repository is in English: code, identifiers, comments, doc comments, error and log messages, commit messages, and this file. The only exception is translations under `crates/tenon/i18n/<locale>/`.
- **Layering:** dependencies only point down the list in "Workspace layout". `tenon-model` knows nothing else; only `tenon` (the UI) produces user-facing text.
- **Errors:** library crates return `tenon_model::Result`. User-relevant failures get their own `ErrorKind` variant (with structured fields), never prose in `Error::detail`; `detail` is English diagnostic text for logs and a "details" view. Binaries may use `anyhow`.
- **i18n:** Fluent via `i18n-embed`. Every user-visible string goes through `fl!` in the `tenon` crate, which checks ids and arguments against `en-US` at compile time. Add the same message (same variables) to every locale; a test enforces parity. No sentence building by concatenation; selectors for plurals; keep variables free of suffixes (`Branch: { $branch }`) so Turkish needs no vowel harmony on them. Logs are not localized.
- **Lints:** workspace lints in the root `Cargo.toml` (`unsafe_code` forbidden, `unwrap()` warned outside tests). Keep `cargo clippy --workspace --all-targets` warning-free and run `cargo fmt --all`.
- **Tests** create real repositories with the git CLI in temp dirs; no mocks of git.
- **Licenses:** Tenon is Apache-2.0 (`LICENSE`). `THIRD_PARTY_LICENSES.md` lists everything shipped and is shown in Help > About; rerun `scripts/third-party-licenses.py` whenever `Cargo.lock` changes (CI checks it) and add non-crate components (vendored assets, downloaded content) to its `OTHERS`.

## Motivation

Windows git clients handle repositories on the Windows disk well, but repositories inside WSL lag behind: changes made in WSL only show up after pressing F5 or leaving the window and coming back, and everything feels slow.

### Root cause of the WSL problem

A Windows program reaches WSL repositories through the `\\wsl.localhost\...` path, i.e. over the 9P protocol:
1. The Windows file change API (`ReadDirectoryChangesW`) does not deliver changes made on the Linux side over 9P. That is why F5 is needed.
2. Every file access over 9P is expensive, so operations like `git status` are slow.

No matter how fast the Windows-side code is, these two problems remain as long as it reads WSL files from Windows. The fix is architectural.

## Architecture decision

The same model as VS Code Remote-WSL and Zed's remote development: **the UI runs on Windows, an agent runs inside WSL.**

```
Windows: tenon (GPUI UI)        ◄── stdio pipe ──►  WSL: tenon-agent (Linux binary)
  - Windows repos: core runs in-process,         - instant change notifications via inotify (notify crate)
    watching with ReadDirectoryChangesW          - status/log/diff with gix, directly on ext4
  - WSL repos: through the agent                 - write operations: git CLI on Linux
```

- **Transport:** The UI starts the agent with `wsl.exe -d <distro> --exec tenon-agent` (no login shell) and talks to it over stdin/stdout. No ports, firewall rules or authentication needed. Messages are length-prefixed postcard (see `tenon-proto`).
- **Shared core:** Git logic lives in one place. For Windows repos the UI uses `LocalBackend` directly, for WSL repos `RemoteBackend`; both implement the `Backend` trait. The agent is nothing but a `LocalBackend` served over stdio, so both paths run the same code.
- **Agent installation:** The UI embeds the agent's Linux binary. On first connection it copies it to `~/.local/share/tenon/` and updates it when the version changes.
- **Git:** gix (gitoxide) for reading, git CLI for write operations (commit, rebase, merge, push). This way the git config, SSH keys, hooks and credential helpers in WSL are used as they are.
- **Watch out for:** inotify can only watch a limited number of files (`fs.inotify.max_user_watches`); the `.git` directory and ignored files need to be filtered smartly.

## gpui-kit notes

Repo: https://github.com/longbridge/gpui-kit (Apache-2.0). Supports Windows, macOS and Linux. Useful for this project: virtualized tables and lists (commit list), a code editor with Tree-sitter highlighting (diff and merge editor), draggable dock panels whose layout can be saved, markdown rendering.

Risks: GPUI's API is still changing quickly. There is no ready-made commit graph component; we will compute the lane layout ourselves and draw it with canvas/paint.

## Workspace layout

Cargo workspace under `crates/`, listed bottom-up. Dependencies only point down this list.

### `tenon-model`

Domain types. Serde only, no text for users.

- Types: `RepoStatus`, `FileChange`, `Head`, `RepoEvent`, `Operation`, `FlowConfig` (git-flow), `Error`/`ErrorKind`.

### `tenon-git`

Git logic. Reads with gix, writes through the git CLI.

- Reads with gix:
  - `status`.
  - `refs`, including submodules and worktrees.
  - `log`, with path and search filters that follow renames.
  - `commit_details`, `tree`, `file_at`.
- Diffs and blame go through the git CLI.
- Writes go through the git CLI.
  - `ops.rs`: an `Operation` becomes a plan of git invocations.
  - The plans include git-flow (as plain git commands) and Git LFS, with progress, cancel and askpass env.
- Modules:
  - `failure.rs`: reads a failed command's output into a `GitFailure`. Git runs with `LC_ALL=C`.
  - `bisect.rs`: checks that `git bisect run` can start and reads why it stopped (`BisectRunStop`).
    - The user's command goes to git as `eval <command>`, so git's own shell runs it as typed.
  - `overview.rs`: feeds the Repository Manager and the Worktrees overview.
  - `checkpoint.rs`: saves the worktree's files as a commit on no branch.
    - It uses a private index and the ref `refs/worktree/tenon/checkpoint`.
  - `ref_details.rs`: reads what the References view lists (each ref's last commit, tracking, stashes, worktrees).
  - `merge.rs`: `merge_preview` tells what a merge would do.
    - It returns counts, the conflicting files (from `git merge-tree` against a scratch object directory) and git's message.
  - `config.rs`: reads config through the CLI so fresh values are seen.
  - `program.rs`: holds the git program to run.
    - The UI sets it from Preferences or detection; `git` from `PATH` otherwise.
    - Also holds `GitVersion` and `detect` (minimum git 2.34).
  - `process.rs`: starts git without a console window (Windows), in its own process group, and kills the whole tree on cancel.
  - `env.rs`: loads the login shell environment in the agent.
  - `commit_context.rs`: gathers what a language model gets to write a commit message (`Backend::commit_context`).
    - Staged diff within a token budget.
    - Left-out files, with their reason.
    - Masked secrets.
    - Branch and issue key.
    - Recent messages and their convention.
    - Repository instruction files.
  - `context_rules.rs`: the rules for `commit_context.rs`. Re-exported as `tenon_backend::commit_context_rules` for the UI to list.
  - `secrets.rs`: the masking.
  - `metrics.rs`: counts files, commits, objects and packs for Measure performance.
    - `Backend::metrics` adds the watcher's directory count and the inotify limit.

### `tenon-watch`

Git-aware watcher (`RepoWatcher`) emitting a debounced `Changed` signal (10 ms quiet, 50 ms max).

- Two strategies:
  - `PerDirectory` (Linux/inotify): one watch per non-ignored directory; new directories are added as they appear.
  - `Recursive` (Windows/macOS): one recursive watch, with events filtered.
- Inside `.git` it only reacts to `index`, `HEAD`, `refs/`, `packed-refs` and merge/rebase state.

### `tenon-proto`

Wire protocol.

- Frames are a u32 LE length plus a postcard body.
- The server says `Hello` first.
- Each client `Call` gets exactly one `Reply` with the same `CallId`.
- `Event`s are unsolicited.
- `PROTOCOL_VERSION` stays at 1 until the first release (no compatibility promises during development). Bump it on incompatible changes after that.

### `tenon-backend`

The `Backend` trait the UI uses for every repository.

- Implementations:
  - `LocalBackend`: in-process git and watch. One refresher thread per repo; it only emits when the status actually changed.
  - `RemoteBackend`: spawns or connects to an agent. The event stream ending means the agent is gone.
  - `serve`: exposes a `LocalBackend` over a byte stream.
- `Backend::subscribe()` returns an independent event stream per call.
- History without filters uses graph sessions (`graph_session.rs`):
  - `graph_open` answers with the first rows within milliseconds while a thread builds the whole `tenon_graph::Graph`.
  - `graph_rows` and `graph_find` serve any window of it; `graph_close` ends the session.
  - The refresher's refs changes and the commit-graph writer run `Graph::update` and emit `RepoEvent::GraphChanged` with the first changed row.
  - Graphs are saved to the cache folder that `LocalBackend::set_graph_cache` names (the agent uses `$XDG_CACHE_HOME/tenon/graph`), pruned to 1 GB and 30 days.
  - `graph_handles` says which queries it takes.
- Filtered History streams the log through sessions (`log_session.rs`):
  - `log_start`, `log_next`, `log_stop`; the walk is paused between chunks.
  - `log_count` counts the entries.
- Opening a repository without a commit-graph writes one in the background (`RepoInfo::writing_commit_graph`, then `RepoEvent::CommitGraphDone`).
- `Router` picks the backend per path:
  - `locate()` turns `\\wsl.localhost\<distro>\...`, `\\wsl$\...` and `\\?\UNC\...` into `(distro, linux path)`.
  - The distro's agent is started on first use and restarted if it exited.
- `WslLauncher::Bundled` runs `~/.local/share/tenon/tenon-agent-<version>-<fnv64>`.
  - When that file is missing it installs it through stdin (atomic `mv`, older versions removed).
- If a repository cannot be watched it still opens, with `RepoInfo::watch_error` set.

### `tenon-ai`

Language model providers for the AI features. Depends on `tenon-model` only and is used only by the UI; the agent never sees a key.

- Providers:
  - The Claude API and OpenAI-compatible servers, over `ureq` + `rustls`.
  - The user's own Claude Code, Codex and Gemini CLIs, run with a hardened invocation.
- Also: the commit message prompt built from a `CommitContext`, output cleaning, the `Assisted-by` trailer, cost estimates with a monthly ledger, and API keys in the system keychain (`keyring`).
- Tests use an in-process fake HTTP server and fake CLI scripts, never a paid API.

### `tenon-graph`

History's commit graph engine for queries without filters, run by `tenon-backend`'s graph sessions. Depends on `tenon-model` and gix.

- A u32 DAG read from the commit-graph.
- The log's exact date order.
- The lane layout of `graph.rs`, with checkpoints.
- A lazy first screen.
- A cache on disk.
- Incremental updates that equal a fresh build.

### Dev tools and binaries

- `tenon-bench`: dev tool `graph-bench`. Measures History's graph pipeline (the current one and `tenon-graph`) on cold opens and update scenarios, with oracles that compare every row. See its `README.md`; results are in `results/`.
- `tenon-agent`: thin binary, `serve` over stdin/stdout. Logs to stderr, level via `TENON_LOG`.
- `tenon-probe`: dev tool measuring change-to-event latency through a real agent process.
- `tenon-test-support`: dev-only test helpers shared by the integration tests of the git, watch and backend crates. Never a normal dependency.
  - Helpers: `git`, `git_out`, `git_trimmed`, `command`, `write`, `read`, `init`, `commit_all`.

### `tenon-kit`

Tenon's UI kit on top of gpui-kit, used by the UI only. No i18n: components take strings.

- `icons`: the Phosphor icons in `assets/icons` as the `Ph` enum (generated by its `build.rs`), and the asset source `TenonAssets`, which also maps gpui-kit's own icons to Phosphor.
- `theme`: `themes/tenon.json`, `ThemePreference`, zoom, font sizes, `TenonColors`.
- Component areas:
  - `foundations`: tokens, `Tint`, small marks.
  - `controls`, `setting`, `navigation`, `feedback`, `list`, `dialog`.
  - `chrome`: title bar, toolbar, tabs, status bar, rail.
  - `menu`.
  - `git`: ref badges, avatars, commit rows, graph cell.
  - `tree`.
  - `code`: diff, conflict, blame pieces.
  - `layout`, `form`, `table`, `preview`.
- Every component has a story in the `tenon-kit-gallery` binary (`[--list] [--story ID] [--theme light|dark]`).
  - It is a window, run on Windows like every other (`scripts/dev/run-kit.sh`).
  - See the crate's `README.md`.

### `tenon`

The UI. Localization, the embedded agent, the command line, updates, GPUI-free helpers and the gpui-kit window.

- Localization and text:
  - `src/i18n.rs` + `i18n/<locale>/tenon.ftl`: localization.
  - `src/text.rs`: model types to localized text.
- Agent and command line:
  - `src/agent.rs` + `build.rs`: the embedded Linux agent, from `TENON_AGENT_LINUX`. `TENON_WSL_AGENT=<linux path>` overrides it in development.
  - `src/console.rs`: `tenon --console <path>`.
  - `src/handoff.rs`: `tenon [REPO] --commit REV | --diff FROM[..TO]`.
    - The request goes to the window that is already open.
    - It travels over a loopback port and token kept in the settings folder's `instance` file.
- Updates and downloads:
  - `src/update/`: updates from GitHub Releases (check, download, verify, swap, restart).
    - `setup.rs`: per-user `--install`/`--uninstall`.
  - `src/ui/updates.rs`: the update dialog and title bar badge.
  - `src/net.rs`: downloads through the system `curl`.
  - `src/licenses.rs`: the embedded license texts, listed by `ui/licenses.rs`.
- GPUI-free, tested helpers:
  - `changes.rs`: status to list rows.
  - `commits.rs`: ref labels and dates.
  - `graph.rs`: lane layout.
  - `graph_rows.rs`: the rows History fetches from a backend graph session, in blocks around the view.
    - Changes are taken over once the rows in view are back, keeping the commit on top in place.
    - `ListRows` works over them and over `log_rows.rs`.
  - `log_rows.rs`: History's compact rows with lane layout checkpoints.
  - `blame.rs`.
  - `ref_tree.rs`: branch folders.
  - `sync.rs`: Pull/Push defaults.
  - `custom.rs`: custom commands.
  - `paths.rs`.
  - `patch.rs`: hunk and line patches.
  - `hosting.rs`: web and pull request links.
  - `avatar.rs`: Gravatar/DiceBear avatars and their cache.
  - `settings.rs`.
  - `perf.rs`: the Measure performance steps, ratings and suggestions.
  - `references.rs`: the References view's rows and sorting.
  - `palette_query.rs`: the command palette's prefixes.
  - `tab_titles.rs`: what tells same-named tabs apart.
  - `ref_selection.rs`: the sidebar's picked refs and its bulk actions.
- `src/preview/`: GPUI-free readers behind the file previews.
  - Formats: images, Markdown, data files, tables, lockfiles, git facts, binary files, media headers, notebooks.
  - Their views are in `src/ui/preview/`.
- `src/ai/`: AI commit messages, without GPUI.
  - `AiSettings`, with the checks a request passes: AI on, a provider, the repository and its remotes not excluded, consent per provider.
  - Building the provider.
  - The streamed text's split into subject and description.
  - Follow-ups.
  - The footer and "What was sent" texts.
  - Drawn by:
    - `ui/ai.rs`: the settings global, consent and "What was sent" dialogs.
    - `ui/local_changes/ai.rs`: the commit box's Write button and its menu, streaming, Stop (also Esc), Undo, refine chips, the candidate list, Ctrl/Cmd+Shift+M.
    - `ui/preferences/ai.rs`.
- `src/ui/`: the gpui-kit window.
  - `Workspace`: the menu bar, toolbar and tabs.
  - `RepoView`: one per open repository, with submodules:
    - `repo_view/rail.rs`: the icon column that switches its views.
    - `repo_view/bulk.rs`: the bar and menu for several picked refs.
    - `repo_view/checkpoint.rs`: the checkpoint button.
    - `repo_view/worktrees.rs`: the Worktrees overview.
    - `repo_view/requested.rs`: what a command line asked to see.
  - `history/`:
    - `history/graph_walk.rs`: opens the backend's graph for queries without filters and fetches the rows in view.
    - `history/walk.rs`: reads filtered logs in chunks, with the banner and footer. Also reads every log while a repository has no commit-graph file yet.
  - `local_changes.rs`.
  - `start.rs`: the Start page.
  - `welcome.rs`: the first start's welcome screen.
  - `git_setup.rs`: the git detection and its Start page notice.
  - `diff_view.rs` and `code_view.rs`: the one diff and code component.
  - `dialogs.rs`: the shared dialog frame.
  - `toast.rs`: notifications.
  - `tasks.rs`: the running tasks behind the title bar's indicator (`workspace/task_pill.rs`).
  - `performance.rs`: the Measure performance dialog.
  - `icons.rs` and `theme.rs`: re-exports of the kit's icons and theme.
  - The large views are split into submodules: `workspace/`, `repo_view/`, `local_changes/`, `history/`, `preferences/`.
- Platform support:
  - `build.rs` sets `cfg(gui)` on Windows, macOS and Linux, where gpui-kit is a dependency.
  - Building on Linux needs the system libraries `scripts/linux-deps.sh` installs.
  - `src/os.rs` holds what differs between the desktop platforms: opening and revealing files, the terminal, config/cache/log folders.
  - Text that names the platform has a `-macos` variant, picked with `fl_os!`.
  - Shortcuts use `primary!` (Cmd on macOS, Ctrl elsewhere).
- gpui-kit ships a guide for agents in its repo under `skills/gpui-kit/` (coding guides, component catalog).
  - Read the relevant part before writing UI code.
  - Check real signatures in the source, since GPUI's API moves fast.

## Commands

```sh
cargo test --workspace                          # all tests (need the git CLI)
cargo clippy --workspace --all-targets
cargo build --release && target/release/tenon-probe --iterations 40 <repo>
TENON_LANG=tr-TR cargo run -p tenon -- --console <repo>   # console view in Turkish
scripts/build-windows.sh                        # Windows tenon.exe (agent embedded) + tenon-probe.exe
scripts/dev/wincargo.sh clippy -p tenon --all-targets   # Windows clippy (also: test)
scripts/third-party-licenses.py                 # regenerate THIRD_PARTY_LICENSES.md after dependency changes
scripts/release.sh 0.2.0                        # tag a release; pushing the tag publishes it (RELEASING.md)
# From Windows, against WSL:
tenon-probe --wsl Ubuntu --agent /path/to/tenon-agent <linux repo path>
```

## Roadmap

The prototype (agent in WSL, live status in a gpui-kit window) is done. [`docs/ROADMAP.md`](docs/ROADMAP.md) holds what Tenon does today, what is still missing, notes for UI work and the decisions so far. Milestones M0 to M8 are done (M8 was the user's UI feedback after the first releases). Keep it up to date as work lands.

## Workarounds in the meantime

Zed (the Windows version opens WSL folders with an agent model), VS Code Remote-WSL with GitLens, or lazygit or gitui inside WSL.

## Status

- 2026-12-09: Repository created, default branch `master`. Private GitHub repo: `denizguzel/tenon`.
- 2026-12-09: Workspace set up as above, with i18n (en-US, tr-TR).
  - The agent side of the prototype works on Linux.
  - In this repo a file change reaches the client as an event in ~16 ms (release): 10 ms of that is debounce, ~5.6 ms is status.
- 2026-12-09: Rust 1.100 (MSVC) installed on Windows via winget/rustup. VS Build Tools 2026 was already there.
  - Measured from Windows (release builds, this repo): Windows `tenon-probe` → `wsl.exe --exec` → Linux agent has change-to-event p50 16.8 ms, p95 18.5 ms.
  - The pipe and `wsl.exe` add ~0.5 ms; agent startup is ~80 ms.
  - Reading WSL repositories from Windows does not work at all: `ReadDirectoryChangesW` on a `\\wsl.localhost\...` path fails with "Incorrect function (os error 1)".
  - `git status` over 9P takes ~255 ms vs ~5 ms for Linux git on ext4 (both include process startup).
- 2026-12-09: WSL path routing, tolerant opening without watching, agent embedding/installation and the first gpui-kit window all work on Windows.
  - Opening `\\wsl.localhost\Ubuntu\...` from `tenon.exe` takes ~530 ms the first time (it installs the agent) and ~175 ms afterwards.
  - Opening the same repo through 9P directly takes ~465 ms and cannot be watched.
  - Changes made in WSL show up in the window live.
- 2026-12-09, musl agent: the static (musl) agent computed status ~1.75x slower than a glibc build (10.2 vs 5.8 ms here) because of musl's allocator.
  - Since 2026-12-09 the musl agent uses mimalloc (7.1 vs 6.5 ms on ripgrep).
  - Its C code needs a musl C compiler: `musl-gcc` from `musl-tools` if installed, otherwise `scripts/musl-gcc.sh` downloads the musl packages with `apt-get download` (no root) into `~/.cache/tenon/musl`.
- 2026-12-09 (overnight): most of the planned feature set landed.
  - Local Changes: hunk/line staging, commit, amend, conflict editor, Local Changes as a folder tree, recent commit messages, per-file stash.
  - History: graph, details, File Tree, search, comparing commits (with HEAD, the working tree or another commit), blame and file history.
  - Git operations: branch/tag/remote operations, editing remotes, setting upstreams, fast-forwarding branches, editing the HEAD message, clone/init, interactive rebase, submodules, stash, worktrees, patches, git-flow, Git LFS (with LFS locks), custom commands.
  - Network: fetch/pull/push with progress, cancel and credential prompts.
    - `GIT_ASKPASS`/`SSH_ASKPASS` point at Tenon's own executable, which relays the prompt to the backend over loopback TCP.
  - Other: opening commits on the hosting service, Preferences with Light/Dark/System themes, syntax highlighting, code font size and commit order, app icon, no console window, CI on Linux and Windows.
  - The agent loads the login shell's environment (`tenon-git/src/env.rs`) in the background, so write operations see `PATH`, `SSH_AUTH_SOCK` etc.
  - Measured through the WSL agent on this repo: refs 0.7 ms, log page 1.2 ms, commit diff 2.5 ms.
  - Measured on ripgrep (2400 commits): log 4 ms, search 6 ms.
  - Progress and remaining work: `docs/ROADMAP.md`.
- 2026-12-09 08:35: speed parity measured with `tenon-probe` on ripgrep (release, 40 samples).
  - A WSL repo from Windows through the agent: change-to-event p50 17.2 ms (native Linux 17.0 ms).
  - The same repository on the Windows disk, in-process: p50 28.6 ms (status 11.6 ms on NTFS vs 6.6 ms on ext4).
  - WSL repositories are not slower than Windows ones.
  - Light and Dark themes were checked side by side in Local Changes and History.
- 2026-12-10: releases 0.1.0 and 0.1.1 published on GitHub Releases; the user runs 0.1.1, installed from there.
- 2026-12-11: M8 (the user's UI feedback, 26 steps) done.
  - Delivered: a new window shell with a menu bar, Phosphor icons, zoom, the Start page, one diff component with tree-sitter highlighting, the Commit tab with avatars, full context menus, sidebar drag and drop, a shared dialog frame, readable git failures, Sonner-like notifications, an About dialog.
  - `tenon.exe` is ~100 MB with every grammar (kept on purpose).
- 2026-12-12: macOS support started: the window builds and runs natively on macOS (Apple Silicon), local repositories only. See "Building on macOS".
- 2026-12-13: Linux support started: the window builds and runs natively on Linux (tried through WSLg), local repositories only. See "Building on Linux".
- 2026-12-14: gpui-kit 1.0 (official GPUI 0.3.0 underneath).
  - The dev scripts drive the window through gpui-kit's driver instead of Tenon's own automation port.
  - On Windows the driver is reached through a relay in WSL (`scripts/dev/driver.py`), since it only reads standard input there.
  - Screenshots by the window itself work on Windows (D3D11) and macOS, not on Linux.

## Building on Windows

The source stays in WSL.

- `scripts/build-windows.sh` builds the static Linux agent, then calls the Windows toolchain through interop.
- The target dir is on the Windows disk (`%USERPROFILE%\.cache\tenon\target`), so only the workspace sources cross 9P.
- Extra arguments go to the Windows cargo (default `-p tenon -p tenon-probe`).
- A running `tenon.exe` locks its file; close it before rebuilding.
- Environment variables reach Windows processes only through `WSLENV` (e.g. `WSLENV=TENON_LANG`).

## Building on macOS

On a Mac only (this machine develops on Windows).

- Build and run natively: `cargo build -p tenon && target/debug/tenon [REPO]`.
  - Rust comes via rustup; no Xcode is needed (gpui-kit compiles its Metal shaders at runtime).
  - `TENON_CONFIG_DIR=/tmp/tenon-dev-config` keeps a dev run's settings apart.
- Behavior:
  - The menus live in the system menu bar (`app_menu::mac_menus`, with the application menu); the in-window bar is hidden.
  - Closing the window quits.
  - The login shell's environment is read at start (`resolve_login_environment`), since apps started from Finder lack the shell's `PATH` and `SSH_AUTH_SOCK`.
- Folders:
  - Settings: `~/Library/Application Support/tenon`.
  - Logs: `~/Library/Logs/tenon`.
  - Avatars: `~/Library/Caches/tenon`.
- Packaging: `scripts/build-macos.sh [--universal] [--dev]` makes `target/macos/Tenon.app`, plus the zip and disk image a release publishes.
  - The bundle has `Info.plist` and `assets/tenon.icns` (from `scripts/make-icon.py --iconset`).
  - It gets an ad hoc signature unless `TENON_SIGN_IDENTITY` is set.
  - `macos-bundle-id` in `crates/tenon/Cargo.toml` is never changed.
- Updates on macOS replace the whole bundle (`update/mod.rs`, `RELEASING.md`).
- CI and releases build macOS in workflows of their own (`ci-macos.yml`, `release-macos.yml`), so nothing waits for GitHub's macOS runners.
- Not done yet: Developer ID signing and notarization.

The dev loop on macOS:

- `scripts/dev/run-tenon-macos.sh OUT.png [REPO]`:
  - Builds the `windev` build with the `driver` feature.
  - Runs it as `~/.cache/tenon/dev-config/tenon-dev`, with its own settings there.
  - Serves gpui-kit's driver on `dev-config/driver.sock`.
  - Saves a screenshot that the window renders itself (no Screen Recording permission needed).
  - The driver keeps the app from taking the foreground; `GPUI_KIT_DRIVER_FOREGROUND=1` lets it.
- `scripts/dev/input.sh` then works the same as on Windows (modifiers `cmd` or `primary`).
- `mk-scratch.sh` and `mk-conflict.sh` work on both.

## Building on Linux

Only when the user explicitly asks to look at the Linux build; day-to-day work runs every window on Windows (see Conventions).

- Setup: run `scripts/linux-deps.sh` once (apt: wayland, xkbcommon, xcb, fontconfig dev packages), then `cargo build -p tenon && target/debug/tenon [REPO]`.
- The window is the Windows one (in-window menu bar, Ctrl shortcuts) with Linux specifics:
  - Texts: `fl_os!`'s third, `-linux` message where the text names the platform.
  - Opening files: `xdg-open`.
  - Revealing a file: a file manager reached over D-Bus.
  - Terminal: `$TERMINAL` or the first terminal found.
  - The login shell's environment is read.
- Folders:
  - Settings: `$XDG_CONFIG_HOME/tenon`.
  - Logs: `$XDG_STATE_HOME/tenon`.
  - Cache: `$XDG_CACHE_HOME/tenon`.
- `tenon --install` (`update/setup_linux.rs`):
  - Copies the executable to `~/.local/bin`.
  - Writes `tenon.desktop` (named after the window's app id) and the icon under `$XDG_DATA_HOME`.
  - Updates swap the executable in place.
- Release builds:
  - `scripts/build-linux.sh` makes `target/linux/tenon-<v>-linux-x64` and its `.tar.gz`, what a release publishes. It is built on Ubuntu 22.04 for an old C library; x86_64 only.
  - `scripts/package-linux.sh` packs it as a `.deb` and an `.rpm` that add Tenon's own apt and rpm repositories.
    - The repositories are on GitHub Pages, built by `scripts/ci/linux-repo.sh`.
  - A Tenon running from `/usr` leaves updating to the system.
  - See `RELEASING.md`.
- Not looked at on a real desktop yet.

The dev loop on Linux:

- `scripts/dev/run-tenon-linux.sh OUT.png [REPO]`, then `TENON_DEV_LINUX=1 scripts/dev/input.sh …`.
  - Without the variable, in WSL, `input.sh` talks to the Windows dev window.
  - The window serves gpui-kit's driver on `~/.cache/tenon/dev-config/driver.sock`.
- In WSL the window opens through WSLg and draws with a software Vulkan driver (`mesa-vulkan-drivers`), so it says nothing about speed.
- GPUI 0.3 cannot render a Linux window to an image (the driver's `screenshot` fails there).
  - `input.sh --out` takes the screenshot from Windows instead (`shot-linux.sh`, `shot.ps1 -Name msrdc`).
  - The window must not be minimized.
  - Its client-side shadow shows as a black frame that is part of the coordinates.

## Setting up a new machine

The source lives in WSL (Ubuntu); Windows only builds and runs the UI.

1. Windows, in cmd: `scripts\setup-windows.cmd`.
   - winget installs Git, GitHub CLI, VS Build Tools with the C++ workload, rustup with the MSVC toolchain, clippy and rustfmt.
2. WSL: clone the repository, then run `scripts/setup-wsl.sh`.
   - apt installs build tools, git, git-lfs, gh, musl-tools and the libraries of `scripts/linux-deps.sh`.
   - rustup gets the `x86_64-unknown-linux-musl` target.
   - It builds the static agent as a check.
3. `gh auth login` in WSL, then `cargo test --workspace` and `scripts/build-windows.sh`.

Notes:

- Without root, skip `musl-tools`: `scripts/musl-gcc.sh` fetches musl itself.
- Windows interop must be on (`cmd.exe` callable from WSL).

## Dev tools (`scripts/dev/`)

Run from WSL inside the checkout. A git worktree works too; it gets its own Windows target dir.

### Scripts

- `wincargo.sh <cargo args>`: the Windows cargo.
  - Examples: `scripts/dev/wincargo.sh clippy -p tenon --all-targets`, `scripts/dev/wincargo.sh test -p tenon-git`.
  - Sets `core.autocrlf=false`, which the Windows tests need.
- `run-tenon.sh OUT.png [REPO] [SETTLE_MS]`: the edit-and-look loop (~7 s for a one-file change).
  - Builds the agent and a `windev` build of the window (with the `driver` feature) from a mirror of the sources on the Windows disk.
  - Starts it as `tenon-dev.exe` ("Tenon Dev").
    - It has an amber line along the top and a dev badge with the branch and commit it was built from.
    - The badge's menu opens its settings and logs folders or copies the build info.
    - Its own settings are in `%USERPROFILE%\.cache\tenon\dev-config`.
    - The agent comes straight from the Linux build.
  - Closes only a previous `tenon-dev.exe`.
  - Maximizes the window on the secondary monitor and saves a screenshot once it is up (through the driver, like `input.sh`).
  - `REPO` as Windows sees it: `'\\wsl.localhost\Ubuntu\path'`.
  - Never touches the installed Tenon.
- `input.sh [--click X,Y | --on SELECTOR] [--right] [--double] [--clicks N] [--mods ctrl] [--drag X,Y] [--keys KEYS] [--type TEXT] [--hover X,Y] [--scroll N] [--find SELECTOR] [--do COMMAND] [--wait MS] [--out PNG]`: clicks, drags, types or presses keys in the running dev window, then optionally saves a screenshot. Read the PNG to see the result.
  - Coordinates are pixels of the screenshot (the window's content).
  - `--drag X,Y` drags from the `--click` point to `X,Y`.
  - `--on` clicks an element found by gpui-kit's driver, by its accessible label or role: `--on 'role:tab label:"All Commits"'`, `--on 'label:Stage'`.
  - `--find role:button` lists what is there with its bounds (logical pixels).
  - Keys are GPUI keystrokes separated by spaces, such as `ctrl-p`, `enter`, `escape`.
  - `--do` sends any driver command as it is (`appearance light`, `record start /tmp/a.mp4`, `resize 1200 800`; https://gpui-kit.com/docs/driver.md).
  - `--hover` leaves the pointer there to see hover states.
  - `--scroll N` turns the wheel N notches there (positive scrolls down).
  - Everything goes through gpui-kit's driver (`gpui_kit::driver`) and the window renders the screenshot itself: the user's mouse pointer never moves, the window may be covered or minimized, and nothing reaches other apps.
- `driver.py`: speaks the driver's protocol (one command per line, one JSON reply per line) on a Unix socket.
  - `send SOCKET [COMMAND...]`: raw commands.
  - `input`: behind `input.sh`.
  - `serve`: the relay `run-tenon.sh` starts.
    - On Windows the driver only reads the window's standard input, so the relay starts the window from WSL and offers that input on `~/.cache/tenon/dev-windows.sock`.
    - Log with the window's standard error: `~/.cache/tenon/dev-windows.log`.
    - Window and relay end together, so the dev badge has no Restart there.
  - macOS and Linux windows serve their own socket (`dev-config/driver.sock`); `driver-socket.sh` prints which one `input.sh` uses.
- `set-theme.ps1 -Light 0|1`: switches Windows between dark and light apps and notifies running apps, to check that the System theme follows. Put it back afterwards.
- `run-kit.sh [--story ID] [--theme light|dark] [--size WxH] [--no-build] [OUT.png]`: runs the tenon-kit gallery.
  - Builds it on Windows (`windev`, `driver` feature, mirror `kit-src[-WORKTREE]`).
  - Starts it as `tenon-kit-gallery[-WORKTREE].exe` through the `driver.py` relay on `~/.cache/tenon/kit-windows[-WORKTREE].sock`.
  - Saves a screenshot the window renders itself.
  - Closes only its own previous gallery.
  - `kit-input.sh` is `input.sh` for that gallery.
- `kit-shots.sh [--theme light|dark|both] [--only PREFIX] [--no-build]`: screenshots of every story of `tenon-kit-gallery --list` in each theme.
  - Each is whole (scrolled and stitched when taller than the screen), as `~/.cache/tenon/kit[-WORKTREE]/review/shots/<id>-<theme>.png`.
  - Also writes `index.html` there: a static contact sheet grouped by section, with Light and Dark side by side and the git state.
  - Run it before asking for a review of kit components.
- `mk-scratch.sh [DIR]`, `mk-conflict.sh [DIR]`: throwaway repositories with mixed changes, or in the middle of a conflicted merge.
- `shot.ps1`: waits for a window, moves it to the secondary monitor and maximizes it (what `run-tenon.sh` uses PowerShell for).
  - Without `powershell.exe`, or with `TENON_DEV_NO_POWERSHELL=1`, the window stays where it was last.
  - With `-Out` it also saves a screenshot of any window (`PrintWindow`).

### The driver

- It is the `driver` feature of `crates/tenon` (gpui-kit's), on only in the dev scripts' builds.
- gpui-kit starts it only when gpui-kit itself has debug assertions.
  - The `windev` profile gives them to gpui-kit and gpui-pre-macros alone.
  - Release builds have neither the feature nor the assertions.
- It finds gpui-kit components, plus Tenon's own rows, tabs and buttons that have an accessible role and label and `.test_support()` (a no-op without the feature).
- It has no per-element refusal.
  - `driver::deny_input` refuses a whole window.
  - Tenon's credential prompts are dialogs inside the main window, so it is not used.

### Videos

- `scripts/video/` records the website's demo videos from the dev window (`make.sh hero|tour`; see its `README.md`).
- For it, `run-tenon.sh` takes:
  - `TENON_DEV_CONFIG`: another settings folder under `%USERPROFILE%\.cache\tenon`.
  - `TENON_DEV_RELEASE_LOOK=1`: a build without the dev line and badge.

`design/` holds the HTML design-demo setup, on Bun: when a UI decision is open, write throwaway pages that look like the app (copy `design/template.html` to the git-ignored `design/demos/`), serve them with `bun run dev` from `design/` (or `bun --cwd design run dev`; `http://localhost:8765/`, a list of the demos, newest first; set each demo's `<title>` and `<meta name="description">`) and let the user pick a direction. The shared kit (`design/kit/`: `tokens.css` generated from `themes/tenon.json` by `tokens.ts`, `app.css`, TypeScript modules for icons, theme and the demo navigator) is in git; see its `README.md`.

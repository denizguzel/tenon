# Tenon

A desktop git client that live-refreshes git repositories on Windows and in WSL at the same speed, without pressing F5. Written in Rust with GPUI ([gpui-kit](https://github.com/longbridge/gpui-kit)).

Name: *tenon*, the projecting piece of a mortise-and-tenon joint that locks two pieces of wood together. Here it stands for the piece that joins Windows and WSL.

## Conventions

- Talk to the user in Turkish.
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

Cargo workspace under `crates/`, listed bottom-up:

- `tenon-model`: domain types (`RepoStatus`, `FileChange`, `Head`, `RepoEvent`, `Operation`, `FlowConfig` for git-flow, `Error`/`ErrorKind`). Serde only, no text for users.
- `tenon-git`: reads with gix (`status`, `refs` incl. submodules and worktrees, `log` with path/search filters that follow renames, `commit_details`, `tree`, `file_at`), diffs and blame through the git CLI, writes through the git CLI (`ops.rs`: an `Operation` becomes a plan of git invocations, including git-flow as plain git commands and Git LFS; progress, cancel, askpass env). `failure.rs` reads a failed command's output into a `GitFailure` (git runs with `LC_ALL=C`). `bisect.rs` checks that `git bisect run` can start and reads why it stopped (`BisectRunStop`); the user's command goes to git as `eval <command>` so git's own shell runs it as typed. `overview.rs` feeds the Repository Manager and the Worktrees overview. `checkpoint.rs` saves the worktree's files as a commit on no branch (private index, `refs/worktree/tenon/checkpoint`). `ref_details.rs` reads what the References view lists (each ref's last commit, tracking, stashes, worktrees). `merge.rs` tells what a merge would do (`merge_preview`: counts, conflicting files from `git merge-tree` against a scratch object directory, git's message). `config.rs` reads config through the CLI so fresh values are seen. `program.rs` holds the git program to run (set by the UI from Preferences or detection; `git` from `PATH` otherwise), `GitVersion` and `detect` (minimum 2.34). `process.rs` starts git without a console window (Windows) in its own process group and kills the whole tree on cancel; `env.rs` loads the login shell environment in the agent. `commit_context.rs` gathers what a language model gets to write a commit message (`Backend::commit_context`: staged diff within a token budget, left-out files with their reason, masked secrets, branch and issue key, recent messages and their convention, repository instruction files), with the rules in `context_rules.rs` (re-exported as `tenon_backend::commit_context_rules` for the UI to list) and the masking in `secrets.rs`. `metrics.rs` counts files, commits, objects and packs for Measure performance (`Backend::metrics`, which adds the watcher's directory count and the inotify limit).
- `tenon-watch`: git-aware watcher (`RepoWatcher`) emitting a debounced `Changed` signal (10 ms quiet, 50 ms max). Two strategies: `PerDirectory` (Linux/inotify: one watch per non-ignored directory, new directories added as they appear) and `Recursive` (Windows/macOS: one recursive watch, events filtered). Inside `.git` it only reacts to `index`, `HEAD`, `refs/`, `packed-refs` and merge/rebase state.
- `tenon-proto`: wire protocol. Frames are a u32 LE length plus a postcard body. Server says `Hello` first; client `Call`s get exactly one `Reply` with the same `CallId`; `Event`s are unsolicited. `PROTOCOL_VERSION` stays at 1 until the first release (no compatibility promises during development); bump it on incompatible changes after that.
- `tenon-backend`: the `Backend` trait the UI uses for every repository, with `LocalBackend` (in-process git + watch; one refresher thread per repo; only emits when the status actually changed), `RemoteBackend` (spawns or connects to an agent; the event stream ending means the agent is gone) and `serve` (exposes a `LocalBackend` over a byte stream). History streams the log through sessions (`log_session.rs`: `log_start`/`log_next`/`log_stop`, the walk paused between chunks) and `log_count`; opening a repository without a commit-graph writes one in the background (`RepoInfo::writing_commit_graph`, then `RepoEvent::CommitGraphDone`). `Backend::subscribe()` returns an independent event stream per call. `Router` picks the backend per path: `locate()` turns `\\wsl.localhost\<distro>\...`, `\\wsl$\...` and `\\?\UNC\...` into `(distro, linux path)`, and the distro's agent is started on first use and restarted if it exited. `WslLauncher::Bundled` runs `~/.local/share/tenon/tenon-agent-<version>-<fnv64>` and installs it through stdin (atomic `mv`, older versions removed) when it is missing. If a repository cannot be watched it still opens, with `RepoInfo::watch_error` set.
- `tenon-ai`: language model providers for the AI features (the Claude API and OpenAI-compatible servers over `ureq` + `rustls`, and the user's own Claude Code, Codex and Gemini CLIs run with a hardened invocation), the commit message prompt built from a `CommitContext`, output cleaning, the `Assisted-by` trailer, cost estimates with a monthly ledger, and API keys in the system keychain (`keyring`). Depends on `tenon-model` only and is used only by the UI; the agent never sees a key. Tests use an in-process fake HTTP server and fake CLI scripts, never a paid API.
- `tenon-agent`: thin binary, `serve` over stdin/stdout. Logs to stderr, level via `TENON_LOG`.
- `tenon-probe`: dev tool measuring change-to-event latency through a real agent process.
- `tenon-test-support`: dev-only test helpers (`git`, `git_out`, `git_trimmed`, `command`, `write`, `read`, `init`, `commit_all`) shared by the integration tests of the git, watch and backend crates; never a normal dependency.
- `tenon`: the UI. `src/i18n.rs` + `i18n/<locale>/tenon.ftl` (localization), `src/text.rs` (model types to localized text), `src/changes.rs` (status to list rows; GPUI-free and tested), `src/agent.rs` + `build.rs` (the embedded Linux agent, from `TENON_AGENT_LINUX`; `TENON_WSL_AGENT=<linux path>` overrides it in development), `src/console.rs` (`tenon --console <path>`), `src/handoff.rs` (`tenon [REPO] --commit REV | --diff FROM[..TO]`: the request goes to the window that is already open, over a loopback port and token kept in the settings folder's `instance` file), `src/update/` (updates from GitHub Releases: check, download, verify, swap, restart; `setup.rs` per-user `--install`/`--uninstall`) with `src/ui/updates.rs` (the update dialog and title bar badge), GPUI-free and tested helpers (`commits.rs` ref labels and dates, `graph.rs` lane layout, `blame.rs`, `ref_tree.rs` branch folders, `sync.rs` Pull/Push defaults, `custom.rs` custom commands, `paths.rs`, `patch.rs` hunk and line patches, `hosting.rs` web and pull request links, `avatar.rs` Gravatar/DiceBear avatars and their cache, `settings.rs`, `perf.rs` the Measure performance steps, ratings and suggestions, `references.rs` the References view's rows and sorting, `palette_query.rs` the command palette's prefixes, `tab_titles.rs` what tells same-named tabs apart, `ref_selection.rs` the sidebar's picked refs and its bulk actions, `log_rows.rs` History's compact rows with lane layout checkpoints, `authors.rs` the author strip's fitting), `src/preview/` (GPUI-free readers behind the file previews: images, Markdown, data files, tables, lockfiles, git facts, binary files, media headers, notebooks; their views are in `src/ui/preview/`), `src/net.rs` (downloads through the system `curl`), `src/licenses.rs` (the embedded license texts, listed by `ui/licenses.rs`), and `src/ui/` (the gpui-kit window: `Workspace` with the menu bar, toolbar and tabs, `RepoView` per open repository (with `repo_view/rail.rs` the icon column that switches its views, `repo_view/bulk.rs` the bar and menu for several picked refs, `repo_view/checkpoint.rs` the checkpoint button, `repo_view/worktrees.rs` the Worktrees overview and `repo_view/requested.rs` what a command line asked to see), `history/` (`history/walk.rs` reads the log in chunks with the banner and footer), `local_changes.rs`, `start.rs` the Start page, `welcome.rs` the first start's welcome screen, `git_setup.rs` the git detection and its Start page notice, `diff_view.rs` and `code_view.rs` the one diff and code component, `dialogs.rs` the shared dialog frame, `style.rs` shared looks (segmented switches, list rows, pane bars, status badges); the large views are split into submodules (`workspace/`, `repo_view/`, `local_changes/`, `history/`, `preferences/`), `toast.rs` notifications, `tasks.rs` the running tasks behind the title bar's indicator (`workspace/task_pill.rs`), `performance.rs` the Measure performance dialog, `icons.rs` the Phosphor icons). `build.rs` sets `cfg(gui)` on Windows, macOS and Linux, where gpui-kit is a dependency; building it on Linux needs the system libraries `scripts/linux-deps.sh` installs. `src/os.rs` holds what differs between the desktop platforms (opening and revealing files, the terminal, config/cache/log folders); text that names the platform has a `-macos` variant picked with `fl_os!`, and shortcuts use `primary!` (Cmd on macOS, Ctrl elsewhere). gpui-kit ships a guide for agents in its repo under `skills/gpui-kit/` (coding guides, component catalog); read the relevant part before writing UI code and check real signatures in the source, since GPUI's API moves fast.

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
- 2026-12-09: Workspace set up as above, with i18n (en-US, tr-TR). Agent side of the prototype works on Linux: in this repo a file change reaches the client as an event in ~16 ms (release; 10 ms of that is debounce, ~5.6 ms status).
- 2026-12-09: Rust 1.100 (MSVC) installed on Windows via winget/rustup; VS Build Tools 2026 was already there. Measured from Windows (release builds, this repo):
  - Windows `tenon-probe` → `wsl.exe --exec` → Linux agent: change-to-event p50 16.8 ms, p95 18.5 ms. The pipe and `wsl.exe` add ~0.5 ms; agent startup is ~80 ms.
  - Reading WSL repositories from Windows does not work at all: `ReadDirectoryChangesW` on a `\\wsl.localhost\...` path fails with "Incorrect function (os error 1)". And `git status` over 9P takes ~255 ms vs ~5 ms for Linux git on ext4 (both include process startup).
- 2026-12-09: WSL path routing, tolerant opening without watching, agent embedding/installation and the first gpui-kit window all work on Windows. Opening `\\wsl.localhost\Ubuntu\...` from `tenon.exe`: ~530 ms the first time (installs the agent), ~175 ms afterwards; opening the same repo through 9P directly takes ~465 ms and cannot be watched. Changes made in WSL show up in the window live.
- The static (musl) agent computed status ~1.75x slower than a glibc build (10.2 vs 5.8 ms here) because of musl's allocator. Since 2026-12-09 the musl agent uses mimalloc (7.1 vs 6.5 ms on ripgrep). Its C code needs a musl C compiler: `musl-gcc` from `musl-tools` if installed, otherwise `scripts/musl-gcc.sh` downloads the musl packages with `apt-get download` (no root) into `~/.cache/tenon/musl`.
- 2026-12-09 (overnight): most of the planned feature set landed: Local Changes (hunk/line staging, commit, amend, conflict editor), History (graph, details, File Tree, search), branch/tag/remote operations, fetch/pull/push with progress, cancel and credential prompts (`GIT_ASKPASS`/`SSH_ASKPASS` point at Tenon's own executable, which relays the prompt to the backend over loopback TCP), clone/init, interactive rebase, submodules, stash, worktrees, patches, blame and file history, git-flow, Git LFS, custom commands, comparing commits (with HEAD, the working tree or another commit), Local Changes as a folder tree, recent commit messages, per-file stash, editing remotes, setting upstreams and fast-forwarding branches, editing the HEAD message, LFS locks, opening commits on the hosting service, Preferences with Light/Dark/System themes, syntax highlighting, code font size and commit order, app icon, no console window, CI on Linux and Windows. The agent loads the login shell's environment (`tenon-git/src/env.rs`) in the background so write operations see `PATH`, `SSH_AUTH_SOCK` etc. Measured through the WSL agent on this repo: refs 0.7 ms, log page 1.2 ms, commit diff 2.5 ms; on ripgrep (2400 commits) log 4 ms, search 6 ms. Progress and remaining work: `docs/ROADMAP.md`.
- 2026-12-09 08:35: speed parity measured with `tenon-probe` on ripgrep (release, 40 samples): a WSL repo from Windows through the agent has change-to-event p50 17.2 ms (native Linux 17.0 ms); the same repository on the Windows disk, in-process, p50 28.6 ms (status 11.6 ms on NTFS vs 6.6 ms on ext4). WSL repositories are not slower than Windows ones. Light and Dark themes checked side by side in Local Changes and History.
- 2026-12-10: releases 0.1.0 and 0.1.1 published on GitHub Releases; the user runs 0.1.1, installed from there.
- 2026-12-11: M8 (the user's UI feedback, 26 steps) done: a new window shell with a menu bar, Phosphor icons, zoom, the Start page, one diff component with tree-sitter highlighting, the Commit tab with avatars, full context menus, sidebar drag and drop, a shared dialog frame, readable git failures, Sonner-like notifications, an About dialog. `tenon.exe` is ~100 MB with every grammar (kept on purpose).
- 2026-12-12: macOS support started: the window builds and runs natively on macOS (Apple Silicon), local repositories only; see "Building on macOS".
- 2026-12-13: Linux support started: the window builds and runs natively on Linux (tried through WSLg), local repositories only; see "Building on Linux".
- 2026-12-14: gpui-kit 1.0 (official GPUI 0.3.0 underneath). The dev scripts drive the window through gpui-kit's driver instead of Tenon's own automation port; on Windows it is reached through a relay in WSL (`scripts/dev/driver.py`), since the driver only reads standard input there. Screenshots by the window itself work on Windows (D3D11) and macOS, not on Linux.

## Building on Windows

The source stays in WSL; `scripts/build-windows.sh` builds the static Linux agent, then calls the Windows toolchain through interop with the target dir on the Windows disk (`%USERPROFILE%\.cache\tenon\target`), so only the workspace sources cross 9P. Extra arguments go to the Windows cargo (default `-p tenon -p tenon-probe`). A running `tenon.exe` locks its file; close it before rebuilding.

Environment variables reach Windows processes only through `WSLENV` (e.g. `WSLENV=TENON_LANG`).

## Building on macOS

Native: `cargo build -p tenon && target/debug/tenon [REPO]` (Rust via rustup; no Xcode needed, gpui-kit compiles its Metal shaders at runtime). `TENON_CONFIG_DIR=/tmp/tenon-dev-config` keeps a dev run's settings apart. The menus live in the system menu bar (`app_menu::mac_menus`, with the application menu), the in-window bar is hidden, closing the window quits, and the login shell's environment is read at start (`resolve_login_environment`) since apps started from Finder lack the shell's `PATH` and `SSH_AUTH_SOCK`. Settings are in `~/Library/Application Support/tenon`, logs in `~/Library/Logs/tenon`, avatars in `~/Library/Caches/tenon`. `scripts/build-macos.sh [--universal] [--dev]` makes `target/macos/Tenon.app` (Info.plist, `assets/tenon.icns` from `scripts/make-icon.py --iconset`, ad hoc signature unless `TENON_SIGN_IDENTITY` is set) plus the zip and disk image a release publishes; `macos-bundle-id` in `crates/tenon/Cargo.toml` is never changed. Updates on macOS replace the whole bundle (`update/mod.rs`, `RELEASING.md`). CI and releases build macOS in workflows of their own (`ci-macos.yml`, `release-macos.yml`), so nothing waits for GitHub's macOS runners. Not done yet: Developer ID signing and notarization.

The dev loop on macOS: `scripts/dev/run-tenon-macos.sh OUT.png [REPO]` builds the `windev` build with the `driver` feature, runs it as `~/.cache/tenon/dev-config/tenon-dev` (own settings there) with gpui-kit's driver on `dev-config/driver.sock` and saves a screenshot the window renders itself (no Screen Recording permission needed; the driver also keeps the app from taking the foreground, `GPUI_KIT_DRIVER_FOREGROUND=1` lets it); `scripts/dev/input.sh` then works the same as on Windows (modifiers `cmd` or `primary`). `mk-scratch.sh` and `mk-conflict.sh` work on both.

## Building on Linux

`scripts/linux-deps.sh` (apt: wayland, xkbcommon, xcb, fontconfig dev packages) once, then `cargo build -p tenon && target/debug/tenon [REPO]`. The window is the Windows one (in-window menu bar, Ctrl shortcuts) with Linux texts (`fl_os!`'s third, `-linux` message where the text names the platform), `xdg-open`, a file manager reached over D-Bus to reveal a file, `$TERMINAL` or the first terminal found, and the login shell's environment. Settings are in `$XDG_CONFIG_HOME/tenon`, logs in `$XDG_STATE_HOME/tenon`, the cache in `$XDG_CACHE_HOME/tenon`. `tenon --install` (`update/setup_linux.rs`) copies the executable to `~/.local/bin` and writes `tenon.desktop` (named after the window's app id) and the icon under `$XDG_DATA_HOME`; updates swap the executable in place. `scripts/build-linux.sh` makes `target/linux/tenon-<v>-linux-x64` and its `.tar.gz`, what a release publishes (built there on Ubuntu 22.04 for an old C library; x86_64 only). `scripts/package-linux.sh` packs it as a `.deb` and an `.rpm` that add Tenon's own apt and rpm repositories (on GitHub Pages, built by `scripts/ci/linux-repo.sh`); a Tenon running from `/usr` leaves updating to the system. See `RELEASING.md`.

The dev loop: `scripts/dev/run-tenon-linux.sh OUT.png [REPO]`, then `TENON_DEV_LINUX=1 scripts/dev/input.sh …` (without the variable, in WSL, `input.sh` talks to the Windows dev window); the window serves gpui-kit's driver on `~/.cache/tenon/dev-config/driver.sock`. In WSL the window opens through WSLg and draws with a software Vulkan driver (`mesa-vulkan-drivers`), so it says nothing about speed. GPUI 0.3 cannot render a Linux window to an image (the driver's `screenshot` fails there), so `input.sh --out` takes it from Windows (`shot-linux.sh`, `shot.ps1 -Name msrdc`): the window must not be minimized, and its client-side shadow shows as a black frame that is part of the coordinates. Not looked at on a real desktop yet.

## Setting up a new machine

The source lives in WSL (Ubuntu); Windows only builds and runs the UI.

1. Windows, in cmd: `scripts\setup-windows.cmd` (winget: Git, GitHub CLI, VS Build Tools with the C++ workload, rustup with the MSVC toolchain, clippy, rustfmt).
2. WSL: clone the repository, then `scripts/setup-wsl.sh` (apt: build tools, git, git-lfs, gh, musl-tools, the libraries of `scripts/linux-deps.sh`; rustup with the `x86_64-unknown-linux-musl` target; builds the static agent as a check).
3. `gh auth login` in WSL, then `cargo test --workspace` and `scripts/build-windows.sh`.

Without root, skip `musl-tools`: `scripts/musl-gcc.sh` fetches musl itself. Windows interop must be on (`cmd.exe` callable from WSL).

## Dev tools (`scripts/dev/`)

Run from WSL inside the checkout (a git worktree works too: it gets its own Windows target dir).

- `wincargo.sh <cargo args>`: the Windows cargo, e.g. `scripts/dev/wincargo.sh clippy -p tenon --all-targets` or `scripts/dev/wincargo.sh test -p tenon-git`. Sets `core.autocrlf=false`, which the Windows tests need.
- `run-tenon.sh OUT.png [REPO] [SETTLE_MS]`: the edit-and-look loop (~7 s for a one-file change). Builds the agent and a `windev` build of the window (with the `driver` feature) from a mirror of the sources on the Windows disk, starts it as `tenon-dev.exe` ("Tenon Dev", an amber line along the top and a dev badge with the branch and commit it was built from, whose menu opens its settings and logs folders or copies the build info; own settings in `%USERPROFILE%\.cache\tenon\dev-config`, agent straight from the Linux build), closing only a previous `tenon-dev.exe`, maximizes the window on the secondary monitor and saves a screenshot once it is up (through the driver, like `input.sh`). `REPO` as Windows sees it: `'\\wsl.localhost\Ubuntu\path'`. Never touches the installed Tenon.
- `input.sh [--click X,Y | --on SELECTOR] [--right] [--double] [--clicks N] [--mods ctrl] [--drag X,Y] [--keys KEYS] [--type TEXT] [--hover X,Y] [--scroll N] [--find SELECTOR] [--do COMMAND] [--wait MS] [--out PNG]`: clicks, drags (from `--click` to `--drag`), types or presses keys in the running dev window, then optionally saves a screenshot. Coordinates are pixels of the screenshot (the window's content); `--on` clicks an element found by gpui-kit's driver instead, by its accessible label or role (`--on 'role:tab label:"All Commits"'`, `--on 'label:Stage'`); `--find role:button` lists what is there with its bounds (logical pixels). Keys are GPUI keystrokes separated by spaces, such as `ctrl-p`, `enter`, `escape`. `--do` sends any driver command as it is (`appearance light`, `record start /tmp/a.mp4`, `resize 1200 800`; https://gpui-kit.com/docs/driver.md). Everything goes through gpui-kit's driver (`gpui_kit::driver`), and the window renders the screenshot itself: the user's mouse pointer never moves, the window may be covered or minimized and nothing reaches other apps. `--hover` leaves the pointer there to see hover states; `--scroll N` turns the wheel N notches there (positive scrolls down). Read the PNG to see the result.
- `driver.py`: speaks the driver's protocol (one command per line, one JSON reply per line) on a Unix socket: `send SOCKET [COMMAND...]` for raw commands, `input` behind `input.sh`, and `serve`, the relay `run-tenon.sh` starts: on Windows the driver only reads the window's standard input, so the relay starts the window from WSL and offers that input on `~/.cache/tenon/dev-windows.sock` (log with the window's standard error: `~/.cache/tenon/dev-windows.log`); window and relay end together, so the dev badge has no Restart there. macOS and Linux windows serve their own socket (`dev-config/driver.sock`); `driver-socket.sh` prints which one `input.sh` uses.
- The driver: the `driver` feature of `crates/tenon` (gpui-kit's), on only in the dev scripts' builds. gpui-kit starts it only when gpui-kit itself has debug assertions, which the `windev` profile gives to gpui-kit and gpui-pre-macros alone; release builds have neither the feature nor the assertions. It finds gpui-kit components and Tenon's own rows, tabs and buttons that have an accessible role and label plus `.test_support()` (a no-op without the feature). It has no per-element refusal: `driver::deny_input` refuses a whole window, and Tenon's credential prompts are dialogs inside the main window, so it is not used.
- `set-theme.ps1 -Light 0|1`: switches Windows between dark and light apps and notifies running apps, to check that the System theme follows. Put it back afterwards.
- `mk-scratch.sh [DIR]`, `mk-conflict.sh [DIR]`: throwaway repositories with mixed changes, or in the middle of a conflicted merge.
- `shot.ps1`: waits for a window, moves it to the secondary monitor and maximizes it (what `run-tenon.sh` uses PowerShell for; without `powershell.exe`, or with `TENON_DEV_NO_POWERSHELL=1`, the window stays where it was last). With `-Out` it also saves a screenshot of any window (`PrintWindow`).

`scripts/video/` records the website's demo videos from the dev window (`make.sh hero|tour`; see its `README.md`). For it `run-tenon.sh` takes `TENON_DEV_CONFIG` (another settings folder under `%USERPROFILE%\.cache\tenon`) and `TENON_DEV_RELEASE_LOOK=1` (a build without the dev line and badge).

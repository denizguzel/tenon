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

## Motivation

The user currently uses another git client on Windows. The main complaint: in Windows repositories changes show up on their own, but in WSL repositories you have to press F5 or leave the window and come back. WSL repositories also feel slow in general.

### Root cause of the WSL problem

other clients accesses WSL repositories through the `\\wsl.localhost\...` path, i.e. over the 9P protocol:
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

- `tenon-model`: domain types (`RepoStatus`, `FileChange`, `Head`, `RepoEvent`, `Error`/`ErrorKind`). Serde only, no text for users.
- `tenon-git`: read-only git with gix: `GitRepo::discover`, `status()`, `head()`, `ignore_matcher()`. Write operations will go through the git CLI.
- `tenon-watch`: git-aware watcher (`RepoWatcher`) emitting a debounced `Changed` signal (10 ms quiet, 50 ms max). Two strategies: `PerDirectory` (Linux/inotify: one watch per non-ignored directory, new directories added as they appear) and `Recursive` (Windows/macOS: one recursive watch, events filtered). Inside `.git` it only reacts to `index`, `HEAD`, `refs/`, `packed-refs` and merge/rebase state.
- `tenon-proto`: wire protocol. Frames are a u32 LE length plus a postcard body. Server says `Hello` first; client `Call`s get exactly one `Reply` with the same `CallId`; `Event`s are unsolicited. Bump `PROTOCOL_VERSION` on any incompatible change.
- `tenon-backend`: the `Backend` trait the UI uses for every repository, with `LocalBackend` (in-process git + watch; one refresher thread per repo; only emits when the status actually changed), `RemoteBackend` (spawns or connects to an agent; the event stream ending means the agent is gone) and `serve` (exposes a `LocalBackend` over a byte stream).
- `tenon-agent`: thin binary, `serve` over stdin/stdout. Logs to stderr, level via `TENON_LOG`.
- `tenon-probe`: dev tool measuring change-to-event latency through a real agent process.
- `tenon`: the UI. Holds i18n (`src/i18n.rs`, `i18n/<locale>/tenon.ftl`) and `src/text.rs`, which turns model types into localized text. Until GPUI is added, `main.rs` is a console view that prints the live status of one repo.

## Commands

```sh
cargo test --workspace                          # all tests (need the git CLI)
cargo clippy --workspace --all-targets
cargo build --release && target/release/tenon-probe --iterations 40 <repo>
TENON_LANG=tr-TR cargo run -p tenon -- <repo>   # console view in Turkish
# From Windows, against WSL (once built there):
tenon-probe --wsl Ubuntu --agent /path/to/tenon-agent <linux repo path>
```

## Roadmap

1. **Prototype:** The agent watches a WSL repo and streams status changes; a minimal gpui-kit window on Windows shows the change list live. What to measure: how many milliseconds it takes the window to update after a file is saved in WSL.
2. **MVP** (estimated 2–3 months of evenings and weekends): repo tabs, commit graph, staging and hunk staging, commit, diff, branch and checkout, fetch/pull/push.
3. Later: interactive rebase, merge conflict editor, blame, stash, submodules. Reaching feature parity with other clients is not the goal; the gaps in the user's daily workflow come first.

## Workarounds in the meantime

Zed (the Windows version opens WSL folders with an agent model), VS Code Remote-WSL with GitLens, or lazygit or gitui inside WSL.

## Status

- 2026-12-09: Repository created, default branch `master`. Private GitHub repo: `denizguzel/tenon`.
- 2026-12-09: Workspace set up as above, with i18n (en-US, tr-TR). Agent side of the prototype works on Linux: in this repo a file change reaches the client as an event in ~16 ms (release; 10 ms of that is debounce, ~5.6 ms status).
- Next: install a Rust toolchain on Windows (MSVC) to build `tenon` and `tenon-probe` there and measure the real Windows-to-WSL latency; then add gpui-kit and replace the console view with a window. Agent installation into `~/.local/share/tenon/` is not done yet.

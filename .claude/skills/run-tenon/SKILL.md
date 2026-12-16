---
name: run-tenon
description: Launch, drive and screenshot Tenon's windows (the dev window and the tenon-kit gallery) on Windows from WSL. Use whenever a task needs to run, open, look at or click the app or the gallery. Never opens a window on Linux/WSLg.
---

# Running Tenon's windows

Development happens on Windows. The source lives in WSL; every window is built and run on
Windows. Never start a GUI on Linux/WSLg (`cargo run -p tenon`, `target/debug/tenon`,
`run-tenon-linux.sh`, the gallery under WSLg), even though it builds there, unless the user
explicitly asks to look at the Linux build. Commands that open no window (tests, clippy,
`tenon --console`, `tenon-kit-gallery --list`) run in WSL as usual.

## The app

- `scripts/dev/run-tenon.sh OUT.png ['\\wsl.localhost\Ubuntu\path\to\repo'] [SETTLE_MS]`
  builds the `windev` build on Windows, starts it as `tenon-dev.exe` (own settings, never the
  installed Tenon) and saves a screenshot. Read the PNG.
- `scripts/dev/input.sh` clicks, types, presses keys or takes screenshots in the running dev
  window through gpui-kit's driver (`--on 'label:Stage'`, `--keys ctrl-p`, `--out PNG`,
  `--find role:button`). See CLAUDE.md, "Dev tools".
- `scripts/dev/wincargo.sh <cargo args>` runs cargo with the Windows toolchain
  (`clippy -p tenon --all-targets`, `test -p tenon-git`).

## The tenon-kit gallery

- `scripts/dev/run-kit.sh [--story ID] [--theme light|dark] [OUT.png]` builds and opens it
  on Windows; `scripts/dev/kit-input.sh` drives it like `input.sh`.
- `scripts/dev/kit-shots.sh` saves every story in both themes and writes the review page
  `~/.cache/tenon/kit/review/index.html`.
- `tenon-kit-gallery --list` (no window) may run in WSL. See `crates/tenon-kit/README.md`.

## Rules

- Stop only the windows you started.
- Close a dev window before rebuilding it (a running exe locks its file); `run-tenon.sh`
  does this for `tenon-dev.exe`.
- When briefing a subagent that may run the UI, repeat: "every window runs on Windows, never
  on Linux/WSLg".

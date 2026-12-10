# Changelog

What changed in each Tenon release, newest first. Each section is also that
release's notes on GitHub (and in Tenon's update dialog): the release workflow
publishes it, and `scripts/release.sh` refuses to tag a version that has none.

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

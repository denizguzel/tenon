<p align="center"><img src="crates/tenon/assets/tenon.png" alt="Tenon" width="96"></p>

<h1 align="center">Tenon</h1>

<p align="center">
  <b>The git client that keeps up.</b><br>
  Every change shows up the moment it's made, whether it came from your terminal, your
  editor or Tenon itself. Repositories in WSL included.
</p>

<p align="center">
  <a href="https://github.com/denizguzel/tenon/releases/latest"><img src="https://img.shields.io/github/v/release/denizguzel/tenon?label=download&color=1f9d74" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/Windows%20%C2%B7%20WSL%20%C2%B7%20macOS%20%C2%B7%20Linux-555" alt="Windows, WSL, macOS and Linux">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-555" alt="Apache-2.0"></a>
</p>

<p align="center">
  <a href="#install"><b>Install</b></a> ·
  <a href="#no-refresh-button-needed">Live refresh</a> ·
  <a href="#everything-you-do-in-git-every-day">Features</a> ·
  <a href="#previews-that-read-the-file-for-you">Previews</a> ·
  <a href="#how-it-works">How it works</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: light)" srcset="docs/images/history-light.png">
    <img src="docs/images/history-dark.png" alt="Tenon showing a repository's history: the commit graph, the selected commit and its diff" width="900">
  </picture>
</p>

## Install

**macOS and Linux:** run this in a terminal.

```sh
curl -fsSL https://denizguzel.github.io/tenon/install.sh | sh
```

**Debian, Ubuntu, Mint, Fedora, openSUSE:** download the `.deb` or the `.rpm` from the
[latest release](https://github.com/denizguzel/tenon/releases/latest) and install it:

```sh
sudo apt install ./tenon_*_amd64.deb        # Debian, Ubuntu, Mint
sudo dnf install ./tenon-*.x86_64.rpm       # Fedora
sudo zypper install ./tenon-*.x86_64.rpm    # openSUSE
```

The package brings the libraries Tenon needs and adds Tenon's signed package
repository, so later versions come with your system's updates.

**Windows:** download `tenon-<version>-windows-x64-setup.exe` from the
[latest release](https://github.com/denizguzel/tenon/releases/latest) and run it. If
SmartScreen warns, choose **More info**, then **Run anyway**.

You need Git 2.34 or newer. Apart from the Linux packages nothing needs administrator
rights, and Tenon updates itself.

<details>
<summary>Other downloads and details</summary>

- **Windows:** `tenon-<version>-windows-x64.exe` runs without installing. Repositories in
  WSL use the git installed in the distribution.
- **macOS:** the `.dmg` works too: drag Tenon to Applications. The app is not notarized
  yet, so the first start asks once: close the warning with **Done**, then choose
  **Open Anyway** in System Settings > Privacy & Security.
- **Linux (x86_64):** without root, unpack the `.tar.gz` and run `./tenon --install`,
  which adds Tenon to `~/.local/bin` and your application menu; `tenon --uninstall`
  removes it. It needs Wayland or X11, a Vulkan driver and the GNU C library 2.35 or
  newer (Ubuntu 22.04, Debian 12, Fedora 36 and later).
- The script ([`site/public/install.sh`](site/public/install.sh)) downloads the latest
  release and checks it against `SHA256SUMS` before installing.

</details>

## No refresh button needed

Type a command in a terminal and watch the window. This is a repository inside WSL, and
nobody touches Tenon while it runs:

<p align="center"><img src="docs/images/live-refresh.gif" alt="Five commands typed in a WSL terminal: each edit, stage, commit and delete appears in Tenon as soon as the command runs" width="880"></p>

<table>
<tr>
<td width="33%" align="center"><h3>17 ms</h3>from a file change in WSL<br>to the window showing it</td>
<td width="33%" align="center"><h3>50× faster</h3>status in WSL: about 5 ms,<br>not 255 ms over the network share</td>
<td width="33%" align="center"><h3>0 setup</h3>no ports, no firewall rules,<br>no sign-in, no F5</td>
</tr>
</table>

## Huge histories, at once

History keeps the commit graph next to the repository (inside WSL for a WSL repository)
and the window asks only for the rows you look at. New commits, branches and tags update
the graph in place instead of reading the history again. On the Linux kernel, 1,510,586
commits:

| | Tenon 0.11 | Tenon 0.12 |
| --- | --- | --- |
| First rows on screen | 1.6 s | 8 ms |
| The whole graph | 11.6 s | 90 ms |
| A new commit is in the graph | 10.7 s | 51 ms |
| A fetch brings 2,000 commits | 11.3 s | 95 ms |
| Memory for the graph | 297 MB | 63 MB |
| Sent from WSL to the window | 281 MB | 70 KB |

Measured with `tenon-bench` (release builds, median of 3 warm runs, Linux on WSL 2). In
the Windows window, through WSL, the first rows show in 4 ms and a new commit is on screen
in about 180 ms.

## Why Tenon

Most Windows git clients treat WSL as an afterthought. They read your Linux files over a
network share, so they don't notice when something changes, and every refresh takes a
while.

Tenon is built for exactly this setup. For a repository in WSL it starts a small
companion process inside Linux, right next to your files. The companion watches the
repository, reads git data at native speed and sends the window only what changed. WSL
repositories end up as quick and as current as the ones on your Windows disk.

| | A Windows client reading `\\wsl.localhost\` | Tenon |
| --- | --- | --- |
| Changes made in WSL | show up after F5 or refocusing the window | show up in about 17 ms |
| Reading status | about 255 ms | about 5 ms |
| Git that runs your commits and pushes | Git for Windows, with Windows config and keys | the git in your distribution, with its config, SSH keys, hooks and credential helpers |

Repositories on the Windows disk, on macOS and on Linux get the same live window,
without the companion.

## Everything you do in git, every day

### Stage exactly what you mean

Review each change in a highlighted diff, unified or side by side, and stage whole
files, hunks or single lines. Amend, reuse a recent message, or stash just a few files.

<p align="center"><img src="docs/images/local-changes.png" alt="Local Changes: unstaged and staged files, the highlighted diff of the selected file and the commit box" width="900"></p>

### Resolve conflicts in three columns

Yours, the result and theirs, lined up. Pick a side, keep both or edit by hand, then
stage every resolved file in one click.

<p align="center"><img src="docs/images/conflict-editor.png" alt="The conflict editor: yours, the result and theirs in three aligned columns" width="900"></p>

### Previews that read the file for you

A diff of a lockfile or a PNG tells you little. Tenon shows what actually changed:

<p align="center"><img src="docs/images/previews.png" alt="A Cargo.lock change listed as added, updated and removed packages, and two versions of an image side by side" width="900"></p>

- **Images** side by side, with a swipe, as an onion skin or as a difference map.
- **Lockfiles** (Cargo, npm, pnpm, Yarn, Bun and more) as packages added, updated and
  removed, with major version jumps marked.
- **Markdown** rendered, **JSON, YAML and TOML** as changed keys, **CSV and TSV** as
  tables.
- **Jupyter notebooks** cell by cell, with or without outputs.
- **Audio, video, fonts, archives and other binary files** as the facts that changed:
  duration, resolution, codec, size.
- **Git LFS pointers, submodules, symlinks and file modes** in plain words.

### And the rest

<table>
<tr>
<td width="50%" valign="top">

**History**<br>
A clear commit graph that stays fast on large repositories. Search by message, author or
SHA, follow a file through renames, blame any line, compare any two commits.

**Branches and remotes**<br>
Checkout, merge, rebase, cherry-pick, revert and reset. Drag a branch onto another to
merge it, or onto a remote to push it. Fetch, pull and push show their progress and can
be cancelled.

</td>
<td width="50%" valign="top">

**Worktrees**<br>
Check out a branch in a folder of its own and switch to it in the same tab or open it
in another, live like any other repository. The sidebar lists every worktree: create,
move, lock, remove, and forget the ones whose folder is gone.

**Made for working with coding agents**<br>
The Worktrees overview shows every worktree at a glance and live: branch, changed files,
distance to the upstream, last commit. Set a checkpoint and later see exactly what
changed since, new files included. And an agent can hand its work over for review:
`tenon REPO --diff main..feature` or `tenon REPO --commit HEAD` shows it in the window
that is already open.

**Advanced git**<br>
Interactive rebase, stashes, submodules, tags, patches, git-flow, Git LFS and your own
custom commands.

**Pleasant to use**<br>
Tabs and tab groups, a command palette, light and dark themes, English and Turkish,
automatic updates.

</td>
</tr>
</table>

## How it works

```
Windows                                          WSL (Linux)
┌──────────────────────────┐   stdin / stdout   ┌──────────────────────────────┐
│ Tenon window             │ ◄────────────────► │ tenon-agent                  │
│                          │                    │  · inotify: instant changes  │
│ Windows repositories are │                    │  · reads git data on ext4    │
│ read and watched here    │                    │  · runs your git for writes  │
└──────────────────────────┘                    └──────────────────────────────┘
```

Windows gets no file change notifications from WSL, and reading Linux files from Windows
is slow. Tenon avoids both by doing the work where the files are, the same approach
editors take for remote development. The window and the companion run the same git code,
so a repository behaves the same wherever it lives.

Measured on [ripgrep](https://github.com/BurntSushi/ripgrep) (time from a file change
to the window knowing about it, median):

| Repository | Change to update |
| --- | --- |
| In WSL, through Tenon's companion | 17 ms |
| On the Windows disk | 31 ms |
| In WSL, read from Windows directly | not noticed until a manual refresh |

## Building from source

Tenon is written in Rust with [gpui-kit](https://github.com/longbridge/gpui-kit).

```sh
cargo test --workspace           # needs the git CLI
cargo build -p tenon             # macOS, Windows and Linux (scripts/linux-deps.sh first)
scripts/build-windows.sh         # Windows build from WSL, with the Linux companion embedded
```

The plan and what's done so far are in [docs/ROADMAP.md](docs/ROADMAP.md), releases in
[RELEASING.md](RELEASING.md), changes in [CHANGELOG.md](CHANGELOG.md).

## License

[Apache-2.0](LICENSE). Third-party components are listed in
[THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) and under Help > About.

*Tenon* is the tongue of a mortise-and-tenon joint, the piece that locks two pieces of
wood together. Here it joins Windows and WSL.

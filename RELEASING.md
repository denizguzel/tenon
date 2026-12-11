# Releasing Tenon

Releases are GitHub Releases of `denizguzel/tenon`, built by GitHub Actions
(`.github/workflows/release.yml`) when a version tag is pushed. An ordinary commit
publishes nothing: `ci.yml` only checks.

## When to release

Tenon follows [Semantic Versioning](https://semver.org). While it is `0.x`, a minor bump
(`0.3.0`) is for new features or changed behaviour and a patch bump (`0.2.1`) for fixes
only. Use a pre-release tag (`0.3.0-rc.1`) to try the files first; pre-releases are
never offered by the in-app updater.

## How

First add the version's section to `CHANGELOG.md` (`## 0.3.0 — <date>`, then *New*,
*Fixes* and *Notes* as needed: what users notice) and commit it. That section becomes the
release notes, which Tenon's update dialog shows; `scripts/changelog.sh 0.3.0` prints them.

```sh
scripts/release.sh 0.3.0     # checks, bumps the version in Cargo.toml/Cargo.lock, commits, tags
git show v0.3.0              # look at it
git push origin master v0.3.0
```

The workflow refuses a tag that differs from the `Cargo.toml` version or has no
`CHANGELOG.md` section, builds the static Linux agent, embeds it in a Windows build made
with `TENON_RELEASE=1` (only such builds check for updates by themselves), builds the
installer with Inno Setup and tests installing and uninstalling it on the runner, and
publishes the release. To rehearse without publishing, run the workflow by hand from the Actions
tab: the files are attached to the run.

## What a release contains

| File | For |
| --- | --- |
| `tenon-<v>-windows-x64.exe` | The program. Run it as is, or install it for the current user with `tenon-<v>-windows-x64.exe --install` (`%LOCALAPPDATA%\Programs\Tenon`, Start menu entry, "Installed apps" entry; no administrator rights). |
| `tenon-<v>-windows-x64-setup.exe` | Windows installer (Inno Setup, `packaging/windows/tenon.iss`). Per user, into the same folder as `--install`, no administrator rights; Start menu entry, optional desktop shortcut, uninstaller. It replaces the "Installed apps" entry of an earlier `--install`. The in-app updater updates both kinds of install. |
| `SHA256SUMS` | Checksums; the updater checks the download against them. |

## How installed copies update

Release builds ask the GitHub API for the latest release at start and every 12 hours.
A newer, non-draft, non-pre-release version opens a dialog with its notes, once per
version and run. **Update and restart** downloads `tenon-<v>-windows-x64.exe` with the
system's `curl`, checks it against `SHA256SUMS`, renames the running file to `.old`,
puts the new one in its place and starts it with `--updated`. The new process waits for
the old one to exit (so its settings are saved), deletes the `.old` file and updates the
version under "Installed apps". **Later** keeps an **Update** badge in the title bar that
opens the dialog again. Quick Launch (Ctrl+P) has **Check for updates** in every build.

- The updater only fetches files of this repository's releases, over HTTPS.
- `TENON_PRETEND_VERSION=0.0.1` makes a build act as that version, to try the flow
  against a published release.

## Troubleshooting a release

- *Tag does not match Cargo.toml*: delete the tag (`git push --delete origin vX`,
  `git tag -d vX`), fix, tag again. Never move a published tag.
- *A published file is wrong*: publish a new patch version. Installed copies trust the
  published files and their checksums.

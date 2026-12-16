# Releasing Tenon

Releases are GitHub Releases of `denizguzel/tenon`, built by GitHub Actions
(`.github/workflows/release.yml`) when a version tag is pushed. An ordinary commit
publishes nothing: `ci.yml` only checks.

## When to release

Tenon follows [Semantic Versioning](https://semver.org). While it is `0.x`:

- A minor bump (`0.3.0`) is for new features or changed behaviour.
- A patch bump (`0.2.1`) is for fixes only.
- Use a pre-release tag (`0.3.0-rc.1`) to try the files first. Pre-releases are never offered by the in-app updater.

## How

First add the version's section to `CHANGELOG.md`, and commit it.

- Heading: `## 0.3.0 — <date>`, then *New*, *Fixes* and *Notes* as needed: what users notice.
- That section becomes the release notes, which Tenon's update dialog shows.
- `scripts/changelog.sh 0.3.0` prints them.

```sh
scripts/release.sh 0.3.0     # checks, bumps the version in Cargo.toml/Cargo.lock, commits, tags
git show v0.3.0              # look at it
git push origin master v0.3.0
```

### What `release.yml` does

- Refuses a tag that differs from the `Cargo.toml` version or has no `CHANGELOG.md` section.
- Builds the static Linux agent.
- Embeds it in a Windows build made with `TENON_RELEASE=1` (only such builds check for updates by themselves).
- Builds the installer with Inno Setup, and tests installing and uninstalling it on the runner.
- Builds the Linux executable and its archive with `scripts/build-linux.sh` on the oldest Ubuntu runner, and tests `--install` and `--uninstall` in a scratch home.
- Publishes the release.

To rehearse without publishing, run the workflow by hand from the Actions tab. The files are attached to the run.

### macOS

macOS never holds anything up: it has workflows of its own, since GitHub's macOS runners are often short.

- The same tag starts `.github/workflows/release-macos.yml`:
  - Builds `Tenon.app` for Apple Silicon and Intel with `scripts/build-macos.sh --universal`.
  - Checks the bundle, its signature and the zip the updater unpacks.
  - Waits for `release.yml` to publish the release.
  - Then adds the zip and the disk image, and their lines in `SHA256SUMS`.
  - Until then the in-app updater on macOS does not offer the new version.
- `ci-macos.yml` is the macOS half of CI. `scripts/release.sh` waits only for `ci.yml`.
- `release-cache-macos.yml` keeps the macOS caches.
- A macOS job that no runner picked up is cancelled after about 15 minutes.
  - `macos-retry.yml` then reruns it, right away and then every hour for a week.
  - Jobs that failed or were cancelled by hand are left alone.
- To build a release's macOS files again, run "Release macOS" from the Actions tab with its tag (`gh workflow run release-macos.yml -f tag=v0.3.0`).

### The dependency cache

- The builds start from a cache of the compiled dependencies.
- A tag's run can only read caches saved on master, so `.github/workflows/release-cache.yml` builds them there:
  - When `Cargo.lock` changes (a release's own version bump does not count).
  - Every five days.
  - By hand from the Actions tab.
- Without the cache a release still works, only slower (about 15 minutes instead of 8).

## What a release contains

| File | For |
| --- | --- |
| `tenon-<v>-windows-x64.exe` | The program. Run it as is, or install it for the current user with `tenon-<v>-windows-x64.exe --install` (`%LOCALAPPDATA%\Programs\Tenon`, Start menu entry, "Installed apps" entry; no administrator rights). |
| `tenon-<v>-windows-x64-setup.exe` | Windows installer (Inno Setup, `packaging/windows/tenon.iss`). Per user, into the same folder as `--install`, no administrator rights; Start menu entry, optional desktop shortcut, uninstaller. It replaces the "Installed apps" entry of an earlier `--install`. The in-app updater updates both kinds of install. |
| `tenon-<v>-macos-universal.dmg` | macOS disk image: drag `Tenon.app` to Applications. |
| `tenon-<v>-macos-universal.zip` | The same `Tenon.app`, zipped with `ditto`; what the in-app updater downloads on macOS. |
| `tenon-<v>-linux-x64.tar.gz` | Linux (x86_64): the program, a README and the licenses. `./tenon --install` copies it to `~/.local/bin`, adds a desktop entry and the icon under `~/.local/share`; no root. |
| `tenon-<v>-linux-x64` | The same program alone; what the in-app updater downloads on Linux. |
| `tenon_<v>_amd64.deb` | Debian, Ubuntu, Mint (`scripts/package-linux.sh`): installs under `/usr`, depends on the libraries the program needs and adds Tenon's apt repository. |
| `tenon-<v>-1.x86_64.rpm` | Fedora, openSUSE: the same as an `.rpm`, signed, with the dnf and zypper repository. |
| `SHA256SUMS` | Checksums; the updater checks the download against them. |

## How installed copies update

### Linux packages

Installed from the `.deb` or `.rpm`, Tenon never updates itself (`update::package_managed`: it runs from `/usr`). The system's updater gets new versions from Tenon's package repositories.

- After a release is published, `release.yml` starts `pages.yml`.
  - It puts the release's packages into `https://denizguzel.github.io/tenon/apt` and `/rpm` with `scripts/ci/linux-repo.sh`.
  - They are signed with the `LINUX_REPO_GPG_KEY` secret (the "Tenon package signing" key).
  - Its public half is `site/public/tenon.asc`, which the packages carry too.
  - A new key would have to reach every installed copy by hand, so keep the backup of this one.
- The release also checks the Linux executable, the install script's library check and both packages on seven distributions in containers (`scripts/ci/check-linux-distro.sh`).

### Windows

- Release builds ask the GitHub API for the latest release at start and every 12 hours.
- A newer, non-draft, non-pre-release version opens a dialog with its notes, once per version and run.
- **Update and restart**:
  - Downloads `tenon-<v>-windows-x64.exe` with the system's `curl`.
  - Checks it against `SHA256SUMS`.
  - Renames the running file to `.old`, puts the new one in its place and starts it with `--updated`.
  - The new process waits for the old one to exit (so its settings are saved), deletes the `.old` file and updates the version under "Installed apps".
- **Later** keeps an **Update** badge in the title bar that opens the dialog again.
- Quick Launch (Ctrl+P) has **Check for updates** in every build.

### Other platforms and notes

- On macOS the updater:
  - Downloads `tenon-<v>-macos-universal.zip` and checks it.
  - Unpacks it with `ditto` next to the running `Tenon.app`.
  - Renames the running one to `Tenon.app.old`, moves the new bundle in, and starts it with `open -n … --args --updated`.
  - The new process removes `Tenon.app.old`.
  - A copy not running from an app bundle (a `cargo` build) is sent to the release page instead.
  - The folder holding `Tenon.app` must be writable by the user (it is for `/Applications` on an administrator account).
- On Linux the updater:
  - Downloads `tenon-<v>-linux-x64`, checks it, makes it executable and swaps it with the running file as on Windows.
  - The file must be writable by the user, which it is after `--install`.
  - The executable is linked against the system's libxcb and libxkbcommon and the C library of Ubuntu 22.04, so it runs on distributions of that age or newer.
- The updater only fetches files of this repository's releases, over HTTPS.
- `TENON_PRETEND_VERSION=0.0.1` makes a build act as that version, to try the flow against a published release.

## Troubleshooting a release

- *Tag does not match Cargo.toml*: delete the tag (`git push --delete origin vX`,
  `git tag -d vX`), fix, tag again. Never move a published tag.
- *A published file is wrong*: publish a new patch version. Installed copies trust the
  published files and their checksums.

## macOS signing

Without a certificate the app is signed ad hoc. macOS then blocks the downloaded disk
image's app the first time ("Apple could not verify…"): after that warning, System
Settings > Privacy & Security offers **Open Anyway** for it. Since macOS 15 this is the only
way; right click > Open no longer skips the check. Updates made by the app itself
are not quarantined and start without asking.

With an Apple Developer ID, set `TENON_SIGN_IDENTITY` ("Developer ID Application: …")
for `scripts/build-macos.sh` (in CI: import the certificate into a keychain first) and
notarize the disk image with `xcrun notarytool submit --wait` and `xcrun stapler staple`.
Not set up yet.

#!/bin/sh
# Installs the latest Tenon on macOS or Linux:
#
#   curl -fsSL https://denizguzel.github.io/tenon/install.sh | sh
#
# macOS: Tenon.app goes to /Applications (~/Applications if that is not writable) and
# starts. Files downloaded by curl carry no quarantine flag, so Gatekeeper does not stop
# the first start the way it does for the disk image downloaded in a browser.
# Linux (x86_64): `tenon --install`, which puts Tenon in ~/.local/bin and the
# application menu, without root.
# Every download is checked against the release's SHA256SUMS. TENON_VERSION=0.9.1 installs
# that version instead of the latest. Nothing needs administrator rights.
#
# Everything runs from main at the end, so a download cut short runs nothing.

set -eu

repo=denizguzel/tenon

say() {
    printf 'tenon: %s\n' "$*"
}

fail() {
    printf 'tenon: %s\n' "$*" >&2
    exit 1
}

need() {
    command -v "$1" >/dev/null 2>&1 || fail "$1 is needed but was not found"
}

# The version the release page redirects to, without the "v".
latest_version() {
    url=$(curl -fsSLI --proto '=https' -o /dev/null -w '%{url_effective}' \
        "https://github.com/$repo/releases/latest") || fail "could not reach GitHub"
    tag=${url##*/}
    case "$tag" in
        v[0-9]*) printf '%s\n' "${tag#v}" ;;
        *) fail "could not find the latest release (GitHub answered with $url)" ;;
    esac
}

download() {
    curl -fL --proto '=https' --progress-bar -o "$2" \
        "https://github.com/$repo/releases/download/v$version/$1" ||
        fail "could not download $1"
}

sha256() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | cut -d ' ' -f 1
    else
        shasum -a 256 "$1" | cut -d ' ' -f 1
    fi
}

# Downloads $1 of the release into the temporary folder and checks it.
fetch() {
    download "$1" "$tmp/$1"
    expected=$(awk -v name="$1" '$2 == name || $2 == "*" name { print $1 }' "$tmp/SHA256SUMS")
    [ -n "$expected" ] || fail "$1 is not listed in SHA256SUMS"
    [ "$(sha256 "$tmp/$1")" = "$expected" ] || fail "$1 does not match its checksum"
}

install_macos() {
    need ditto
    major=$(sw_vers -productVersion | cut -d . -f 1)
    [ "$major" -ge 11 ] || fail "Tenon needs macOS 11 or newer"
    if [ -w /Applications ]; then dest=/Applications; else dest=$HOME/Applications; fi
    if pgrep -f "$dest/Tenon.app/Contents/MacOS/tenon" >/dev/null 2>&1; then
        fail "Tenon is running; quit it first (or use Check for updates inside Tenon)"
    fi
    file=tenon-$version-macos-universal.zip
    say "downloading Tenon $version for macOS"
    fetch "$file"
    ditto -x -k "$tmp/$file" "$tmp/unpacked"
    [ -d "$tmp/unpacked/Tenon.app" ] || fail "$file holds no Tenon.app"
    mkdir -p "$dest"
    rm -rf "$dest/Tenon.app"
    ditto "$tmp/unpacked/Tenon.app" "$dest/Tenon.app"
    say "installed $dest/Tenon.app"
    open "$dest/Tenon.app"
}

install_linux() {
    [ "$(uname -m)" = x86_64 ] || fail "Tenon for Linux is built for x86_64 only, not $(uname -m)"
    file=tenon-$version-linux-x64
    say "downloading Tenon $version for Linux"
    fetch "$file"
    chmod +x "$tmp/$file"
    # Copies itself to ~/.local/bin, adds the menu entry and starts the installed copy,
    # which inherits this output: kept away from the terminal it would keep writing to.
    if ! "$tmp/$file" --install >"$tmp/install.log" 2>&1; then
        cat "$tmp/install.log" >&2
        fail "tenon --install failed"
    fi
    say "installed $HOME/.local/bin/tenon"
    case ":$PATH:" in
        *":$HOME/.local/bin:"*) ;;
        *) say "$HOME/.local/bin is not on your PATH; add it to start tenon from a terminal" ;;
    esac
}

main() {
    need curl
    case "$(uname -s)" in
        Darwin) os=macos ;;
        Linux) os=linux ;;
        *) fail "this script is for macOS and Linux; for Windows, get the installer from https://github.com/$repo/releases/latest" ;;
    esac
    version=${TENON_VERSION:-$(latest_version)}
    version=${version#v}
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    trap 'exit 1' INT TERM
    download SHA256SUMS "$tmp/SHA256SUMS"
    "install_$os"
}

main "$@"

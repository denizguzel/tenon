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

# The package manager, which names the packages below.
package_manager() {
    if command -v apt-get >/dev/null 2>&1; then echo apt
    elif command -v dnf >/dev/null 2>&1; then echo dnf
    elif command -v pacman >/dev/null 2>&1; then echo pacman
    elif command -v zypper >/dev/null 2>&1; then echo zypper
    fi
}

# The libraries the Linux executable needs that this system lacks, as the package names
# of its package manager; nothing when all are there (or ldd is missing to tell). The
# Vulkan loader is opened at run time rather than linked, so ldd cannot see it.
missing_packages() {
    command -v ldd >/dev/null 2>&1 || return 0
    libs=$(ldd "$1" 2>/dev/null | awk '/=> not found/ { print $1 }')
    if ! ldconfig -p 2>/dev/null | grep -q 'libvulkan\.so\.1 '; then
        command -v ldconfig >/dev/null 2>&1 && libs="$libs libvulkan.so.1"
    fi
    [ -n "$(printf %s "$libs" | tr -d ' ')" ] || return 0
    for lib in $libs; do
        case "$pm:$lib" in
            apt:libxkbcommon-x11.so.0 | zypper:libxkbcommon-x11.so.0) printf '%s\n' libxkbcommon-x11-0 ;;
            dnf:libxkbcommon-x11.so.0 | pacman:libxkbcommon-x11.so.0) printf '%s\n' libxkbcommon-x11 ;;
            apt:libxkbcommon.so.0 | zypper:libxkbcommon.so.0) printf '%s\n' libxkbcommon0 ;;
            dnf:libxkbcommon.so.0 | pacman:libxkbcommon.so.0) printf '%s\n' libxkbcommon ;;
            apt:libxcb.so.1 | zypper:libxcb.so.1) printf '%s\n' libxcb1 ;;
            dnf:libxcb.so.1 | pacman:libxcb.so.1) printf '%s\n' libxcb ;;
            apt:libvulkan.so.1 | zypper:libvulkan.so.1) printf '%s\n' libvulkan1 ;;
            dnf:libvulkan.so.1) printf '%s\n' vulkan-loader ;;
            pacman:libvulkan.so.1) printf '%s\n' vulkan-icd-loader ;;
            *) printf '%s\n' "$lib" ;;
        esac
    done
}

install_linux() {
    [ "$(uname -m)" = x86_64 ] || fail "Tenon for Linux is built for x86_64 only, not $(uname -m)"
    file=tenon-$version-linux-x64
    say "downloading Tenon $version for Linux"
    fetch "$file"
    chmod +x "$tmp/$file"
    # Built against glibc 2.35 (Ubuntu 22.04); older systems cannot load it at all.
    if command -v ldd >/dev/null 2>&1 && ldd "$tmp/$file" 2>&1 | grep -q "GLIBC_.* not found"; then
        fail "Tenon needs the GNU C library 2.35 or newer; this system has $(ldd --version 2>&1 | awk 'NR == 1 { print $NF }')"
    fi
    pm=$(package_manager)
    packages=$(missing_packages "$tmp/$file" | tr '\n' ' ' | sed 's/ $//')
    if [ -n "$packages" ]; then
        case "$pm" in
            apt) install="sudo apt-get install $packages" ;;
            dnf) install="sudo dnf install $packages" ;;
            pacman) install="sudo pacman -S $packages" ;;
            zypper) install="sudo zypper install $packages" ;;
            *) install= ;;
        esac
        if [ -n "$install" ]; then
            fail "Tenon needs libraries this system does not have yet. Install them, then run this again:
    $install"
        fi
        fail "Tenon needs these libraries, which this system does not have yet: $packages"
    fi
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

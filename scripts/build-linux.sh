#!/bin/sh
# Builds the Linux window and packs what a release publishes: the executable itself
# (what the updater downloads) and a tar.gz with it, a short README and the licenses
# (what people download).
# Usage: scripts/build-linux.sh [--out DIR]
#   --out DIR    where the files go (default target/linux).
# The executable needs the system's libxcb, libxkbcommon and a Vulkan driver at run time,
# and runs on distributions with the C library of the machine that built it or newer:
# releases are built on the oldest Ubuntu the runners offer.
# TENON_RELEASE=1 makes a release build that checks for updates by itself.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

out="$root/target/linux"
while [ $# -gt 0 ]; do
    case "$1" in
        --out) out=$2; shift 2 ;;
        *) echo "build-linux.sh: unknown argument $1" >&2; exit 2 ;;
    esac
done

case "$(uname -m)" in
    x86_64) arch=x64 ;;
    *) echo "build-linux.sh: releases are x86_64 only, this is $(uname -m)" >&2; exit 1 ;;
esac
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
name="tenon-$version-linux-$arch"

cargo build --locked --release -p tenon

mkdir -p "$out"
rm -rf "${out:?}/$name" "$out/$name.tar.gz"
cp target/release/tenon "$out/$name"
chmod 755 "$out/$name"

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/$name"
cp target/release/tenon "$stage/$name/tenon"
cp LICENSE THIRD_PARTY_LICENSES.md "$stage/$name/"
cat >"$stage/$name/README.txt" <<README
Tenon $version for Linux (x86_64)

Run it where it is:

    ./tenon

or install it for your user (no root needed):

    ./tenon --install

That copies it to ~/.local/bin/tenon, adds Tenon to your application menu and starts
it. Tenon then keeps itself up to date. To remove it again: tenon --uninstall

It needs git 2.34 or later, and a desktop with Wayland or X11 and a Vulkan driver. If
it says a library cannot be found, install these (most desktops have them already):

    Debian, Ubuntu:  sudo apt-get install libxkbcommon-x11-0 libvulkan1
    Fedora:          sudo dnf install libxkbcommon-x11 vulkan-loader
    Arch:            sudo pacman -S libxkbcommon-x11 vulkan-icd-loader
    openSUSE:        sudo zypper install libxkbcommon-x11-0 libvulkan1

https://github.com/denizguzel/tenon
README
tar -C "$stage" --owner=0 --group=0 -czf "$out/$name.tar.gz" "$name"
ls -l "$out/$name" "$out/$name.tar.gz"

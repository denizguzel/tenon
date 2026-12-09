#!/bin/sh
# Publishes Tenon to a release folder that installations update from (Preferences, "Update
# folder"; see crates/tenon/src/update.rs). Builds tenon.exe numbered by the commit count,
# copies it into FOLDER, then writes latest.json, so clients never see a manifest whose
# executable is missing.
#
# Usage: scripts/release.sh FOLDER   (a WSL path, e.g. /mnt/c/Releases/tenon or /mnt/z/tenon)
set -eu
cd "$(dirname "$0")/.."
folder=${1:?usage: scripts/release.sh FOLDER}

if [ -n "$(git status --porcelain)" ]; then
    echo "release.sh: commit or stash your changes first" >&2
    exit 1
fi
build=$(git rev-list --count HEAD)
version=$(cargo pkgid -p tenon | sed 's/.*[#@]//')

out=$(TENON_BUILD=$build scripts/build-windows.sh -p tenon | tail -n 1)
exe="${out#Windows binaries: }/tenon.exe"

mkdir -p "$folder"
cp "$exe" "$folder/tenon.exe.tmp"
mv -f "$folder/tenon.exe.tmp" "$folder/tenon.exe"
printf '{"version":"%s","build":%s}\n' "$version" "$build" >"$folder/latest.json.tmp"
mv -f "$folder/latest.json.tmp" "$folder/latest.json"
echo "Published Tenon $version (build $build) to $folder"

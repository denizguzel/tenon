#!/bin/sh
# Checks the Linux executable on one distribution, inside its container image (the
# release workflow runs it on several): install.sh must name exactly the packages it
# lacks, and once they are installed the executable must load and read a repository.
# With --package DIR it installs the release's .deb or .rpm from DIR instead, which must
# bring every library itself and set up Tenon's package repository.
# Usage: scripts/ci/check-linux-distro.sh EXECUTABLE | --package DIR
set -eu
export DEBIAN_FRONTEND=noninteractive

if [ "$1" = --package ]; then
    package_dir=$(realpath "$2")
    exe=/usr/bin/tenon
else
    package_dir=
    exe=$(realpath "$1")
    # Artifacts lose the executable bit.
    chmod +x "$exe"
fi
root=$(cd "$(dirname "$0")/../.." && pwd)

# Distribution mirrors time out now and then (zypper then finds no package at all), so
# package manager calls get a few tries before the check fails.
retry() {
    for attempt in 1 2 3; do
        if "$@"; then return 0; fi
        [ "$attempt" = 3 ] || { echo "attempt $attempt failed, retrying: $*" >&2; sleep 15; }
    done
    return 1
}

# git (the tests' repository) and what install.sh itself uses, but not the libraries.
if command -v apt-get >/dev/null 2>&1; then
    retry apt-get update -qq && retry apt-get install -y -qq git >/dev/null
elif command -v dnf >/dev/null 2>&1; then
    retry dnf install -y -q git-core gawk findutils >/dev/null
elif command -v pacman >/dev/null 2>&1; then
    retry pacman -Sy --noconfirm --needed git >/dev/null
elif command -v zypper >/dev/null 2>&1; then
    retry zypper -q -n install git-core gawk >/dev/null
fi

console() {
    # The console view needs no display: the executable starts and reads a repository.
    repo=$(mktemp -d)
    git -C "$repo" init -q
    git -C "$repo" -c user.name=CI -c user.email=ci@tenon.invalid commit -q --allow-empty -m first
    status=$(cd "$repo" && timeout 10 "$exe" --console . || true)
    echo "$status"
    [ -n "$status" ] || { echo "the console view printed nothing" >&2; exit 1; }
}

if [ -n "$package_dir" ]; then
    if command -v apt-get >/dev/null 2>&1; then
        retry apt-get install -y -qq "$package_dir"/tenon_*.deb >/dev/null
        repo_file=/etc/apt/sources.list.d/tenon.sources
    elif command -v dnf >/dev/null 2>&1; then
        retry dnf install -y -q "$package_dir"/tenon-*.rpm >/dev/null
        repo_file=/etc/yum.repos.d/tenon.repo
    elif command -v zypper >/dev/null 2>&1; then
        retry zypper -q -n --no-gpg-checks install --allow-unsigned-rpm "$package_dir"/tenon-*.rpm >/dev/null
        repo_file=/etc/zypp/repos.d/tenon.repo
    else
        echo "no package for this distribution" >&2; exit 1
    fi
    test -f "$repo_file" || { echo "the package did not add $repo_file" >&2; exit 1; }
    test -f /usr/share/applications/tenon.desktop
    if ldd "$exe" | grep "not found"; then exit 1; fi
    console
    exit 0
fi

# install.sh's functions, without running its main.
sed '$d' "$root/site/public/install.sh" >/tmp/install-functions.sh
# shellcheck disable=SC1091
. /tmp/install-functions.sh

pm=$(package_manager)
packages=$(missing_packages "$exe" | tr '\n' ' ')
echo "package manager: $pm; missing: ${packages:-nothing}"
if [ -n "$packages" ]; then
    case "$pm" in
        apt) retry apt-get install -y -qq $packages >/dev/null ;;
        dnf) retry dnf install -y -q $packages >/dev/null ;;
        pacman) retry pacman -S --noconfirm --needed $packages >/dev/null ;;
        zypper) retry zypper -q -n install $packages >/dev/null ;;
        *) echo "no package manager to install: $packages" >&2; exit 1 ;;
    esac
fi

left=$(missing_packages "$exe" | tr '\n' ' ')
[ -z "$left" ] || { echo "still missing after installing: $left" >&2; exit 1; }
if ldd "$exe" | grep "not found"; then exit 1; fi

console

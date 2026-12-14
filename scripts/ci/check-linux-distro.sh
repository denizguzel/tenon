#!/bin/sh
# Checks the Linux executable on one distribution, inside its container image (the
# release workflow runs it on several): install.sh must name exactly the packages it
# lacks, and once they are installed the executable must load and read a repository.
# Usage: scripts/ci/check-linux-distro.sh EXECUTABLE
set -eu

exe=$(realpath "$1")
root=$(cd "$(dirname "$0")/../.." && pwd)

# git (the tests' repository) and what install.sh itself uses, but not the libraries.
if command -v apt-get >/dev/null 2>&1; then
    apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq git >/dev/null
elif command -v dnf >/dev/null 2>&1; then
    dnf install -y -q git-core gawk findutils >/dev/null
elif command -v pacman >/dev/null 2>&1; then
    pacman -Sy --noconfirm --needed git >/dev/null
elif command -v zypper >/dev/null 2>&1; then
    zypper -q -n install git-core gawk >/dev/null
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
        apt) DEBIAN_FRONTEND=noninteractive apt-get install -y -qq $packages >/dev/null ;;
        dnf) dnf install -y -q $packages >/dev/null ;;
        pacman) pacman -S --noconfirm --needed $packages >/dev/null ;;
        zypper) zypper -q -n install $packages >/dev/null ;;
        *) echo "no package manager to install: $packages" >&2; exit 1 ;;
    esac
fi

left=$(missing_packages "$exe" | tr '\n' ' ')
[ -z "$left" ] || { echo "still missing after installing: $left" >&2; exit 1; }
if ldd "$exe" | grep "not found"; then exit 1; fi

# The console view needs no display: the executable starts and reads a repository.
repo=$(mktemp -d)
git -C "$repo" init -q
git -C "$repo" -c user.name=CI -c user.email=ci@tenon.invalid commit -q --allow-empty -m first
status=$(cd "$repo" && timeout 10 "$exe" --console . || true)
echo "$status"
[ -n "$status" ] || { echo "the console view printed nothing" >&2; exit 1; }

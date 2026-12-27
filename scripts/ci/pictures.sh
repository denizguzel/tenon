#!/bin/sh
# Takes the pictures of the README and the website on a Windows runner, in its WSL: what
# scripts/video/make.sh does on a development machine, after setting up a new Ubuntu.
# .github/workflows/media.yml runs it as root.
# Usage: scripts/ci/pictures.sh CHECKOUT OUT [videos]
#   CHECKOUT: the checkout on the Windows disk; it is cloned to the Linux one.
#   OUT: gets the files that are new, with their paths in the repository.
#   videos: records the site's videos too.
set -eu
checkout=$1 out=$2 videos=${3:-}
export DEBIAN_FRONTEND=noninteractive
apt-get update -q
apt-get install -y -q build-essential curl ffmpeg git musl-tools python3 >/dev/null
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y -q --default-toolchain none
curl --proto '=https' --tlsv1.2 -LsSf https://astral.sh/uv/install.sh | sh
export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"

# The checkout belongs to the runner's Windows user.
git config --global --add safe.directory '*'
git config --global init.defaultBranch master
git config --global advice.detachedHead false
git clone -q "$checkout" "$HOME/tenon"
cd "$HOME/tenon"

names="shots gif"
[ -z "$videos" ] || names="$names hero tour sprites"
for name in $names; do
    echo "== $name"
    # The window's log says why it did not start or stopped.
    scripts/video/make.sh "$name" || { tail -n 50 "$HOME/.cache/tenon/dev-windows.log" >&2; exit 1; }
done

uv run -q --no-project --with pillow python scripts/video/keep_same.py

git ls-files --modified --others --exclude-standard -- docs/images site/public/media | while read -r file; do
    mkdir -p "$out/$(dirname "$file")"
    cp "$file" "$out/$file"
    echo "took $file"
done

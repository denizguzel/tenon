#!/bin/sh
# Prepares a release: checks, bumps the version, commits and tags. It never pushes; the
# last line printed is the command that starts the release (see RELEASING.md).
#
#   scripts/release.sh 0.3.0        a release
#   scripts/release.sh 0.3.0-rc.1   a pre-release
set -eu
v="${1:?usage: scripts/release.sh X.Y.Z[-rc.N]}"
v="${v#v}"
case "$v" in
  [0-9]*.[0-9]*.[0-9]*) ;;
  *) echo "not a version: $v" >&2; exit 1 ;;
esac
cd "$(dirname "$0")/.."
branch=$(git rev-parse --abbrev-ref HEAD)
[ "$branch" = master ] || { echo "release from master, not $branch" >&2; exit 1; }
[ -z "$(git status --porcelain)" ] || { echo "commit or stash your changes first" >&2; exit 1; }
if git rev-parse -q --verify "refs/tags/v$v" >/dev/null; then
  echo "tag v$v already exists" >&2
  exit 1
fi
# The release notes come from CHANGELOG.md: write them first.
scripts/changelog.sh "$v" >/dev/null

echo "== checks"
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

echo "== version $v"
current=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
if [ "$current" != "$v" ]; then
  sed -i "0,/^version = \".*\"/s//version = \"$v\"/" Cargo.toml
  cargo update --workspace --offline >/dev/null 2>&1 || cargo update --workspace >/dev/null
  git commit -m "Release v$v" -- Cargo.toml Cargo.lock
fi
git tag -a "v$v" -m "Tenon $v"

echo
echo "Ready. Review with: git show v$v"
echo "Start the release:  git push origin master v$v"

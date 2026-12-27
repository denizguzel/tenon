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

# The checks above run where this script runs (the window is not built on Linux); CI
# also checks Windows and macOS. HEAD must be on GitHub and covered by a green CI run: the last one on master,
# with only documentation, pictures and videos changed since (CI does not run for the
# commits of media.yml).
echo "== CI"
head=$(git rev-parse HEAD)
git fetch -q origin master
if [ "$(git rev-parse origin/master)" != "$head" ]; then
  echo "push master first: CI checks what is on GitHub" >&2
  exit 1
fi
green=$(gh run list --workflow ci.yml --branch master --status success -L 1 --json headSha --jq '.[0].headSha // ""')
if [ -z "$green" ] || ! git merge-base --is-ancestor "$green" "$head"; then
  echo "no green CI run on master leads to $head" >&2
  exit 1
fi
unchecked=$(git diff --name-only "$green" "$head" | grep -v -E '\.md$|^docs/|^site/public/media/|^LICENSE' || true)
if [ -n "$unchecked" ]; then
  echo "CI has not passed for ${head%"${head#???????}"} yet (last green: ${green%"${green#???????}"})." >&2
  echo "Changed since: $(echo "$unchecked" | tr '\n' ' ')" >&2
  echo "Wait for it: gh run watch \$(gh run list --workflow ci.yml -L 1 --json databaseId --jq '.[0].databaseId')" >&2
  exit 1
fi
echo "CI passed for ${green%"${green#???????}"}"

echo "== version $v"
current=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
if [ "$current" != "$v" ]; then
  # The first `version = "…"` line, the workspace's; perl -pi works on Linux and macOS.
  V="$v" perl -pi -e 's/^version = ".*"/version = "$ENV{V}"/ if !$done && /^version = / && ($done = 1)' Cargo.toml
  cargo update --workspace --offline >/dev/null 2>&1 || cargo update --workspace >/dev/null
  git commit -m "Release v$v" -- Cargo.toml Cargo.lock
fi
git tag -a "v$v" -m "Tenon $v"

echo
echo "Ready. Review with: git show v$v"
echo "Start the release:  git push origin master v$v"

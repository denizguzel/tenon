#!/bin/sh
# Creates the repositories the demo videos are recorded in, under DIR (default
# /tmp/tenon-video/repos), replacing what is there:
# - bat: github.com/sharkdp/bat at a fixed commit, for a real history graph; pushes go
#   to remotes/bat.git next to it.
# - lighthouse: a small project by three made-up people with uncommitted changes to an
#   image, a lockfile and a notebook, for the previews.
# - conflict: in the middle of a merge whose two sides changed the same lines.
# - rebase: a branch with fixup commits, for interactive rebase.
# Every commit made here uses made-up names and example.com addresses.
# Usage: scripts/video/demo-repos.sh [DIR]
set -eu
here=$(cd "$(dirname "$0")" && pwd)
dir=${1:-/tmp/tenon-video/repos}
BAT_COMMIT=2022c8887a67eaec0317610254161a78a94e1090
py() { uv run -q --with pillow python "$@"; }

mkdir -p "$dir"
cd "$dir"

# Commits as one of the made-up people: as NAME EMAIL MESSAGE [git commit args...]
as() {
    name=$1 email=$2 message=$3
    shift 3
    GIT_AUTHOR_NAME="$name" GIT_AUTHOR_EMAIL="$email" GIT_COMMITTER_NAME="$name" \
        GIT_COMMITTER_EMAIL="$email" git commit -q -m "$message" "$@"
}
ADA="Ada Stone"; ADA_MAIL=ada@example.com
BEN="Ben Okafor"; BEN_MAIL=ben@example.com
MIRA="Mira Chen"; MIRA_MAIL=mira@example.com
identity() { git config user.name "$ADA"; git config user.email "$ADA_MAIL"; }

# bat: cloned once, then reset to the fixed commit.
if [ ! -d bat/.git ]; then
    git clone -q https://github.com/sharkdp/bat.git bat
fi
(cd bat
 git fetch -q origin "$BAT_COMMIT" 2>/dev/null || true
 git checkout -q -f -B master "$BAT_COMMIT"
 git clean -qfdx
 identity
 # Up to date with origin, and pushes go to a local copy instead of GitHub.
 git update-ref refs/remotes/origin/master HEAD
 rm -rf ../remotes/bat.git && git clone -q --bare --shared . ../remotes/bat.git
 git config remote.origin.pushurl "$dir/remotes/bat.git")

# lighthouse
rm -rf lighthouse && mkdir -p lighthouse/src lighthouse/assets lighthouse/analysis && cd lighthouse
git init -q -b main && identity
c() { echo "$4" >> "src/$3"; git add -A; as "$1" "$2" "$4"; }
c "$ADA" $ADA_MAIL lib.rs "Set up the workspace"
c "$ADA" $ADA_MAIL parser.rs "Add the parser module"
c "$ADA" $ADA_MAIL parser.rs "Parse nested blocks"
c "$BEN" $BEN_MAIL main.rs "Add the CLI entry point"
c "$BEN" $BEN_MAIL main.rs "Read options from the environment"
c "$MIRA" $MIRA_MAIL docs.md "Document the configuration file"
c "$ADA" $ADA_MAIL parser.rs "Report parse errors with line numbers"
c "$ADA" $ADA_MAIL tests.rs "Cover the parser with tests"
git tag v0.1.0
c "$MIRA" $MIRA_MAIL README.md "Add a quick start to the README"
c "$BEN" $BEN_MAIL main.rs "Add --json output"
c "$BEN" $BEN_MAIL main.rs "Add shell completions"
py "$here/fixtures/banner.py" assets/banner.png 1
cp "$here/fixtures/Cargo.before.lock" Cargo.lock
py "$here/fixtures/notebook.py" analysis/startup.ipynb 1
git add -A && as "$MIRA" $MIRA_MAIL "Banner, lockfile and startup notebook"
git tag v0.2.0
# The uncommitted changes the previews show.
py "$here/fixtures/banner.py" assets/banner.png 2
cp "$here/fixtures/Cargo.after.lock" Cargo.lock
py "$here/fixtures/notebook.py" analysis/startup.ipynb 2
cd ..

# conflict: both sides changed how the pager is chosen.
rm -rf conflict && mkdir -p conflict/src && cd conflict
git init -q -b main && identity
cat > src/pager.rs <<'EOF'
/// Picks the pager to show long output with.
pub fn pager(config: &Config) -> Pager {
    let command = config.pager.as_deref().unwrap_or("less");
    let quit_if_one_screen = false;
    let wrap = Wrap::Character;
    Pager::new(command)
        .quit_if_one_screen(quit_if_one_screen)
        .wrap(wrap)
}
EOF
git add -A && as "$ADA" $ADA_MAIL "Choose the pager from the config"
git checkout -q -b feature/short-output
sed -i 's/let quit_if_one_screen = false;/let quit_if_one_screen = config.short_output;/' src/pager.rs
sed -i 's/let wrap = Wrap::Character;/let wrap = Wrap::Word;/' src/pager.rs
git commit -qam "Quit the pager when the output is short" --author="$BEN <$BEN_MAIL>"
git checkout -q main
sed -i 's/let quit_if_one_screen = false;/let quit_if_one_screen = !config.interactive;/' src/pager.rs
git commit -qam "Keep the pager open in interactive sessions" --author="$MIRA <$MIRA_MAIL>"
git merge -q feature/short-output >/dev/null 2>&1 || true
cd ..

# rebase: a branch to tidy up before merging.
rm -rf rebase && mkdir -p rebase/src && cd rebase
git init -q -b main && identity
echo "pub fn fetch() {}" > src/net.rs && git add -A && as "$ADA" $ADA_MAIL "Add the network module"
git checkout -q -b feature/retry
echo "pub fn retry() {}" >> src/net.rs && git add -A && as "$ADA" $ADA_MAIL "Retry failed requests"
echo 'pub fn debug() { dbg!("here"); }' > src/debug.rs && git add -A && as "$ADA" $ADA_MAIL "WIP"
sed -i 's/retry()/retry(times: u32)/' src/net.rs && git add -A && as "$ADA" $ADA_MAIL "fixup! Retry failed requests"
echo "pub fn backoff() {}" >> src/net.rs && git add -A && as "$ADA" $ADA_MAIL "Back off between retries"
echo "#[test] fn retries() {}" > src/tests.rs && git add -A && as "$ADA" $ADA_MAIL "Test the retries"
cd ..

echo "demo repositories in $dir: bat lighthouse conflict rebase"

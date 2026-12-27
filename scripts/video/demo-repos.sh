#!/bin/sh
# Creates the repositories the demo videos are recorded in, under DIR (default
# /tmp/tenon-video/repos), replacing what is there:
# - bat: github.com/sharkdp/bat at a fixed commit, for a real history graph; pushes go
#   to remotes/bat.git next to it.
# - lighthouse: a small project by three made-up people with uncommitted changes to an
#   image, a lockfile and a notebook, for the previews; two branches at work in worktrees
#   next to it (lighthouse-json, lighthouse-locale), for the Worktrees overview; and a
#   branch to merge that conflicts in one file. Its origin is remotes/lighthouse.git.
# - conflict: in the middle of a merge whose two sides changed the same lines.
# - rebase: a pushed branch with fixup commits, for interactive rebase and the force push
#   after it.
# Every commit made here uses made-up names and example.com addresses. They are a minute
# apart, so their order in the history is always the same, and the last commits and fetches
# are two hours old, so pictures say the same however long the window takes to build.
# Usage: scripts/video/demo-repos.sh [DIR]
set -eu
here=$(cd "$(dirname "$0")" && pwd)
dir=${1:-/tmp/tenon-video/repos}
BAT_COMMIT=2022c8887a67eaec0317610254161a78a94e1090
py() { uv run -q --with pillow python "$@"; }

mkdir -p "$dir/remotes"
cd "$dir"

now=$(date +%s)
# Commits as one of the made-up people: as NAME EMAIL MESSAGE [git commit args...]
as() {
    name=$1 email=$2 message=$3
    shift 3
    # The worktrees of a repository count the same commits.
    when="@$((now - 9000 + 60 * $(git rev-list --all --count))) +0000"
    GIT_AUTHOR_NAME="$name" GIT_AUTHOR_EMAIL="$email" GIT_COMMITTER_NAME="$name" \
        GIT_COMMITTER_EMAIL="$email" GIT_AUTHOR_DATE="$when" GIT_COMMITTER_DATE="$when" \
        git commit -q -m "$message" "$@"
}
ADA="Ada Stone"; ADA_MAIL=ada@example.com
BEN="Ben Okafor"; BEN_MAIL=ben@example.com
MIRA="Mira Chen"; MIRA_MAIL=mira@example.com
# The repository's origin: a bare copy of what it holds now, in remotes/.
origin() {
    rm -rf "../remotes/$1.git" && git clone -q --bare . "../remotes/$1.git"
    git remote add origin "$dir/remotes/$1.git" && git fetch -q origin
    for branch in $(git for-each-ref --format='%(refname:short)' refs/heads); do
        git branch -q -u "origin/$branch" "$branch"
    done
}
identity() { git config user.name "$ADA"; git config user.email "$ADA_MAIL"; }

# bat: cloned once, then reset to the fixed commit.
make_bat() {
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
}

# lighthouse
make_lighthouse() {
rm -rf lighthouse lighthouse-json lighthouse-locale
mkdir -p lighthouse/src lighthouse/assets lighthouse/analysis && cd lighthouse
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
py "$here/fixtures/spritesheet.py" assets/hero_run.png 1
python3 "$here/fixtures/aseprite.py" assets/beacon.aseprite 1
cp "$here/fixtures/Cargo.before.lock" Cargo.lock
py "$here/fixtures/notebook.py" analysis/startup.ipynb 1
git add -A && as "$MIRA" $MIRA_MAIL "Banner, sprites, lockfile and startup notebook"
git tag v0.2.0
origin lighthouse
# A branch to merge: it changes the parser, as main does afterwards.
git checkout -q -b feature/streaming
c "$BEN" $BEN_MAIL stream.rs "Read the input in chunks"
c "$BEN" $BEN_MAIL stream.rs "Stream large files through the parser"
sed -i '1s/.*/Add the streaming parser/' src/parser.rs
c "$BEN" $BEN_MAIL tests.rs "Cover streaming with tests"
git push -q -u origin feature/streaming
git checkout -q main
sed -i '1s/.*/Add the parser module with spans/' src/parser.rs
c "$ADA" $ADA_MAIL docs.md "Keep spans in parse results"
# Two worktrees, as left by people or coding agents working side by side.
git worktree add -q -b feature/json-schema ../lighthouse-json
git worktree add -q -b fix/locale-numbers ../lighthouse-locale
(cd ../lighthouse-json
 git push -q -u origin feature/json-schema
 c "$MIRA" $MIRA_MAIL schema.rs "Generate a JSON schema for the options"
 c "$MIRA" $MIRA_MAIL schema.rs "Validate the configuration against the schema"
 seq -f "Explain validation error %g" 38 >> src/schema.rs
 echo "Schema tests" > src/schema_tests.rs)
(cd ../lighthouse-locale
 git push -q -u origin fix/locale-numbers
 c "$BEN" $BEN_MAIL parser.rs "Parse numbers with a decimal comma"
 seq -f "Locale test %g" 14 >> src/tests.rs)
# The uncommitted changes the previews show.
py "$here/fixtures/banner.py" assets/banner.png 2
py "$here/fixtures/spritesheet.py" assets/hero_run.png 2
python3 "$here/fixtures/aseprite.py" assets/beacon.aseprite 2
cp "$here/fixtures/Cargo.after.lock" Cargo.lock
py "$here/fixtures/notebook.py" analysis/startup.ipynb 2
}

# conflict: both sides changed how the pager is chosen.
make_conflict() {
rm -rf conflict && mkdir -p conflict/src && cd conflict
git init -q -b main && identity
git config merge.conflictStyle merge # whatever the user's own git does
cat > src/pager.rs <<'EOF'
use crate::config::{Config, Wrap};

/// The program long output goes through.
#[derive(Debug, Clone, PartialEq)]
pub struct Pager {
    command: String,
    quit: bool,
    wrap: Wrap,
}

/// Picks the pager for long output.
pub fn pager(cfg: &Config) -> Pager {
    let command = cfg.pager();
    let quit = false;
    let wrap = Wrap::Character;
    Pager::new(command)
        .quit(quit)
        .wrap(wrap)
}

impl Pager {
    /// The arguments it starts with.
    pub fn args(&self) -> Vec<&str> {
        let mut args = vec!["-R"];
        if self.quit {
            args.push("-F");
        }
        if self.wrap == Wrap::Never {
            args.push("-S");
        }
        args
    }
}
EOF
git add -A && as "$ADA" $ADA_MAIL "Choose the pager from the config"
git checkout -q -b feature/short-output
sed -i 's/let quit = false;/let quit = cfg.short_output;/' src/pager.rs
sed -i 's/let wrap = Wrap::Character;/let wrap = Wrap::Word;/' src/pager.rs
git commit -qam "Quit the pager when the output is short" --author="$BEN <$BEN_MAIL>"
git checkout -q main
sed -i 's/let quit = false;/let quit = !cfg.interactive;/' src/pager.rs
git commit -qam "Keep the pager open in interactive sessions" --author="$MIRA <$MIRA_MAIL>"
origin conflict
git merge -q feature/short-output >/dev/null 2>&1 || true
}

# rebase: a branch to tidy up before merging.
make_rebase() {
rm -rf rebase && mkdir -p rebase/src && cd rebase
git init -q -b main && identity
echo "pub fn fetch() {}" > src/net.rs && git add -A && as "$ADA" $ADA_MAIL "Add the network module"
git checkout -q -b feature/retry
echo "pub fn retry() {}" >> src/net.rs && git add -A && as "$ADA" $ADA_MAIL "Retry failed requests"
echo 'pub fn debug() { dbg!("here"); }' > src/debug.rs && git add -A && as "$ADA" $ADA_MAIL "WIP"
sed -i 's/retry()/retry(times: u32)/' src/net.rs && git add -A && as "$ADA" $ADA_MAIL "fixup! Retry failed requests"
echo "pub fn backoff() {}" >> src/net.rs && git add -A && as "$ADA" $ADA_MAIL "Back off between retries"
echo "#[test] fn retries() {}" > src/tests.rs && git add -A && as "$ADA" $ADA_MAIL "Test the retries"
origin rebase
}

# Each in a shell of its own, side by side.
pids=""
for name in bat lighthouse conflict rebase; do
    ("make_$name") &
    pids="$pids $!"
done
for pid in $pids; do wait "$pid"; done
touch -d "@$((now - 7500))" ./*/.git/FETCH_HEAD

echo "demo repositories in $dir: bat lighthouse conflict rebase"

#!/bin/sh
# Creates a repository with staged, unstaged, deleted and untracked changes, for trying
# Local Changes. Usage: scripts/dev/mk-scratch.sh [DIR]  (default /tmp/tenon-tools/scratch-repo)
set -e
dir=${1:-/tmp/tenon-tools/scratch-repo}
rm -rf "$dir"
mkdir -p "$dir/src/ui" "$dir/docs"
cd "$dir"
git init -q -b main
git config user.email a@b.c
git config user.name T
seq 1 60 | sed 's/^/line /' > src/main.rs
seq 1 30 | sed 's/^/fn f/;s/$/() {}/' > src/ui/view.rs
echo "# readme" > README.md
echo doc > docs/guide.md
printf 'a\nb\n' > old.txt
git add .
git commit -qm "First commit" -m "Body of the first commit"
# perl -pi rather than sed -i, whose syntax differs between GNU (Linux) and BSD (macOS).
perl -pi -e 's/.*/changed line 3/ if $. == 3; s/.*/changed 20\nextra 20/ if $. == 20; $_ = "" if $. == 50' src/main.rs
perl -pi -e 's/.*/fn changed() {}/ if $. == 10' src/ui/view.rs
echo more >> README.md
git rm -q old.txt
echo new > untracked.txt
git add README.md src/ui/view.rs
echo more2 >> README.md
echo tail >> src/ui/view.rs
git status --short

#!/bin/sh
# Creates a repository in the middle of a merge with content, delete/modify and binary
# conflicts, for trying the conflict editor.
# Usage: scripts/dev/mk-conflict.sh [DIR]  (default /tmp/tenon-tools/conflict-repo)
set -e
dir=${1:-/tmp/tenon-tools/conflict-repo}
rm -rf "$dir"
mkdir -p "$dir"
cd "$dir"
git init -q -b main
git config user.email a@b.c
git config user.name T
seq 1 40 | sed 's/^/line /' > app.txt
echo gone > deleted.txt
printf 'x\n' > ok.txt
printf '\000\001bin' > blob.bin
git add .
git commit -qm base
git checkout -q -b feature
# perl -pi rather than sed -i, whose syntax differs between GNU (Linux) and BSD (macOS).
perl -pi -e 's/.*/feature five/ if $. == 5; s/.*/feature thirty/ if $. == 30; s/.*/feature 35/ if $. == 35' app.txt
echo feature >> deleted.txt
printf '\000\002feat' > blob.bin
git commit -qam feature
git checkout -q main
perl -pi -e 's/.*/main five/ if $. == 5; s/.*/main thirty/ if $. == 30; s/.*/main 35/ if $. == 35' app.txt
git rm -q deleted.txt
printf '\000\003main' > blob.bin
git commit -qam main
git merge feature || true
git status --short

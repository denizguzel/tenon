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
sed -i '5s/.*/feature five/;30s/.*/feature thirty/;35s/.*/feature 35/' app.txt
echo feature >> deleted.txt
printf '\000\002feat' > blob.bin
git commit -qam feature
git checkout -q main
sed -i '5s/.*/main five/;30s/.*/main thirty/;35s/.*/main 35/' app.txt
git rm -q deleted.txt
printf '\000\003main' > blob.bin
git commit -qam main
git merge feature || true
git status --short

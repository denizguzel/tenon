#!/bin/sh
# Builds tenon.exe (release) for the checkout containing the current directory, starts it
# (optionally with a repository path), waits, and saves a screenshot.
# Usage: scripts/dev/run-tenon.sh OUT.png [REPO_PATH] [SECONDS]
#   REPO_PATH as Windows sees it, e.g. '\\wsl.localhost\Ubuntu\home\me\repo'.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
out=$1
repo=${2:-}
wait=${3:-6}
root=$(git rev-parse --show-toplevel)
main=$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")
profile=$(cmd.exe /c 'echo %USERPROFILE%' 2>/dev/null | tr -d '\r')
target_dir="$profile\\.cache\\tenon\\target"
[ "$root" = "$main" ] || target_dir="$profile\\.cache\\tenon\\target-$(basename "$root")"
command -v musl-gcc >/dev/null 2>&1 ||
    export CC_x86_64_unknown_linux_musl="$main/scripts/musl-gcc.sh"
(cd "$main" && cargo build -q --release -p tenon-agent --target x86_64-unknown-linux-musl)
taskkill.exe /IM tenon.exe /F >/dev/null 2>&1 || true
"$here/wincargo.sh" build --release -p tenon --message-format short 2>&1 |
    grep -E "^error|error\[" || true
exe="$target_dir\\release\\tenon.exe"
if [ -n "$repo" ]; then
    powershell.exe -NoProfile -Command "Start-Process -FilePath '$exe' -ArgumentList '$repo'"
else
    powershell.exe -NoProfile -Command "Start-Process -FilePath '$exe'"
fi
sleep "$wait"
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$(wslpath -w "$here/shot.ps1")" \
    -Name tenon -Out "$(wslpath -w "$out")"

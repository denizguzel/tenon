#!/bin/sh
# Builds the window for the checkout containing the current directory, starts it (optionally
# with a repository path) and saves a screenshot once it is up. Made for a fast edit-and-look
# loop (a one-file change: about 5 s from here to the screenshot):
# - The sources are mirrored to the Windows disk (%USERPROFILE%\.cache\tenon\src) and built
#   there with the `windev` profile: the workspace unoptimized and incremental, dependencies
#   optimized once. Reading them over 9P would be slower.
# - The WSL agent is not embedded: the window runs the Linux build directly
#   (TENON_WSL_AGENT), so nothing is installed into ~/.local/share/tenon, where the
#   installed app keeps its agent.
# - It runs as tenon-dev.exe with settings and logs in %USERPROFILE%\.cache\tenon\dev-config
#   (seeded once from the installed app's settings), so an installed Tenon keeps running
#   untouched. The window opens maximized. Its title is "Tenon Dev", an amber line runs
#   along its top and the title bar's dev badge shows the branch and commit it was built
#   from (TENON_DEV_BRANCH, TENON_DEV_COMMIT; * after the commit for uncommitted changes).
#   shot.ps1 looks for tenon-dev by default.
# - It is built with the `automation` feature and listens on a loopback port (written to
#   dev-config\automation-port), which scripts/dev/input.sh drives; the screenshot is
#   taken through it too.
# - It is started with PowerShell, which also moves it to the secondary monitor and
#   maximizes it. Without powershell.exe (or with TENON_DEV_NO_POWERSHELL=1) cmd.exe starts
#   it instead, where its settings last left it.
# Usage: scripts/dev/run-tenon.sh OUT.png [REPO_PATH] [SETTLE_MS]
#   REPO_PATH as Windows sees it, e.g. '\\wsl.localhost\Ubuntu\home\me\repo'.
#   SETTLE_MS: how long to wait after the window appears before the screenshot (1500).
#   TENON_PRETEND_VERSION, when set here, reaches the window: it then offers the releases
#   newer than that version, to look at the update dialog.
#   TENON_DEV_CONFIG names another settings folder under %USERPROFILE%\.cache\tenon
#   (default dev-config); the automation port file stays in dev-config for input.sh.
#   TENON_DEV_RELEASE_LOOK=1 builds it like a release (TENON_RELEASE): no amber line, no
#   dev badge, the title "Tenon", automatic update checks. scripts/video uses both.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
out=$1
repo=${2:-}
settle=${3:-1500}
root=$(git rev-parse --show-toplevel)
main=$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")
profile=$(cmd.exe /c 'echo %USERPROFILE%' 2>/dev/null | tr -d '\r')
suffix=""
[ "$root" = "$main" ] || suffix="-$(basename "$root")"
cache="$(wslpath "$profile")/.cache/tenon"
mirror="$cache/src$suffix"
target_dir="$profile\\.cache\\tenon\\target$suffix"
cargo_exe=${CARGO_EXE:-$(wslpath "$profile")/.cargo/bin/cargo.exe}
log=$(mktemp)
trap 'rm -f "$log"' EXIT

# The Linux agent, in parallel with the Windows build.
command -v musl-gcc >/dev/null 2>&1 ||
    export CC_x86_64_unknown_linux_musl="$main/scripts/musl-gcc.sh"
(cd "$root" && cargo build -q --release -p tenon-agent --target x86_64-unknown-linux-musl) &
agent_build=$!

mkdir -p "$mirror"
rsync -a --delete --exclude /target --exclude /.git --exclude /docs "$root/" "$mirror/"
taskkill.exe /IM tenon-dev.exe /F >/dev/null 2>&1 || true
# What the title bar's dev badge shows: the branch and commit, with * for uncommitted changes.
branch=$(git -C "$root" rev-parse --abbrev-ref HEAD)
commit=$(git -C "$root" rev-parse --short HEAD)
[ -z "$(git -C "$root" status --porcelain)" ] || commit="$commit*"
release_env=""
[ -z "${TENON_DEV_RELEASE_LOOK:-}" ] || release_env="TENON_RELEASE=1"
if ! (cd "$mirror" && env -u TENON_AGENT_LINUX -u TENON_RELEASE $release_env \
    TENON_DEV_BRANCH="$branch" TENON_DEV_COMMIT="$commit" \
    WSLENV="${WSLENV:+$WSLENV:}TENON_DEV_BRANCH:TENON_DEV_COMMIT${release_env:+:TENON_RELEASE}" \
    "$cargo_exe" build -p tenon --profile windev --features automation \
    --target-dir "$target_dir" --message-format short >"$log" 2>&1); then
    grep -E "^(error|warning)|error(\[|:)" "$log" || cat "$log"
    exit 1
fi
wait "$agent_build"

exe="$target_dir\\windev\\tenon-dev.exe"
config="$profile\\.cache\\tenon\\${TENON_DEV_CONFIG:-dev-config}"
port="$profile\\.cache\\tenon\\dev-config\\automation-port"
agent="$root/target/x86_64-unknown-linux-musl/release/tenon-agent"
port_file="$(wslpath "$profile")/.cache/tenon/dev-config/automation-port"
rm -f "$port_file"
if [ -z "${TENON_DEV_NO_POWERSHELL:-}" ] && command -v powershell.exe >/dev/null 2>&1; then
    powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "
    Copy-Item -Force '$target_dir\\windev\\tenon.exe' '$exe'
    if (-not (Test-Path '$config\\settings.json')) {
        New-Item -ItemType Directory -Force '$config' | Out-Null
        \$installed = Join-Path \$env:APPDATA 'tenon\\settings.json'
        if (Test-Path \$installed) { Copy-Item \$installed '$config\\settings.json' }
    }
    \$env:TENON_CONFIG_DIR = '$config'
    \$env:TENON_WSL_AGENT = '$agent'
    \$env:TENON_AUTOMATION = '$port'
    \$env:TENON_PRETEND_VERSION = '${TENON_PRETEND_VERSION:-}'
    if ('$repo') { Start-Process -FilePath '$exe' -ArgumentList '$repo' }
    else { Start-Process -FilePath '$exe' }
    & '$(wslpath -w "$here/shot.ps1")' -Name tenon-dev -Timeout 30 -Maximize"
else
    # Without PowerShell: batch files run by cmd.exe (from C:\, which it accepts as its
    # working directory). It starts where its settings last left it, without moving it to
    # the secondary monitor. The window inherits cmd's output pipe, so cmd only returns
    # once the window closes: the second batch file runs in the background.
    prepare="$cache/run-tenon-prepare$suffix.cmd"
    start="$cache/run-tenon-start$suffix.cmd"
    printf '%s\r\n' \
        '@echo off' \
        "copy /y \"$target_dir\\windev\\tenon.exe\" \"$exe\" >nul || exit /b 1" \
        "if not exist \"$config\\settings.json\" (" \
        "  mkdir \"$config\" 2>nul" \
        "  if exist \"%APPDATA%\\tenon\\settings.json\" copy \"%APPDATA%\\tenon\\settings.json\" \"$config\\settings.json\" >nul" \
        ")" >"$prepare"
    run='start "" "'"$exe"'"'
    [ -z "$repo" ] || run="$run \"$repo\""
    printf '%s\r\n' \
        '@echo off' \
        "set \"TENON_CONFIG_DIR=$config\"" \
        "set \"TENON_WSL_AGENT=$agent\"" \
        "set \"TENON_AUTOMATION=$port\"" \
        "set \"TENON_PRETEND_VERSION=${TENON_PRETEND_VERSION:-}\"" \
        "$run" >"$start"
    (cd /mnt/c && cmd.exe /d /c "$(wslpath -w "$prepare")")
    (cd /mnt/c && cmd.exe /d /c "$(wslpath -w "$start")" </dev/null >/dev/null 2>&1 &)
fi

# The window writes its automation port once it is up; then wait, and take the screenshot.
tries=0
until [ -s "$port_file" ]; do
    tries=$((tries + 1))
    if [ $tries -gt 300 ]; then
        echo "run-tenon.sh: tenon-dev did not start (no $port_file after 30 s)" >&2
        exit 1
    fi
    sleep 0.1
done
"$here/input.sh" --wait "$settle" --out "$out"

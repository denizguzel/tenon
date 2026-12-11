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
#   untouched. The window opens maximized. Its title is "Tenon Dev" with a DEV badge. shot.ps1 and input.ps1 look for
#   tenon-dev by default.
# Usage: scripts/dev/run-tenon.sh OUT.png [REPO_PATH] [SETTLE_MS]
#   REPO_PATH as Windows sees it, e.g. '\\wsl.localhost\Ubuntu\home\me\repo'.
#   SETTLE_MS: how long to wait after the window appears before the screenshot (1500).
#   TENON_PRETEND_VERSION, when set here, reaches the window: it then offers the releases
#   newer than that version, to look at the update dialog.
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
if ! (cd "$mirror" && env -u TENON_AGENT_LINUX "$cargo_exe" build -p tenon --profile windev \
    --target-dir "$target_dir" --message-format short >"$log" 2>&1); then
    grep -E "^(error|warning)|error(\[|:)" "$log" || cat "$log"
    exit 1
fi
wait "$agent_build"

exe="$target_dir\\windev\\tenon-dev.exe"
config="$profile\\.cache\\tenon\\dev-config"
agent="$root/target/x86_64-unknown-linux-musl/release/tenon-agent"
powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "
    Copy-Item -Force '$target_dir\\windev\\tenon.exe' '$exe'
    if (-not (Test-Path '$config\\settings.json')) {
        New-Item -ItemType Directory -Force '$config' | Out-Null
        \$installed = Join-Path \$env:APPDATA 'tenon\\settings.json'
        if (Test-Path \$installed) { Copy-Item \$installed '$config\\settings.json' }
    }
    \$env:TENON_CONFIG_DIR = '$config'
    \$env:TENON_WSL_AGENT = '$agent'
    \$env:TENON_PRETEND_VERSION = '${TENON_PRETEND_VERSION:-}'
    if ('$repo') { Start-Process -FilePath '$exe' -ArgumentList '$repo' }
    else { Start-Process -FilePath '$exe' }
    & '$(wslpath -w "$here/shot.ps1")' -Name tenon-dev -Timeout 30 -Settle $settle -Maximize \
        -Out '$(wslpath -w "$out")'"

#!/bin/sh
# Builds the window for the checkout containing the current directory, starts it (optionally
# with a repository path) and saves a screenshot once it is up. Made for a fast edit-and-look
# loop (a one-file change: about 5 s from here to the screenshot):
# - The sources are mirrored to the Windows disk (%USERPROFILE%\.cache\tenon\src) by
#   mirror.py, which writes only what changed, and built there with the `windev` profile: the workspace unoptimized and incremental, dependencies
#   optimized once. Reading them over 9P would be slower.
# - The WSL agent is not embedded: the window runs the Linux build directly
#   (TENON_WSL_AGENT), so nothing is installed into ~/.local/share/tenon, where the
#   installed app keeps its agent.
# - It runs as tenon-dev.exe with settings and logs in %USERPROFILE%\.cache\tenon\dev-config
#   (seeded once from the installed app's settings), so an installed Tenon keeps running
#   untouched. The window opens maximized. Its title is "Tenon Dev", an amber line runs
#   along its top and the title bar's dev badge shows the branch and commit it was built
#   from (TENON_DEV_BRANCH, TENON_DEV_COMMIT; * after the commit for uncommitted changes).
#   Its icon says DEV (assets/tenon-dev.ico, drawn by scripts/make-icon.py --dev).
#   shot.ps1 looks for tenon-dev by default.
# - It is built with the `driver` feature: gpui-kit's driver (`gpui_kit::driver`) reads
#   commands on the window's standard input, the only way it is reached on Windows. So the
#   window is started from here, by scripts/dev/driver.py's relay, which offers that input
#   on a Unix socket in WSL (~/.cache/tenon/dev-windows.sock) for scripts/dev/input.sh; the
#   screenshot is taken through it too. The relay ends with the window (and the window
#   with the relay); its log, with the window's standard error, is in
#   ~/.cache/tenon/dev-windows.log.
# - The first time, PowerShell then moves it to the secondary monitor and maximizes it;
#   later starts open where the window was as long as it was maximized. Without
#   powershell.exe (or with TENON_DEV_NO_POWERSHELL=1) it stays where its settings last
#   left it.
# Usage: scripts/dev/run-tenon.sh OUT.png [REPO_PATH] [SETTLE_MS]
#   REPO_PATH as Windows sees it, e.g. '\\wsl.localhost\Ubuntu\home\me\repo'.
#   SETTLE_MS: how long to wait after the window appears before the screenshot. Without it
#   the screenshot is taken as soon as the window stops changing.
#   TENON_PRETEND_VERSION, when set here, reaches the window: it then offers the releases
#   newer than that version, to look at the update dialog.
#   TENON_DEV_CONFIG names another settings folder under %USERPROFILE%\.cache\tenon
#   (default dev-config).
#   TENON_DEV_RELEASE_LOOK=1 builds it like a release (TENON_RELEASE): no amber line, no
#   dev badge, the title "Tenon", automatic update checks. scripts/video uses both.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
out=$1
repo=${2:-}
settle=${3:-}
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
python3 "$here/mirror.py" "$root" "$mirror"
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
    "$cargo_exe" build -p tenon --profile windev --features driver \
    --target-dir "$target_dir" --message-format short >"$log" 2>&1); then
    grep -E "^(error|warning)|error(\[|:)" "$log" || cat "$log"
    exit 1
fi
wait "$agent_build"

exe="$target_dir\\windev\\tenon-dev.exe"
config="$profile\\.cache\\tenon\\${TENON_DEV_CONFIG:-dev-config}"
agent="$root/target/x86_64-unknown-linux-musl/release/tenon-agent"
socket="$HOME/.cache/tenon/dev-windows.sock"
relay_log="$HOME/.cache/tenon/dev-windows.log"
mkdir -p "$HOME/.cache/tenon"
# The previous window was closed above, which ends its relay.
tries=0
while python3 "$here/driver.py" alive "$socket"; do
    tries=$((tries + 1))
    if [ $tries -gt 50 ]; then
        echo "run-tenon.sh: $socket is still served; is another relay running?" >&2
        exit 1
    fi
    sleep 0.1
done
# A hard link: nothing is copied (the executable is over 100 MB), and Windows does not scan
# a new file. The window was closed before the build, so nothing holds the file.
built=$(wslpath "$target_dir")/windev
ln -f "$built/tenon.exe" "$built/tenon-dev.exe" 2>/dev/null ||
    cp "$built/tenon.exe" "$built/tenon-dev.exe"
config_wsl=$(wslpath "$config")
if [ ! -f "$config_wsl/settings.json" ]; then
    mkdir -p "$config_wsl"
    appdata=$(cmd.exe /c 'echo %APPDATA%' 2>/dev/null | tr -d '\r')
    installed="$(wslpath "$appdata")/tenon/settings.json"
    [ ! -f "$installed" ] || cp "$installed" "$config_wsl/settings.json"
fi
placed=0
! grep -Eq '"maximized": *true' "$config_wsl/settings.json" 2>/dev/null || placed=1
if [ -n "$repo" ]; then set -- "$repo"; else set --; fi
: >"$relay_log"
TENON_CONFIG_DIR="$config" TENON_WSL_AGENT="$agent" GPUI_KIT_DRIVER=stdin \
    TENON_PRETEND_VERSION="${TENON_PRETEND_VERSION:-}" \
    WSLENV="${WSLENV:+$WSLENV:}TENON_CONFIG_DIR:TENON_WSL_AGENT:GPUI_KIT_DRIVER:TENON_PRETEND_VERSION" \
    setsid nohup python3 "$here/driver.py" serve "$socket" "$relay_log" -- \
    "$(wslpath "$exe")" "$@" </dev/null >>"$relay_log" 2>&1 &

# The relay listens once the window is started; the driver answers once the window is up.
tries=0
until [ -S "$socket" ]; do
    tries=$((tries + 1))
    if [ $tries -gt 1500 ]; then
        echo "run-tenon.sh: tenon-dev did not start (no $socket after 30 s); see $relay_log" >&2
        exit 1
    fi
    sleep 0.02
done
python3 "$here/driver.py" send "$socket" windows >/dev/null
# Starting PowerShell takes most of a second, and a window that was maximized comes back
# where it was, so this is only for the first start (or after the window was made smaller).
if [ -z "${TENON_DEV_NO_POWERSHELL:-}" ] && [ "$placed" = 0 ] && command -v powershell.exe >/dev/null 2>&1; then
    powershell.exe -NoProfile -ExecutionPolicy Bypass \
        -File "$(wslpath -w "$here/shot.ps1")" -Name tenon-dev -Timeout 30 -Maximize
fi
# The scale may have changed with the monitor: input.sh learns it from this screenshot.
rm -f "$socket.scale"
if [ -n "$settle" ]; then
    "$here/input.sh" --wait "$settle" --out "$out"
else
    "$here/input.sh" --settled 3000 --out "$out"
fi

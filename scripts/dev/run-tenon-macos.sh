#!/bin/sh
# The macOS and Linux edit-and-look loop (run-tenon-linux.sh calls this), like
# run-tenon.sh on Windows: builds the window for the
# checkout containing the current directory (`windev` profile, `driver` feature),
# starts it (optionally with a repository) and saves a screenshot once it is up.
# - It runs as tenon-dev with settings and logs in ~/.cache/tenon/dev-config (seeded once
#   from the installed app's settings), so an installed Tenon keeps running untouched.
#   Only a previous tenon-dev started by this script is closed.
# - Its title is "Tenon Dev", with an amber line along its top and a dev badge showing the
#   branch and commit it was built from.
# - gpui-kit's driver (`gpui_kit::driver`) listens on a Unix socket
#   (dev-config/driver.sock) that scripts/dev/input.sh drives; on macOS the window renders
#   the screenshot itself, so no Screen Recording permission is needed and the window may
#   be covered (on Linux input.sh captures it with shot-linux.sh instead). On macOS the driver also keeps it from taking the foreground
#   (GPUI_KIT_DRIVER_FOREGROUND=1 lets it).
# Usage: scripts/dev/run-tenon-macos.sh OUT.png [REPO_PATH] [SETTLE_MS]
#   SETTLE_MS: how long to wait after the window appears before the screenshot (1500).
#   TENON_PRETEND_VERSION, when set here, reaches the window (see run-tenon.sh).
set -eu
here=$(cd "$(dirname "$0")" && pwd)
out=$1
repo=${2:-}
settle=${3:-1500}
root=$(git rev-parse --show-toplevel)
config="$HOME/.cache/tenon/dev-config"
socket="$config/driver.sock"
pid_file="$config/tenon-dev.pid"
log=$(mktemp)
trap 'rm -f "$log"' EXIT

branch=$(git -C "$root" rev-parse --abbrev-ref HEAD)
commit=$(git -C "$root" rev-parse --short HEAD)
[ -z "$(git -C "$root" status --porcelain)" ] || commit="$commit*"
if ! (cd "$root" && TENON_DEV_BRANCH="$branch" TENON_DEV_COMMIT="$commit" \
    cargo build -p tenon --profile windev --features driver --message-format short \
    >"$log" 2>&1); then
    grep -E "^(error|warning)|error(\[|:)" "$log" || cat "$log"
    exit 1
fi

if [ -s "$pid_file" ]; then
    old=$(cat "$pid_file")
    # Only if that process is still a tenon-dev (pids are reused).
    if ps -p "$old" -o comm= 2>/dev/null | grep -q tenon-dev; then
        kill "$old" 2>/dev/null || true
        while kill -0 "$old" 2>/dev/null; do sleep 0.1; done
    fi
fi
mkdir -p "$config"
if [ "$(uname -s)" = Darwin ]; then
    installed="$HOME/Library/Application Support/tenon/settings.json"
else
    installed="${XDG_CONFIG_HOME:-$HOME/.config}/tenon/settings.json"
fi
[ -f "$config/settings.json" ] || [ ! -f "$installed" ] || cp "$installed" "$config/settings.json"
exe="$config/tenon-dev"
cp "$root/target/windev/tenon" "$exe"
rm -f "$socket.scale"

if [ -n "$repo" ]; then set -- "$repo"; else set --; fi
TENON_CONFIG_DIR="$config" GPUI_KIT_DRIVER="socket:$socket" \
    TENON_PRETEND_VERSION="${TENON_PRETEND_VERSION:-}" \
    nohup "$exe" "$@" >"$config/stderr.log" 2>&1 &
echo $! >"$pid_file"

tries=0
until python3 "$here/driver.py" alive "$socket"; do
    tries=$((tries + 1))
    if [ $tries -gt 300 ]; then
        echo "$(basename "$0"): tenon-dev did not start (no driver on $socket after 30 s); see $config/stderr.log" >&2
        exit 1
    fi
    sleep 0.1
done
TENON_DEV_LINUX=1 "$here/input.sh" --wait "$settle" --out "$out"

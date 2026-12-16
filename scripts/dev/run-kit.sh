#!/bin/sh
# Builds the tenon-kit gallery on Windows, starts it and optionally saves a screenshot.
# The gallery is a window, so like every window in development it runs on Windows.
# - The sources are mirrored to %USERPROFILE%\.cache\tenon\kit-src[-WORKTREE] and built there
#   with the `windev` profile and tenon-kit's `driver` feature (same target dir as
#   run-tenon.sh; the first build of GPUI takes minutes).
# - It runs as tenon-kit-gallery[-WORKTREE].exe, a copy of the build, so only a gallery this
#   checkout started is ever closed (never tenon-dev.exe, tenon.exe or another worktree's
#   gallery), and a rebuild is not blocked by the running window.
# - gpui-kit's driver reads the window's standard input on Windows, so scripts/dev/driver.py
#   starts the window and offers that input on ~/.cache/tenon/kit-windows[-WORKTREE].sock
#   (log: kit-windows[-WORKTREE].log); scripts/dev/kit-input.sh drives it.
# Usage: scripts/dev/run-kit.sh [--story ID] [--theme light|dark] [--size WxH] [--no-build]
#   [--wait MS] [OUT.png]
#   --size is the window's size in logical pixels (default 1280x820); --no-build starts the
#   last build; --wait is how long to wait before the screenshot (default 600).
#   Prints the socket. OUT.png is rendered by the window itself.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
. "$here/kit-common.sh"
story=""
theme=""
size=1280x820
build=1
settle=600
out=""
while [ $# -gt 0 ]; do
    case $1 in
    --story) story=$2; shift 2 ;;
    --theme) theme=$2; shift 2 ;;
    --size) size=$2; shift 2 ;;
    --wait) settle=$2; shift 2 ;;
    --no-build) build=0; shift ;;
    -h | --help) sed -n '2,/^set -eu/p' "$0" | sed '$d;s/^# \{0,1\}//'; exit 0 ;;
    -*) echo "run-kit.sh: unknown option $1" >&2; exit 2 ;;
    *) out=$1; shift ;;
    esac
done
profile=$(cmd.exe /c 'echo %USERPROFILE%' 2>/dev/null | tr -d '\r')
cache="$(wslpath "$profile")/.cache/tenon"
mirror="$cache/kit-src$kit_suffix"
target_dir="$profile\\.cache\\tenon\\target$kit_suffix"
cargo_exe=${CARGO_EXE:-$(wslpath "$profile")/.cargo/bin/cargo.exe}
exe="$target_dir\\windev\\$kit_exe_name"

# Our own previous gallery, closed before the copy below overwrites its file.
taskkill.exe /IM "$kit_exe_name" /F >/dev/null 2>&1 || true
tries=0
while python3 "$here/driver.py" alive "$kit_socket"; do
    tries=$((tries + 1))
    if [ $tries -gt 50 ]; then
        echo "run-kit.sh: $kit_socket is still served; is another relay running?" >&2
        exit 1
    fi
    sleep 0.1
done

if [ "$build" = 1 ]; then
    log=$(mktemp)
    trap 'rm -f "$log"' EXIT
    mkdir -p "$mirror"
    # rsync keeps the sources' times, which can be older than the last build's output (edited
    # while it ran): cargo would call such a file fresh. So what was copied is touched.
    rsync -a --delete --out-format='%n' --exclude /target --exclude /.git --exclude /docs \
        "$kit_root/" "$mirror/" | while IFS= read -r changed; do
        if [ -f "$mirror/$changed" ]; then touch "$mirror/$changed"; fi
    done
    if ! (cd "$mirror" && env -u TENON_AGENT_LINUX -u TENON_RELEASE "$cargo_exe" build \
        -p tenon-kit --bin tenon-kit-gallery --profile windev --features driver \
        --target-dir "$target_dir" --message-format short >"$log" 2>&1); then
        grep -E "^(error|warning)|error(\[|:)" "$log" || cat "$log"
        exit 1
    fi
    # A worktree runs its own copy, so its build does not fight over a running exe.
    [ -z "$kit_suffix" ] || cp "$(wslpath "$target_dir")/windev/tenon-kit-gallery.exe" "$(wslpath "$exe")"
fi
[ -f "$(wslpath "$exe")" ] || { echo "run-kit.sh: no build yet; run without --no-build" >&2; exit 1; }

set --
[ -z "$story" ] || set -- "$@" --story "$story"
[ -z "$theme" ] || set -- "$@" --theme "$theme"
set -- "$@" --size "$size"
mkdir -p "$HOME/.cache/tenon"
: >"$kit_log"
rm -f "$kit_socket.scale"
GPUI_KIT_DRIVER=stdin WSLENV="${WSLENV:+$WSLENV:}GPUI_KIT_DRIVER" \
    setsid nohup python3 "$here/driver.py" serve "$kit_socket" "$kit_log" -- \
    "$(wslpath "$exe")" "$@" </dev/null >>"$kit_log" 2>&1 &

tries=0
until [ -S "$kit_socket" ]; do
    tries=$((tries + 1))
    if [ $tries -gt 300 ]; then
        echo "run-kit.sh: the gallery did not start (no $kit_socket after 30 s); see $kit_log" >&2
        exit 1
    fi
    sleep 0.1
done
python3 "$here/driver.py" send "$kit_socket" windows >/dev/null
echo "$kit_socket"
if [ -n "$out" ]; then
    "$here/kit-input.sh" --wait "$settle" --out "$out"
fi

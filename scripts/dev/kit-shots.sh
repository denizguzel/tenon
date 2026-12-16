#!/bin/sh
# Screenshots of every story of the tenon-kit gallery in Light and Dark, plus a contact
# sheet, from the gallery that run-kit.sh started (started here when it is not running).
# Like every window in development the gallery runs on Windows; the window renders each
# screenshot itself, sized to the story's whole height, so nothing is cropped or stitched.
# Output (KIT_REVIEW_DIR overrides it; a git worktree gets ~/.cache/tenon/kit-<name>/review):
#   ~/.cache/tenon/kit/review/shots/<story id>-<light|dark>.png
#   ~/.cache/tenon/kit/review/index.html   open it in a browser: stories grouped by section,
#       Light and Dark side by side, click a shot for the full size.
# Usage: scripts/dev/kit-shots.sh [--theme light|dark|both] [--only ID_PREFIX] [--width PX]
#   [--no-build]
#   --only limits it to stories whose id starts with the prefix (e.g. controls.); the sheet
#   still lists every story, with the shots taken earlier. --width is the window's width in
#   logical pixels (1100). --no-build uses the running gallery as it is instead of
#   rebuilding and restarting it (it must be running).
set -eu
here=$(cd "$(dirname "$0")" && pwd)
. "$here/kit-common.sh"
theme=both
only=""
width=1100
build=1
while [ $# -gt 0 ]; do
    case $1 in
    --theme) theme=$2; shift 2 ;;
    --only) only=$2; shift 2 ;;
    --width) width=$2; shift 2 ;;
    --no-build) build=0; shift ;;
    -h | --help) sed -n '2,/^set -eu/p' "$0" | sed '$d;s/^# \{0,1\}//'; exit 0 ;;
    *) echo "kit-shots.sh: unknown option $1" >&2; exit 2 ;;
    esac
done
if [ "$build" = 1 ]; then
    "$here/run-kit.sh" >/dev/null
elif ! python3 "$here/driver.py" alive "$kit_socket"; then
    echo "kit-shots.sh: no gallery is running; start it with scripts/dev/run-kit.sh" >&2
    exit 1
fi
profile=$(cmd.exe /c 'echo %USERPROFILE%' 2>/dev/null | tr -d '\r')
exe=$(wslpath "$profile")/.cache/tenon/target$kit_suffix/windev/$kit_exe_name
mkdir -p "$kit_review/shots"
# --list opens no window; the Windows build lists exactly what the window shows.
"$exe" --list >"$kit_review/stories.tsv"
rm -f "$kit_socket.scale"
python3 "$here/kit-shots.py" --socket "$kit_socket" --stories "$kit_review/stories.tsv" \
    --out "$kit_review/shots" --theme "$theme" --only "$only" --width "$width"
# The git state is what the checkout looked like for this run (paths limited: fast).
branch=$(git -C "$kit_root" rev-parse --abbrev-ref HEAD)
commit=$(git -C "$kit_root" rev-parse --short HEAD)
dirty=""
[ -z "$(git -C "$kit_root" status --porcelain -- crates/tenon-kit scripts/dev 2>/dev/null | head -n 1)" ] || dirty="+changes"
python3 -I "$here/kit-sheet.py" "$kit_review" "$branch $commit$dirty"
echo "$kit_review/index.html"

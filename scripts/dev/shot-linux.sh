#!/bin/sh
# Saves a screenshot of the Linux dev window (run-tenon-linux.sh) as OUT.png. GPUI cannot
# render a Linux window to an image (gpui-kit's driver answers "render_to_image not
# implemented"), so in WSL its WSLg window is captured from Windows instead: it must not be
# minimized, and its client-side shadow is part of the picture, as it is part of the window,
# so coordinates stay the screenshot's pixels. input.sh calls this for --out.
# Usage: scripts/dev/shot-linux.sh OUT.png
set -eu
here=$(cd "$(dirname "$0")" && pwd)
out=$1
win() {
    if command -v "$1" >/dev/null 2>&1; then echo "$1"; else echo "/mnt/c/Windows/System32/$1"; fi
}
powershell=$(win powershell.exe)
if [ ! -e /proc/sys/fs/binfmt_misc/WSLInterop ] || ! command -v "$powershell" >/dev/null 2>&1; then
    echo "shot-linux.sh: screenshots of the Linux window need WSL (it is captured from Windows)" >&2
    exit 1
fi
temp=$("$(win cmd.exe)" /d /c 'echo %TEMP%' 2>/dev/null | tr -d '\r')
"$powershell" -NoProfile -ExecutionPolicy Bypass \
    -File "$(wslpath -w "$here/shot.ps1")" \
    -Out "$temp\\tenon-linux-shot.png" -Name msrdc >/dev/null
mv "$(wslpath "$temp")/tenon-linux-shot.png" "$out"

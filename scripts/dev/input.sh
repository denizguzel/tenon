#!/bin/sh
# Drives the running tenon-dev window without touching the real mouse or keyboard, then
# optionally saves a screenshot. Everything goes through the window's automation port
# (src/ui/automation.rs, on in the builds scripts/dev/run-tenon.sh starts) with the
# curl.exe that ships with Windows: the pointer never moves, the window may stay behind
# other windows or minimized, nothing can reach other apps, and PowerShell is not needed.
# Usage: scripts/dev/input.sh [--click X,Y] [--drag X,Y] [--double] [--clicks N] [--right]
#   [--mods MODS] [--keys KEYS] [--type TEXT] [--hover X,Y] [--scroll N] [--wait MS]
#   [--out FILE.png]
#   X,Y are pixels in the screenshot. --drag presses at --click and releases at X,Y.
#   --mods holds modifiers during the click, e.g. ctrl or ctrl-shift. KEYS are GPUI
#   keystrokes separated by spaces: "ctrl-p", "enter", "escape", "down down enter".
#   --type types text into the focused field. --hover leaves the pointer at X,Y (to see
#   hover states); --scroll N turns the wheel N notches there (positive scrolls down).
#   Without --hover the pointer leaves the window afterwards, so no hover state is left
#   behind. --wait waits before the screenshot (default 300 ms).
set -eu

# A Windows program: through interop's PATH, else from System32.
win() {
    if command -v "$1" >/dev/null 2>&1; then echo "$1"; else echo "/mnt/c/Windows/System32/$1"; fi
}

linux="" click="" drag="" clicks=1 button=left mods="" keys="" text="" hover="" scroll=0 wait=300 out=""
while [ $# -gt 0 ]; do
    case "$1" in
        --click) click=$2; shift 2 ;;
        --drag) drag=$2; shift 2 ;;
        --double) [ "$clicks" -ge 2 ] || clicks=2; shift ;;
        --clicks) clicks=$2; shift 2 ;;
        --right) button=right; shift ;;
        --mods) mods=$2; shift 2 ;;
        --keys) keys=$2; shift 2 ;;
        --type) text=$2; shift 2 ;;
        --hover) hover=$2; shift 2 ;;
        --scroll) scroll=$2; shift 2 ;;
        --wait) wait=$2; shift 2 ;;
        --out) out=$2; shift 2 ;;
        *) echo "input.sh: unknown argument $1" >&2; exit 2 ;;
    esac
done

# On macOS the window runs here (scripts/dev/run-tenon-macos.sh); from WSL it is the
# Windows one, unless TENON_DEV_LINUX=1 asks for the Linux window that
# scripts/dev/run-tenon-linux.sh started. Linux without Windows interop only has that one.
if [ "$(uname -s)" = Darwin ] || [ -n "${TENON_DEV_LINUX:-}" ] || [ ! -e /proc/sys/fs/binfmt_misc/WSLInterop ]; then
    port_file="$HOME/.cache/tenon/dev-config/automation-port"
    curl_cmd=curl
    native_path() { echo "$1"; }
    # GPUI cannot render a Linux window to an image; see the screenshot step below.
    [ "$(uname -s)" != Linux ] || linux=1
else
    profile=$("$(win cmd.exe)" /d /c 'echo %USERPROFILE%' 2>/dev/null | tr -d '\r')
    port_file="$(wslpath "$profile")/.cache/tenon/dev-config/automation-port"
    curl_cmd=$(win curl.exe)
    native_path() { wslpath -w "$1"; }
fi
if [ ! -s "$port_file" ]; then
    echo "input.sh: no $port_file; start the window with scripts/dev/run-tenon.sh (run-tenon-macos.sh on macOS, run-tenon-linux.sh on Linux)" >&2
    exit 1
fi
port=$(tr -dc '0-9' <"$port_file")

commands=""
add() {
    commands="$commands$*
"
}
xy() { echo "$1" | tr ',' ' '; }

if [ -n "$click" ]; then
    at=$(xy "$click")
    add move "$at"
    if [ -n "$drag" ]; then
        # Press at --click, move to --drag in steps, release there.
        set -- $at
        x1=$1 y1=$2
        set -- $(xy "$drag")
        x2=$1 y2=$2
        add down "$at" left 1 "$mods"
        i=1
        while [ $i -le 10 ]; do
            add move $((x1 + (x2 - x1) * i / 10)) $((y1 + (y2 - y1) * i / 10)) left
            i=$((i + 1))
        done
        add up "$x2 $y2" left 1 "$mods"
    else
        i=1
        while [ $i -le "$clicks" ]; do
            add down "$at" "$button" $i "$mods"
            add up "$at" "$button" $i "$mods"
            i=$((i + 1))
        done
    fi
fi
for key in $keys; do add key "$key"; done
[ -z "$text" ] || add text "$text"
if [ -n "$hover" ]; then
    add move "$(xy "$hover")"
    [ "$scroll" -eq 0 ] || add scroll "$(xy "$hover")" "$scroll"
elif [ -n "$commands" ]; then
    # Like the pointer going back where it was: no hover state left behind.
    add leave
fi
if [ -n "$out" ]; then
    add wait "$wait"
    case "$out" in /*) ;; *) out="$PWD/$out" ;; esac
    [ -n "$linux" ] || add screenshot "$(native_path "$out")"
fi
[ -n "$commands" ] || exit 0

if ! reply=$(printf '%s' "$commands" |
    "$curl_cmd" -sS --fail-with-body --max-time 120 --data-binary @- \
        "http://127.0.0.1:$port/" 2>&1); then
    echo "$reply" | grep -v '^ok$' >&2
    echo "input.sh: is tenon-dev running (scripts/dev/run-tenon.sh, run-tenon-macos.sh)?" >&2
    exit 1
fi
# The Linux window cannot render itself, so in WSL its WSLg window is captured from
# Windows instead (it must not be minimized). Its client-side shadow is part of the
# picture, as it is part of the window: coordinates stay the screenshot's pixels.
if [ -n "$linux" ] && [ -n "$out" ]; then
    powershell=$(win powershell.exe)
    if [ ! -e /proc/sys/fs/binfmt_misc/WSLInterop ] || ! command -v "$powershell" >/dev/null 2>&1; then
        echo "input.sh: screenshots of the Linux window need WSL (it is captured from Windows)" >&2
        exit 1
    fi
    temp=$("$(win cmd.exe)" /d /c 'echo %TEMP%' 2>/dev/null | tr -d '\r')
    "$powershell" -NoProfile -ExecutionPolicy Bypass \
        -File "$(wslpath -w "$(dirname "$0")/shot.ps1")" \
        -Out "$temp\\tenon-linux-shot.png" -Name msrdc >/dev/null
    mv "$(wslpath "$temp")/tenon-linux-shot.png" "$out"
fi

#!/bin/sh
# Drives the running Tenon window, then optionally saves a screenshot.
# Usage: scripts/dev/input.sh [--click X,Y] [--drag X,Y] [--double] [--clicks N] [--right] [--keys KEYS] [--hover X,Y] [--scroll N] [--out FILE.png] [--wait MS]
#   X,Y are pixels in the screenshot (window-relative). KEYS use SendKeys syntax:
#   "^p" Ctrl+P, "{ENTER}", "{ESC}", "^a". --hover leaves the pointer at X,Y until the
#   screenshot is taken (to see hover states), then puts it back. --scroll N turns the
#   wheel N notches at the --hover point (positive scrolls down).
set -eu
here=$(cd "$(dirname "$0")" && pwd)
args=""
keys=""
while [ $# -gt 0 ]; do
    case "$1" in
        --click) args="$args -Click $2"; shift 2 ;;
        --double) args="$args -DoubleClick"; shift ;;
        --clicks) args="$args -Clicks $2"; shift 2 ;;
        --drag) args="$args -Drag $2"; shift 2 ;;
        --hover) args="$args -Hover $2"; shift 2 ;;
        --scroll) args="$args -Scroll $2"; shift 2 ;;
        --right) args="$args -RightClick"; shift ;;
        --keys) keys=$2; shift 2 ;;
        --out) args="$args -Out $(wslpath -w "$2")"; shift 2 ;;
        --wait) args="$args -Wait $2"; shift 2 ;;
        *) echo "input.sh: unknown argument $1" >&2; exit 2 ;;
    esac
done
script=$(wslpath -w "$here/input.ps1")
if [ -n "$keys" ]; then
    # shellcheck disable=SC2086 # $args is a list of words on purpose
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$script" $args -Keys "$keys"
else
    # shellcheck disable=SC2086
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$script" $args
fi

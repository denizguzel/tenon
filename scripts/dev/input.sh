#!/bin/sh
# Drives the running tenon-dev window without touching the real mouse or keyboard, then
# optionally saves a screenshot. Everything goes through gpui-kit's driver (the `driver`
# feature the dev scripts build with; scripts/dev/driver.py speaks its protocol): the
# pointer never moves, the window may stay behind other windows or minimized, nothing can
# reach other apps, and the window renders the screenshot itself.
# Usage: scripts/dev/input.sh [--click X,Y | --on SELECTOR] [--drag X,Y] [--double]
#   [--clicks N] [--right] [--mods MODS] [--keys KEYS] [--type TEXT] [--hover X,Y]
#   [--scroll N] [--find SELECTOR] [--do COMMAND] [--wait MS | --settled MS]
#   [--out FILE.png]
#   X,Y are pixels in the screenshot. --on clicks an element instead, found by the driver:
#   'label:Stage', 'role:button label:Commit', 'id:history' (gpui-kit components report
#   their labels; `--find role:button` lists what is there). --drag presses at --click and
#   releases at X,Y. --mods holds modifiers during the click, e.g. ctrl, ctrl-shift or
#   primary (Cmd on macOS). KEYS are GPUI keystrokes separated by spaces: "ctrl-p",
#   "enter", "escape", "down down enter". --type types text into the focused field.
#   --hover leaves the pointer at X,Y (to see hover states); --scroll N turns the wheel N
#   notches there (positive scrolls down). Without --hover the pointer is parked in the
#   window's bottom right corner afterwards, so no hover state is left behind. --do sends
#   any driver command as it is (https://gpui-kit.com/docs/driver.md), e.g.
#   --do 'appearance light' or --do 'record start /tmp/a.mp4'; it can be repeated.
#   --wait waits before the screenshot (default 300 ms); --settled MS instead takes it as
#   soon as the window stops changing, after MS at the latest.
# The window: on macOS the one run-tenon-macos.sh started; from WSL the Windows one
# (run-tenon.sh), unless TENON_DEV_LINUX=1 asks for the Linux window run-tenon-linux.sh
# started. Linux without Windows interop only has that one.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
socket=$("$here/driver-socket.sh")
# GPUI cannot render a Linux window to an image: shot-linux.sh captures it from Windows.
case "$(uname -s):$socket" in
    Linux:*/dev-config/driver.sock) set -- --shot-with "$here/shot-linux.sh" "$@" ;;
esac
exec python3 "$here/driver.py" input "$socket" "$@"

#!/bin/sh
# input.sh for the tenon-kit gallery that run-kit.sh started (same options; see input.sh):
#   scripts/dev/kit-input.sh --on 'id:"story-foundations.icons"' --out /tmp/a.png
#   scripts/dev/kit-input.sh --find role:tab
set -eu
here=$(cd "$(dirname "$0")" && pwd)
. "$here/kit-common.sh"
exec python3 "$here/driver.py" input "$kit_socket" "$@"

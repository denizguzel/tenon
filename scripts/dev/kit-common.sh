#!/bin/sh
# Shared by run-kit.sh, kit-input.sh and kit-shots.sh (sourced, not run): where the tenon-kit
# gallery's files are, per checkout. The main checkout uses the plain names, a git worktree
# adds its directory name (like run-tenon.sh's mirror and target dir), so parallel worktrees
# never close or overwrite each other's gallery.
#   kit_root     the checkout's top level          kit_suffix   "" or "-<worktree>"
#   kit_socket   the relay's socket in WSL         kit_exe_name the copy of the exe that runs
#   kit_review   where kit-shots.sh writes (KIT_REVIEW_DIR overrides)
kit_root=$(git rev-parse --show-toplevel)
kit_main=$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")
kit_suffix=""
[ "$kit_root" = "$kit_main" ] || kit_suffix="-$(basename "$kit_root")"
kit_socket="$HOME/.cache/tenon/kit-windows$kit_suffix.sock"
kit_log="$HOME/.cache/tenon/kit-windows$kit_suffix.log"
kit_exe_name="tenon-kit-gallery$kit_suffix.exe"
kit_review=${KIT_REVIEW_DIR:-$HOME/.cache/tenon/kit$kit_suffix/review}

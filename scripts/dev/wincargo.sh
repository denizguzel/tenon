#!/bin/sh
# Runs the Windows cargo on the checkout containing the current directory (the main checkout
# or a git worktree), e.g. `scripts/dev/wincargo.sh clippy -p tenon --all-targets`.
# The target dir lives on the Windows disk, one per checkout so worktrees do not block each
# other. Windows tests need `core.autocrlf=false`; it is passed through WSLENV.
set -eu
root=$(git rev-parse --show-toplevel)
main=$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")
cd "$root"
profile=$(cmd.exe /c 'echo %USERPROFILE%' 2>/dev/null | tr -d '\r')
cargo_exe=${CARGO_EXE:-$(wslpath "$profile")/.cargo/bin/cargo.exe}
target_dir="$profile\\.cache\\tenon\\target"
[ "$root" = "$main" ] || target_dir="$profile\\.cache\\tenon\\target-$(basename "$root")"
agent=$(wslpath -w "$main/target/x86_64-unknown-linux-musl/release/tenon-agent")
cmd=$1
shift
WSLENV="${WSLENV:+$WSLENV:}TENON_AGENT_LINUX:GIT_CONFIG_COUNT:GIT_CONFIG_KEY_0:GIT_CONFIG_VALUE_0" \
    TENON_AGENT_LINUX="$agent" \
    GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=core.autocrlf GIT_CONFIG_VALUE_0=false \
    "$cargo_exe" "$cmd" --target-dir "$target_dir" "$@"

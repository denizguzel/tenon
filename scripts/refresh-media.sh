#!/bin/sh
# One-command visual asset refresh for Tenon:
#   1. Regenerates the Delta icon assets (tenon.ico, tenon.png, tenon-dev.ico, tenon.icns).
#   2. Refreshes deterministic app screenshots in docs/images/ via scripts/video/make.sh
#      (pass --skip-shots to skip launching the Windows recording window; pass --all to
#      also re-record the live-refresh GIF and site demo videos).
#   3. Regenerates docs/images/social-preview.png via @handcut/site-kit's handcut-social.
#   4. Copies assets into site/public/ and builds the Astro website.
#
# Usage: scripts/refresh-media.sh [--skip-shots | --all]
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

mode=shots
while [ $# -gt 0 ]; do
    case "$1" in
        --skip-shots) mode=skip; shift ;;
        --all) mode=all; shift ;;
        *) echo "refresh-media.sh: unknown argument $1 (expected --skip-shots or --all)" >&2; exit 2 ;;
    esac
done

echo "==> Regenerating Delta icons"
python3 scripts/make-icon.py
python3 scripts/make-icon.py --dev
python3 scripts/make-icon.py --icns

if [ "$mode" = shots ] || [ "$mode" = all ]; then
    echo "==> Refreshing deterministic app screenshots"
    scripts/video/make.sh shots
fi

if [ "$mode" = all ]; then
    echo "==> Refreshing live-refresh GIF and demo videos"
    scripts/video/make.sh gif
    scripts/video/make.sh hero
    scripts/video/make.sh tour
    scripts/video/make.sh sprites
fi

echo "==> Generating 1280x640 social preview card and building site"
(
    cd site
    bun run social
    bun run build
)

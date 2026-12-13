#!/bin/sh
# Builds Tenon.app for macOS, signs it and packs it as a zip (what the updater downloads)
# and a disk image (what people install from).
# Usage: scripts/build-macos.sh [--universal [--prebuilt]] [--dev] [--out DIR]
#   --universal  one app for Apple Silicon and Intel (needs the x86_64-apple-darwin and
#                aarch64-apple-darwin targets); otherwise this Mac's architecture only.
#   --prebuilt   with --universal: do not compile, join the two executables that are
#                already in target/<target>/release (the release builds them in two jobs).
#   --dev        a debug build without the zip and disk image, for trying the bundle.
#   --out DIR    where the files go (default target/macos).
# Signing: with TENON_SIGN_IDENTITY ("Developer ID Application: …") the app is signed
# with the hardened runtime; without it, ad hoc, which runs on the Mac that built it (a
# downloaded copy has to be allowed once in System Settings > Privacy & Security).
# TENON_RELEASE=1 makes a release build that checks for updates by itself.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

universal=0 prebuilt=0 dev=0 out="$root/target/macos"
while [ $# -gt 0 ]; do
    case "$1" in
        --universal) universal=1; shift ;;
        --prebuilt) prebuilt=1; shift ;;
        --dev) dev=1; shift ;;
        --out) out=$2; shift 2 ;;
        *) echo "build-macos.sh: unknown argument $1" >&2; exit 2 ;;
    esac
done

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
bundle_id=$(sed -n 's/^macos-bundle-id = "\(.*\)"/\1/p' crates/tenon/Cargo.toml)
[ -n "$bundle_id" ] || { echo "build-macos.sh: no macos-bundle-id in crates/tenon/Cargo.toml" >&2; exit 1; }

if [ "$dev" = 1 ]; then
    profile=debug
    cargo build -p tenon
    binary="target/debug/tenon"
elif [ "$universal" = 1 ]; then
    profile=release
    if [ "$prebuilt" = 0 ]; then
        for target in aarch64-apple-darwin x86_64-apple-darwin; do
            cargo build --locked --release -p tenon --target "$target"
        done
    fi
    mkdir -p target/universal-apple-darwin/release
    binary=target/universal-apple-darwin/release/tenon
    lipo -create -output "$binary" \
        target/aarch64-apple-darwin/release/tenon target/x86_64-apple-darwin/release/tenon
else
    profile=release
    cargo build --locked --release -p tenon
    binary="target/release/tenon"
fi

app="$out/Tenon.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$binary" "$app/Contents/MacOS/tenon"
chmod 755 "$app/Contents/MacOS/tenon"
cp crates/tenon/assets/tenon.icns "$app/Contents/Resources/tenon.icns"
# The plist's version must be numbers and dots; a pre-release (0.6.0-rc.1) keeps its
# full name in the short version string only.
numeric=${version%%-*}
cat >"$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key><string>en</string>
    <key>CFBundleLocalizations</key><array><string>en</string><string>tr</string></array>
    <key>CFBundleDisplayName</key><string>Tenon</string>
    <key>CFBundleName</key><string>Tenon</string>
    <key>CFBundleExecutable</key><string>tenon</string>
    <key>CFBundleIconFile</key><string>tenon</string>
    <key>CFBundleIdentifier</key><string>$bundle_id</string>
    <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$numeric</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
    <key>NSHumanReadableCopyright</key><string>Apache-2.0</string>
</dict>
</plist>
EOF

if [ -n "${TENON_SIGN_IDENTITY:-}" ]; then
    codesign --force --options runtime --timestamp --sign "$TENON_SIGN_IDENTITY" "$app"
else
    codesign --force --sign - "$app"
fi
codesign --verify --strict "$app"
echo "built $app ($profile, $(lipo -archs "$app/Contents/MacOS/tenon"))"

[ "$dev" = 1 ] && exit 0

arch=$( [ "$universal" = 1 ] && echo universal || uname -m | sed 's/x86_64/x64/' )
zip="$out/tenon-$version-macos-$arch.zip"
dmg="$out/tenon-$version-macos-$arch.dmg"
rm -f "$zip" "$dmg"
# ditto keeps the bundle's symlinks, permissions and signature intact.
ditto -c -k --sequesterRsrc --keepParent "$app" "$zip"
staging=$(mktemp -d)
trap 'rm -rf "$staging"' EXIT
cp -R "$app" "$staging/"
ln -s /Applications "$staging/Applications"
hdiutil create -quiet -volname Tenon -srcfolder "$staging" -fs HFS+ -format UDZO "$dmg"
echo "packed $zip"
echo "packed $dmg"

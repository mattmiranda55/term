#!/bin/bash
# Builds Term Dev, for trying changes. It is an app of its own, with its own settings, shortcuts and icon.
# With --release it builds Term itself, which scripts/release.sh uses.
set -euo pipefail

cd "$(dirname "$0")/.."
if [ "${1:-}" = "--release" ]; then
    name="Term" id="com.mattmiranda55.term" icon="AppIcon"
    cargo build --release --locked
else
    name="Term Dev" id="com.mattmiranda55.term-dev" icon="DevIcon"
    cargo build --release --locked --features dev
fi

app="$PWD/build/$name.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp build/rune/release/term "$app/Contents/MacOS/Term"
cp Info.plist "$app/Contents/Info.plist"
plutil -replace CFBundleIdentifier -string "$id" "$app/Contents/Info.plist"
plutil -replace CFBundleName -string "$name" "$app/Contents/Info.plist"
cp "icon/$icon.icns" "$app/Contents/Resources/AppIcon.icns"
cp fonts/OFL.txt "$app/Contents/Resources/Paper Mono License.txt"

# Ad-hoc on purpose: never sign with a certificate from the keychain.
codesign --force --sign - "$app"
echo "Built $app"

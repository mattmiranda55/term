#!/bin/bash
set -euo pipefail

cd "$(dirname "$0")/.."

swift build -c release
binary="$(swift build -c release --show-bin-path)/Term"

app="build/Term.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp "$binary" "$app/Contents/MacOS/Term"
cp Resources/Info.plist "$app/Contents/Info.plist"

# Ad-hoc on purpose: never sign with a certificate from the keychain, even though macOS then drops the Accessibility permission on every build.
codesign --force --sign - "$app"
echo "Built $app"

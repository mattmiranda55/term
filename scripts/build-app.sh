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

# macOS ties the Accessibility permission to this signature, so ad-hoc signing would lose it on every build.
codesign --force --sign "Apple Development" "$app"
echo "Built $app"

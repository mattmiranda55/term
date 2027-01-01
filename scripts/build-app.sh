#!/bin/bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
"$root/scripts/get-rune.sh"

cd "$root"
cargo build --release --locked

app="$root/build/Term.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$root/build/rune/release/term" "$app/Contents/MacOS/Term"
cp Info.plist "$app/Contents/Info.plist"
cp icon/AppIcon.icns "$app/Contents/Resources/AppIcon.icns"
cp fonts/OFL.txt "$app/Contents/Resources/Paper Mono License.txt"

# Ad-hoc on purpose: never sign with a certificate from the keychain.
codesign --force --sign - "$app"
echo "Built $app"

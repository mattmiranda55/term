#!/bin/bash
# Puts build/Term.app in build/Term-macOS-arm64.dmg, with a window that shows where to drag it.
# With --arrange, Finder places everything in that window again and saves that as installer/dmg-window. Do this after
# changing the sizes here. macOS asks whether the terminal can control Finder.
set -euo pipefail

cd "$(dirname "$0")/.."
stop() { echo "$1" >&2; exit 1; }
image="build/Term-macOS-arm64.dmg"
[ -d build/Term.app ] || stop "There is no build/Term.app. Run scripts/build-app.sh --release first."

files="$(mktemp -d)"
trap 'rm -rf "$files"' EXIT
mkdir "$files/image" "$files/image/.background"
ditto build/Term.app "$files/image/Term.app"
ln -s /Applications "$files/image/Applications"
cp installer/dmg-background.tiff "$files/image/.background/background.tiff"

if [ "${1:-}" = "--arrange" ]; then
    # The saved window finds its picture by the name of the disk.
    [ ! -e /Volumes/Term ] || stop "Eject the disk Term first."
    hdiutil create -quiet -volname Term -srcfolder "$files/image" -fs HFS+ -format UDRW "$files/window.dmg"
    hdiutil attach -quiet -noautoopen "$files/window.dmg"
    osascript - <<'SCRIPT' || { hdiutil detach -quiet /Volumes/Term; stop "Finder did not arrange the window."; }
        with timeout of 60 seconds
            tell application "Finder" to tell disk "Term"
                open
                set theWindow to container window
                set current view of theWindow to icon view
                set toolbar visible of theWindow to false
                set statusbar visible of theWindow to false
                -- The title bar is part of the height.
                set bounds of theWindow to {300, 200, 860, 652}
                set options to icon view options of theWindow
                set arrangement of options to not arranged
                set icon size of options to 112
                set text size of options to 13
                set background picture of options to file ".background:background.tiff"
                set position of item "Term.app" to {170, 140}
                set position of item "Applications" to {390, 140}
                update without registering applications
                delay 2
                close
            end tell
        end timeout
SCRIPT
    sync
    sleep 2
    cp /Volumes/Term/.DS_Store installer/dmg-window
    hdiutil detach -quiet /Volumes/Term
fi

cp installer/dmg-window "$files/image/.DS_Store"
rm -f "$image"
hdiutil create -quiet -volname Term -srcfolder "$files/image" -fs HFS+ -format ULFO "$image"
echo "Built $image"

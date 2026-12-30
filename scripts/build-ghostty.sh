#!/bin/bash
set -euo pipefail

GHOSTTY_TAG="v1.4.0"
GHOSTTY_COMMIT="83fb95624b0439ee660c2679b43b38c8b63769cd"

root="$(cd "$(dirname "$0")/.." && pwd)"
source_dir="$root/vendor/ghostty"

if [ ! -d "$source_dir/.git" ]; then
    mkdir -p "$root/vendor"
    git clone --depth 1 --branch "$GHOSTTY_TAG" https://github.com/ghostty-org/ghostty.git "$source_dir"
fi

actual_commit="$(git -C "$source_dir" rev-parse HEAD)"
if [ "$actual_commit" != "$GHOSTTY_COMMIT" ]; then
    echo "error: vendor/ghostty is at $actual_commit, expected $GHOSTTY_COMMIT ($GHOSTTY_TAG)." >&2
    echo "Delete vendor/ghostty and run this script again." >&2
    exit 1
fi

cd "$source_dir"
for patch in "$root"/patches/*.patch; do
    if git apply --reverse --check "$patch" 2>/dev/null; then
        echo "Already applied: $(basename "$patch")"
    else
        git apply "$patch"
        echo "Applied: $(basename "$patch")"
    fi
done

zig build \
    -Doptimize=ReleaseFast \
    -Dsentry=false \
    -Di18n=false \
    -Demit-xcframework=true \
    -Demit-macos-app=false \
    -Dxcframework-target=native

rm -rf "$root/vendor/GhosttyKit.xcframework"
cp -R "$source_dir/macos/GhosttyKit.xcframework" "$root/vendor/GhosttyKit.xcframework"
echo "Built vendor/GhosttyKit.xcframework from Ghostty $GHOSTTY_TAG"

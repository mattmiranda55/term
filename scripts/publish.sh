#!/bin/bash
# Publishes the draft of the version in Cargo.toml once GitHub has added the Windows app, and signs it for the updates.
# scripts/release.sh runs this. Run it again if it was interrupted.
set -euo pipefail

cd "$(dirname "$0")/.."
stop() { echo "$1" >&2; exit 1; }

key="${TERM_UPDATE_KEY:-$HOME/.config/term/update-key}"
[ -f "$key" ] || stop "The key for updates is not at $key."
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml)"
tag="v$version"
[ "$(gh release view "$tag" --json isDraft --jq .isDraft)" = "true" ] || stop "There is no draft of $tag."

find_build() { gh run list --workflow windows.yml --branch "$tag" --limit 1 --json databaseId --jq '.[].databaseId'; }
echo "Waiting for the Windows build of $tag."
until build="$(find_build)" && [ -n "$build" ]; do sleep 5; done
gh run watch "$build" --exit-status --interval 20 > /dev/null || stop "The Windows build failed: gh run view $build"

files="build/release-$version"
rm -rf "$files"
gh release download "$tag" --dir "$files" --pattern Term-macOS-arm64.zip --pattern Term-Setup.exe
cmp "$files/Term-macOS-arm64.zip" build/Term-macOS-arm64.zip || stop "The macOS app on GitHub is not the one from this Mac."

address="https://github.com/mattmiranda55/term/releases/download/$tag"
IFS=. read -r major minor patch <<< "$version"
# The names must be the same as in src/update.rs.
scripts/update-tool.sh manifest --app term --artifact app --channel stable --version "$version" \
    --sequence "$((major * 1000000 + minor * 1000 + patch))" --key-file "$key" --out "$files/latest.json" \
    --target "darwin-aarch64=$files/Term-macOS-arm64.zip@$address/Term-macOS-arm64.zip" \
    --target "windows-x86_64=$files/Term-Setup.exe@$address/Term-Setup.exe"
gh release upload "$tag" "$files/latest.json" --clobber
gh release edit "$tag" --draft=false
echo "Published $tag."

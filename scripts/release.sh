#!/bin/bash
# Releases the version in Cargo.toml: this Mac builds the macOS app, GitHub Actions adds the Windows app, and this Mac
# signs both and publishes.
set -euo pipefail

cd "$(dirname "$0")/.."
stop() { echo "$1" >&2; exit 1; }
. scripts/vault.sh

version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml)"
tag="v$version"
[ "$(plutil -extract CFBundleShortVersionString raw Info.plist)" = "$version" ] \
    || stop "Info.plist and Cargo.toml have different versions."
[ "$(uname -m)" = "arm64" ] || stop "Run this on a Mac with Apple silicon."
[ -z "$(git status --porcelain)" ] || stop "Commit your changes first."
git fetch --quiet --tags origin main
[ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || stop "Push main first, and release from main."
[ -z "$(git tag --list "$tag")" ] || stop "$tag is already released. Raise the version in Cargo.toml and Info.plist."
[ -s update-key.pub ] || stop "There is no key for updates. Run scripts/make-update-key.sh first."
# Now, so that nothing has to wait for the password later.
unlock_vault
check_key
releases="$(gh release list --limit 100 --json tagName --jq '.[].tagName')"
if grep -qxF "$tag" <<< "$releases"; then
    stop "There is already a draft of $tag. Delete it on GitHub first."
fi

scripts/build-app.sh --release
archive="build/Term-macOS-arm64.zip"
rm -f "$archive"
ditto -c -k --keepParent build/Term.app "$archive"
scripts/build-dmg.sh
# Nobody should open this one by mistake, because the next release replaces it.
rm -r build/Term.app

notes='- `Term-macOS-arm64.dmg` is for a Mac with Apple silicon. macOS blocks it the first time: see [how to open it](https://github.com/mattmiranda55/term#download).
- `Term-Setup.exe` installs Term on Windows, without an admin password. Windows warns about it the first time: see [how to open it](https://github.com/mattmiranda55/term#download).
- `Term-Windows-x64.exe` is the same app without the installer.
- `Term-macOS-arm64.zip` and `latest.json` are for copies of Term that update themselves.'

# The draft must exist before the tag, because the tag starts the Windows build that adds to it.
gh release create "$tag" build/Term-macOS-arm64.dmg "$archive" --draft --target "$(git rev-parse HEAD)" --title "Term $version" \
    --notes "$notes" --generate-notes
git tag "$tag"
git push origin "$tag"
scripts/publish.sh

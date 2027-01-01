#!/bin/bash
# Runs Rune's tool for signed updates, from the same commit as the rest of Rune in Cargo.toml.
set -euo pipefail

cd "$(dirname "$0")/.."
commit="$(sed -n 's/^rune-update = .*rev = "\([0-9a-f]*\)".*/\1/p' Cargo.toml | sort -u)"
folder="$PWD/build/tools/$commit"
if [ ! -x "$folder/bin/rune-update-sign" ]; then
    cargo install --quiet --locked --git https://github.com/anomalyco/rune --rev "$commit" --root "$folder" \
        --no-default-features --features manifest-sign --bin rune-update-sign rune-update >&2
fi
exec "$folder/bin/rune-update-sign" "$@"

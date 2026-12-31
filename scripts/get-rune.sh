#!/bin/bash
# Clones Rune into vendor/rune, at the commit that Term is built with.
set -euo pipefail

RUNE_COMMIT="d139a5fbb6fb49b76dc804aecb3fb7d6dbf3589c"

source_dir="$(cd "$(dirname "$0")/.." && pwd)/vendor/rune"

if [ ! -d "$source_dir/.git" ]; then
    git init --quiet "$source_dir"
    git -C "$source_dir" fetch --depth 1 https://github.com/anomalyco/rune.git "$RUNE_COMMIT"
    git -C "$source_dir" checkout --quiet FETCH_HEAD
fi

actual_commit="$(git -C "$source_dir" rev-parse HEAD)"
if [ "$actual_commit" != "$RUNE_COMMIT" ]; then
    echo "error: vendor/rune is at $actual_commit, expected $RUNE_COMMIT." >&2
    echo "Delete vendor/rune and run this script again." >&2
    exit 1
fi

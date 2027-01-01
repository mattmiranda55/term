#!/bin/bash
# Makes the key that signs updates, once. Installed copies of Term only accept updates that are signed with it.
set -euo pipefail

cd "$(dirname "$0")/.."
key="${TERM_UPDATE_KEY:-$HOME/.config/term/update-key}"
mkdir -p "$(dirname "$key")"
# This fails when there is a key already.
made="$(scripts/update-tool.sh keygen --out "$key")"
sed -n 's/^public_key_hex: //p' <<< "$made" > update-key.pub
echo "The secret key is in $key. Keep a copy somewhere safe, and never share it."
echo "The public key is in update-key.pub. Commit that file."

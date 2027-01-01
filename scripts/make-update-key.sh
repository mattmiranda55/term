#!/bin/bash
# Makes the key that signs updates, once, and keeps it in Bitwarden. Installed copies of Term only accept updates that
# are signed with it. The secret half is never shown or written to a file.
set -euo pipefail

cd "$(dirname "$0")/.."
stop() { echo "$1" >&2; exit 1; }
. scripts/vault.sh

[ ! -s update-key.pub ] || stop "There is a key already."
unlock_vault
bw sync > /dev/null
[ "$(bw list items --search "$item" | jq length)" = 0 ] || stop "Bitwarden has an item named $item already."

made="$(scripts/update-tool.sh keygen)"
# Through pipes, because other programs can see the arguments of a command.
printf '%s\n' "$made" | jq --raw-input --slurp --arg name "$item" '
    def value(key): capture("(^|\n)" + key + ": (?<value>\\S+)").value;
    {
        organizationId: null, collectionIds: null, folderId: null, type: 1, name: $name,
        notes: "Signs the updates of Term. Without it, installed copies cannot be updated anymore.",
        favorite: false, fields: [], reprompt: 0,
        login: {uris: [], username: value("public_key_hex"), password: value("secret_key_base64"), totp: null}
    }' | bw encode | bw create item > /dev/null
printf '%s\n' "$made" | sed -n 's/^public_key_hex: //p' > update-key.pub
check_key
echo "The key is in Bitwarden as \"$item\". Its public half is in update-key.pub."

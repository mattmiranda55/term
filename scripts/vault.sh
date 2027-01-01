# The Bitwarden item with the key that signs updates. Other scripts read this file, it does nothing alone.

item="Term update key"

# Asks for the master password when the vault is locked. Only this script and what it starts can then read the vault.
unlock_vault() {
    command -v bw > /dev/null || stop "This needs the Bitwarden CLI, bw."
    case "$(bw status | jq -r .status)" in
        unlocked) ;;
        locked)
            BW_SESSION="$(bw unlock --raw)" || stop "Bitwarden is still locked."
            export BW_SESSION
            ;;
        *) stop "Log in to Bitwarden first: bw login" ;;
    esac
}

# The public half is the user name of the item.
check_key() {
    [ "$(bw get username "$item")" = "$(cat update-key.pub)" ] \
        || stop "The key in Bitwarden does not belong to update-key.pub."
}

# Planned features

Nothing here is built yet.

- **Update itself.** On macOS and Windows, Term checks GitHub for a new release, asks before it installs one, and opens again. Term has no Apple or Microsoft certificate, so each update has to be signed with our own key, and Term must refuse one that does not match. Rune has a crate for this, `rune-update`.
- **Continue more AI tools.** Only Pi tells terminals how to continue its session (OSC 7577). The others need nothing new in Term once they do.

## Windows

The Windows version still has to be tried by a person on a PC. What it lacks compared to macOS is listed in the [README](README.md#build-for-windows).

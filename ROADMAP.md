# Planned features

Nothing here is built yet.

- **Alert when a long command finishes.** For a command that ran longer than about 30 seconds in a tab you are not looking at. The alert says whether it failed. This needs a small addition to the shell's setup, and Term will ask before it changes anything.
- **Resume AI sessions.** After a restart, continue the session of an AI tool that was running in a terminal. First we need to check which tools report their session (OSC 7577).
- **Send a tab to the overlay.** A shortcut that moves a tab from a window into the overlay.
- **Offer to move to Applications.** When a downloaded copy is opened from another folder on a Mac, Term asks whether to move itself to Applications, then opens again from there. macOS often runs a new download from a hidden, read-only place, so Term has to find the real file first.
- **Update itself.** On macOS and Windows, Term checks GitHub for a new release, asks before it installs one, and opens again. Term has no Apple or Microsoft certificate, so each update has to be signed with our own key, and Term must refuse one that does not match. This comes after the move to Applications and the Windows installer, because an update needs a fixed place to go.

## Windows

- **Installer.** `Term-Setup.exe`, made with Inno Setup in GitHub Actions and added to each release next to the plain `.exe`. It installs for one user without an admin password, adds Term to the Start menu and can be uninstalled under Installed apps.

The Windows version still has to be tried on a PC. What it lacks compared to macOS is listed in the [README](README.md#build-for-windows).

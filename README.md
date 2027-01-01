<p align="center">
  <img src="docs/icon.png" width="128" alt="">
</p>

<h1 align="center">Term</h1>

<p align="center">
  A terminal with normal windows, and an overlay that opens on top of whatever you are using.<br>
  The name is a placeholder.
</p>

<p align="center">
  <a href="https://github.com/mattmiranda55/term/actions/workflows/windows.yml"><img src="https://github.com/mattmiranda55/term/actions/workflows/windows.yml/badge.svg" alt="Windows build"></a>
</p>

![A window with two terminals side by side. The sidebar lists the sessions on each machine, and one of them needs you.](docs/window.png)

- **Overlay:** Cmd+` drops a terminal over the app you are in, and hides it again.
- **Splits you can drag:** drop a tab onto a terminal to put them side by side, or out of the window to give it its own.
- **Machines:** the sidebar groups sessions by the machine they are on, and connects to the hosts in `~/.ssh/config`. Give a machine a color, such as red for production, and its terminals are tinted with it.
- **AI tools:** see which ones are working and which ones need you, and get an alert when you are looking elsewhere. After a restart, Term opens the session again in tools that support it.
- **Past commands and templates:** search everything you ran before, and turn a short name into a whole command with blanks to fill in.
- **Long commands:** get an alert when a command that took a while finishes or fails in a terminal you are not looking at.
- **Layouts:** save a tab with its splits, folders and ssh connections, and open it again with a shortcut.
- **Quiet when idle:** nothing is drawn until something changes.

It is written in Rust with [Rune](https://github.com/anomalyco/rune), and uses Ghostty's `libghostty-vt` for the terminal itself.

## The overlay

![The overlay with one tab, showing a finished test run](docs/overlay.png)

It has its own tabs, and a button that turns a tab into a window. Drag its free edges to resize it. The settings choose the edge of the screen it opens from and how much shows through.

"Make room" in its settings shrinks the window you are using while the overlay is open. macOS asks for Accessibility permission first. The build is signed without a certificate, so macOS can ask again after a rebuild.

## Jump to anything

![The jump box over a terminal that is tinted red, because it is connected to a machine with that color](docs/jump.png)

Cmd+K finds a session, a layout or a machine by name.

## Past commands and templates

![The box with three templates and a list of past commands over a terminal](docs/commands.png)

Cmd+Shift+H searches the commands you ran before, from the history of zsh, bash and PowerShell on this computer. Return types the command at the prompt without running it, so you can change it first. What you already typed at the prompt is the first search.

A template is a command with blanks, such as `git checkout {{branch}}` or `docker logs -f --tail {{lines=100}} {{container}}`. Give it a short name in the settings, type that name at the prompt and press Tab. Term then asks for the blanks:

- Tab goes to the next blank, and Return types the finished command.
- Up brings back values from your history that you used in the same command before.
- `{{lines=100}}` starts with a value. A name that is there twice is asked once.

To make a template from a past command, press Tab on it in the search. Templates also work over ssh, because Term types them like you would. Tab does what it always did when the line is anything other than a short name.

## Shortcuts

| Keys | What they do |
| --- | --- |
| Cmd+` | Show, focus or hide the overlay, from any app |
| Cmd+Shift+` | Go to the session that most needs you, from any app |
| Cmd+K | Jump to a session, layout or machine |
| Cmd+Shift+H | Search past commands and templates |
| Short name, then Tab | Open a template |
| Cmd+Ctrl+S | Show or hide the sidebar |
| Cmd+N, Cmd+T | New window, new tab |
| Cmd+D, Cmd+Shift+D | Split to the right, split below |
| Cmd+Option+arrow | Move between splits |
| Cmd+Shift+[ and ], Cmd+1 to 9 | Switch tabs |
| Cmd+Shift+O | Move the tab to the overlay. Splits become separate tabs |
| Cmd+W | Close the terminal that has the keyboard |
| Cmd+R | Connect to the last machine again |
| Cmd+Shift+S | Save the tab as a layout |
| Cmd+Option+1 to 9 | Open a layout in a new tab |
| Cmd+F | Find text, also in the history |
| Return, Shift+Return | Next older match, next newer match |
| Cmd+plus, Cmd+minus, Cmd+0 | Larger, smaller and normal text |
| Cmd+Shift+K | Clear the screen |
| Cmd+click | Open a web link, a mail link or a file |
| Cmd+, | Settings: themes, colors, font, cursor, overlay, layouts, templates, start at login |

## Download

Each version on the [Releases page](https://github.com/mattmiranda55/term/releases) has these downloads:

- `Term-macOS-arm64.dmg` for a Mac with Apple silicon. Open it and drag Term to Applications.
- `Term-Setup.exe` for Windows 10 or 11. It installs Term for you alone, without an admin password.
- `Term-Windows-x64.exe`, the same app without the installer.
- `Term-macOS-arm64.zip` and `latest.json`, which Term uses to update itself.

On a Mac, Term is not signed with an Apple developer certificate or checked by Apple, so macOS blocks a downloaded copy the first time you open it. To open it anyway:

1. Try to open Term, then close the warning.
2. Go to System Settings > Privacy & Security, scroll down and click Open Anyway.
3. Confirm with your password.

Term then asks whether to move itself to Applications. It asks only once.

Windows does not know Term either, and can show "Windows protected your PC". Click More info, then Run anyway.

A copy you build yourself opens without the warning.

Term looks for a new version when it starts and once a day. An Update button then shows at the top of each window. It asks first, and then Term installs the new version and opens again. Turn this off in Settings under General. `Term-Windows-x64.exe` cannot replace itself, so its button opens the download page. Version 0.1.0 does not look for updates yet.

## Good to know

- Pick the shell and the folder that new windows start in, in Settings under General.
- New tabs and splits start in the folder you are in. A split of a terminal that is connected with ssh connects to the same machine.
- Dragging selects text and copies it. A double click picks a word and a triple click a line. Option selects a rectangle, and Shift selects when a program has the mouse.
- When an ssh connection is lost, a bar at the bottom of the terminal says so. Cmd+R types the same ssh command again. It also works on a connection that hangs, and asks before it closes one that is open.
- A file name such as `src/app.rs:42` opens in your editor at that line. Pick the editor in Settings under General. This does not work for files on another machine.
- The sidebar shows the splits of a tab in one row, or one row on each machine when they are on different ones.
- Right-click a machine in the sidebar to give it a color.
- In Settings under Appearance, save your own colors as a theme, or import a theme file from Ghostty or iTerm2.
- Pasting text that could run a command asks first.
- Each terminal keeps about 10,000 lines of history.
- After you quit, the next start opens the same windows, tabs and splits in the same folders, and connects ssh again. Old output is gone, and programs do not start again, except for the ones in the next point.
- An AI tool that tells Term how to continue its session opens that session again after a restart. Pi does this since version 1.7. Claude Code, Codex, OpenCode and Gemini CLI do not yet. Turn it off in Settings under General. This works only on macOS for now, and not over ssh.
- Alerts for long commands are off until you turn them on in Settings under General. They are for commands that ran longer than 30 seconds. zsh and bash 4.4 or newer need a few lines in their setup file. Term shows you the lines and asks before it adds or removes them. In other shells, such as PowerShell and the older bash that comes with macOS, Term watches the programs that run. It does not notice commands that the shell runs itself there, and on macOS it cannot tell whether a program failed.
- Closing the last window leaves the app running. Click the Dock icon to open one again.

## Build for macOS

Needs Xcode, [rustup](https://rustup.rs) and Zig 0.17. The first build downloads Rune.

```bash
scripts/build-app.sh
```

```bash
open "build/Term Dev.app"
```

This makes Term Dev, an app of its own with a green icon. It has its own settings and windows, so it can run next to the Term that you use. Its shortcuts for the overlay and the waiting session also need Option: Cmd+Option+` and Cmd+Option+Shift+`. It does not look for updates. `cargo run` uses the same settings. To build Term itself, add `--release` to the script.

## Build for Windows

GitHub Actions also builds `term.exe` and the installer after every push, for trying a change before a release. Open the newest run on the [Windows page](https://github.com/mattmiranda55/term/actions/workflows/windows.yml) and download `term-windows-setup` or `term-windows-x64` at the bottom. GitHub asks you to sign in first, and keeps each download for 90 days.

To build it yourself, install [rustup](https://rustup.rs), the Visual Studio C++ build tools, Zig 0.17 and Git, then run:

```bash
cargo build --release
```

The installer is made with [Inno Setup](https://jrsoftware.org/isinfo.php) from `installer/Term.iss`. After each build, GitHub Actions installs Term, opens it, types a command, brings back a past one, opens a tab in the same folder, opens a file with a click, closes a terminal with a running program, splits it, opens the overlay, takes pictures of the screen, installs over it, updates it while it is open, goes through the installer's window and uninstalls it (`installer/test.ps1`).

Term starts Command Prompt unless you pick another shell, such as Git Bash or PowerShell, in Settings under General.

Shortcuts use Ctrl+Shift in place of Cmd, and Alt in place of Shift or Option. The overlay opens with Ctrl+`, and Ctrl+Shift+` goes to the session that needs you. Ctrl+Shift+H searches past commands.

The Windows version compiles, but it has not been used on a PC yet. These are missing there:

- "Make room".
- Continuing AI sessions after a restart.
- Reading which folder PowerShell is in, because PowerShell does not tell Windows. New tabs and splits from it start in the start folder from the settings, unless a program is running.

## Decisions

- The overlay never becomes the active app, so the app behind it stays in front. From the top edge it drops out of the notch.
- Only the overlay is translucent. Windows are solid.
- Tabs are our own, because macOS tabs cannot be dropped onto a terminal to split it.
- The sidebar reads hosts from `~/.ssh/config` and never writes to it. Machines added in Term are kept in its own settings, without passwords.
- Connecting types `ssh` into a new local shell, so you are back at a local prompt when the connection ends.
- Closing a window, tab or split ends its shell and everything running in it. Hiding the overlay does not.
- AI tools tell Term whether they are working, need you or are done through the program status messages (OSC 7501), an open standard. Claude Code, Codex, Copilot CLI, OpenCode, Pi, Crush, Goose, Qwen Code and OpenClaw send them. There is nothing to install in them, and nothing in Term is made for only one of them.
- Programs that send no status can still send a notification (OSC 9 or OSC 777) or ring the bell. Both mark the terminal until you look at it, and a notification also becomes an alert. Gemini CLI sends notifications once `general.enableNotifications` is on in its settings. Neither one says whether the program needs you or is done, so Term does not guess. They are ignored from a program that sends a status.
- On Windows, Term never looks for a file on another machine that a program printed, such as `\\server\file`, because looking already sends your login there.
- Programs tell Term how to continue them through the Program Resume Protocol (OSC 7577), also an open standard. Term only believes a program that runs in that terminal and knows its secret token. The command goes to the program without passing through the shell, so nothing in it can run as something else.
- Shells report their commands through OSC 133, which other terminals use too.
- The app is signed ad hoc, never with a certificate. Updates are signed with our own key instead, and Term refuses one without the right signature.

## Release

Set the new version in `Cargo.toml` and `Info.plist`, run `cargo check` so that `Cargo.lock` follows, commit and push. Then run this on a Mac with Apple silicon:

```bash
scripts/release.sh
```

It builds the Mac app here and puts it in a draft release. GitHub Actions then builds the Windows app and its installer and adds them to the draft. The script waits for that, signs both for the updates and publishes the release. If it was interrupted while it waited, run `scripts/publish.sh`.

The key for the signatures is in Bitwarden as "Term update key", and never in this repository. The scripts read it with the [Bitwarden CLI](https://bitwarden.com/help/cli/) and ask for your master password when the vault is locked. `scripts/make-update-key.sh` made it. Without that key, installed copies cannot be updated anymore.

## Tests

These run without opening a window.

```bash
cargo test
```

Time 100 MB of output, without drawing it:

```bash
cargo test --release speed -- --ignored --nocapture
```

Draw a screen to a file. `--list-windows` shows the names that `--window` takes. The pictures above come from the scene `readme`.

```bash
cargo run -- --scene readme --list-windows
```

```bash
cargo run -- --window window-12 --snap docs/window.png --scene readme --scale 2
```

The steps to measure CPU use, and to compare it with iTerm2, are in [benchmarks/README.md](benchmarks/README.md).

## Parts

- [Rune](https://github.com/anomalyco/rune) for the window and everything in it, at the commit in `Cargo.toml`.
- [libghostty-rs](https://github.com/uzaaft/libghostty-rs) for the terminal, which builds Ghostty's `libghostty-vt` with Zig.
- [portable-pty](https://crates.io/crates/portable-pty) for the shell process.
- [Paper Mono](https://github.com/paper-design/paper-mono) 1.000, the standard font, in `fonts`. It is under the SIL Open Font License.

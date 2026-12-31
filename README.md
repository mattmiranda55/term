# term (working name)

A personal macOS terminal with normal windows, plus an overlay that opens on top of whatever you are using. It is written in Rust with [Rune](https://github.com/anomalyco/rune), so that it can run on Windows later.

The first version was written in Swift. It is on the `swift-app` branch and is no longer updated.

## Build

Needs Xcode, [rustup](https://rustup.rs) and Zig 0.17. The first build downloads Rune.

```bash
scripts/build-app.sh
```

```bash
open build/Term.app
```

Quit the Swift version first if it is running. Both use Cmd+`.

The icon is drawn in `icon/icon.svg`. After changing it, make the icon file again and build:

```bash
scripts/build-icon.swift
```

## Using it

- Cmd+` opens the overlay, focuses it when another app has the keyboard, or hides it. It has its own tabs, and a button that turns a tab into a window.
- Drag the free edges of the overlay to resize it. The settings choose the edge of the screen it opens from.
- "Make room" in the overlay's settings shrinks the window you are using while the overlay is open. macOS asks for
  Accessibility permission first. The build is signed without a certificate, so macOS can ask again after a rebuild.
- Dragging selects text and copies it. A double click picks a word and a triple click a line. Option selects a rectangle, and Shift selects when a program has the mouse.
- Cmd+C, Cmd+V and Cmd+A copy, paste and select all. Pasting text that could run a command asks first. Cmd+Shift+K clears the screen.
- Cmd+click opens web and mail links.
- Cmd+F finds text in the terminal and in its history, which keeps about 10,000 lines. Return or Cmd+G goes to the next older match, and Shift+Return or Cmd+Shift+G to the next newer one. Escape closes the bar.
- Cmd+T opens a tab and Cmd+N a window. Cmd+D splits to the right and Cmd+Shift+D below. New tabs and splits start in the folder you are in. A split of a terminal that is connected with ssh connects to the same machine. Cmd+W closes the terminal that has the keyboard.
- Cmd+plus and Cmd+minus change the text size everywhere, and Cmd+0 puts it back.
- Cmd+Shift+[ and ] and Cmd+1 to 9 switch tabs. Cmd+Option and an arrow key moves between splits.
- Cmd+Shift+S saves the tab you are in as a layout: its splits, their sizes, the folder of each terminal and its ssh connection. Cmd+Option+1 to 9 opens a layout in a new tab, and Cmd+K finds it by name. The settings list them and can remove them.
- Drag a tab along the row, onto a terminal, or out of the window. Drag the grip at the top of a terminal to move only that one.
- After you quit, the next start opens the same windows, tabs and splits in the same folders, and connects ssh again. Programs do not start again, and old output is gone.
- Closing the last window leaves the app running. Click the Dock icon to open one again.
- Cmd+Ctrl+S shows the sidebar: every session by machine, with buttons to connect to the hosts in `~/.ssh/config` and
  to the machines you add. Right-click a machine for more.
- Cmd+K jumps to a session or connects to a machine.
- Cmd+Shift+` goes to the AI tool that most needs you, from any app. A session you are not looking at also
  sends an alert when it needs you.
- The icon in the menu bar opens a window, the overlay or the settings.
- Cmd+, opens the settings: themes, your own colors, font, cursor, how the overlay looks, and start at login.
- Cmd+Q quits.

## Decisions

- The overlay never becomes the active app, so the app behind it stays in front. From the top edge it drops out of the notch.
- Only the overlay is translucent. Windows are solid.
- Tabs are our own, because macOS tabs cannot be dropped onto a terminal to split it.
- The sidebar reads hosts from `~/.ssh/config` and never writes to it. Machines added in Term are kept in its own settings, without passwords.
- Connecting types `ssh` into a new local shell, so you are back at a local prompt when the connection ends.
- Closing a window, tab or split ends its shell and everything running in it. Hiding the overlay does not.
- AI tools tell Term whether they are working, need you or are done through the program status messages (OSC 7501), an open standard. Claude Code, Codex, Copilot CLI, OpenCode, Pi, Crush, Goose, Qwen Code and OpenClaw send them. There is nothing to install in them, and nothing in Term is made for only one of them.
- Programs that send no status can still send a notification (OSC 9 or OSC 777) or ring the bell. Both mark the terminal until you look at it, and a notification also becomes an alert. Gemini CLI sends notifications once `general.enableNotifications` is on in its settings. Neither one says whether the program needs you or is done, so Term does not guess. They are ignored from a program that sends a status.
- The app is signed ad hoc, never with a certificate.

## Tests

These run without opening a window.

```bash
cargo test
```

Time 100 MB of output, without drawing it:

```bash
cargo test --release speed -- --ignored --nocapture
```

Draw a sample screen to a file:

```bash
cargo run -- --scene sample --list-windows
cargo run -- --window window-14 --snap build/window.png --scene sample --scale 2
```

## Left out

"Make room" works on macOS only. On Windows its settings are hidden.

## Parts

- Rune at commit `d139a5f`, cloned into `vendor/rune` by the build script.
- [libghostty-rs](https://github.com/uzaaft/libghostty-rs) for the terminal, which builds Ghostty's `libghostty-vt` with Zig 0.17.
- [portable-pty](https://crates.io/crates/portable-pty) for the shell process.

## Benchmarks

The numbers in [benchmarks/results.md](benchmarks/results.md) compare the Swift version with iTerm2. The steps to repeat them for this version are in [benchmarks/README.md](benchmarks/README.md).

## Opening a downloaded copy

Term is not signed with an Apple developer certificate or checked by Apple, so macOS blocks a downloaded copy the first time you open it. To open it anyway:

1. Try to open Term, then close the warning.
2. Go to System Settings > Privacy & Security, scroll down and click Open Anyway.
3. Confirm with your password.

A copy you build yourself opens without the warning.

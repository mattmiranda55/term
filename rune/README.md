# Rune prototype

A test of [Rune](https://github.com/anomalyco/rune) as the base for a version of Term that runs on Windows and macOS. It has a regular window and the overlay, each with its own tabs. The Swift app does not use anything in this folder.

Build it from the repository root:

```bash
scripts/build-rune.sh
```

Open it. The regular window appears, and the overlay waits for its shortcut:

```bash
open "build/Term Rune.app"
```

- Ctrl+` opens the overlay, focuses it when another app has the keyboard, or hides it. It has its own tabs, and a button that turns a tab into a window.
- Drag the free edges of the overlay to resize it. The settings choose the edge of the screen it opens from.
- "Make room" in the overlay's settings shrinks the window you are using while the overlay is open. macOS asks for
  Accessibility permission first. The build is signed without a certificate, so macOS can ask again after a rebuild.
- Dragging selects text and copies it. A double click picks a word and a triple click a line. Option selects a rectangle, and Shift selects when a program has the mouse.
- Cmd+C, Cmd+V and Cmd+A copy, paste and select all. Pasting text that could run a command asks first. Cmd+Shift+K clears the screen.
- Cmd+click opens web and mail links.
- Cmd+T opens a tab and Cmd+N a window. Cmd+D splits to the right and Cmd+Shift+D below. Cmd+W closes the terminal that has the keyboard.
- Cmd+Shift+[ and ] and Cmd+1 to 9 switch tabs. Cmd+Option and an arrow key moves between splits.
- Drag a tab along the row, onto a terminal, or out of the window. Drag the grip at the top of a terminal to move only that one.
- Closing the last window leaves the app running. Click the Dock icon to open one again.
- Cmd+Ctrl+S shows the sidebar: every session by machine, with buttons to connect to the hosts in `~/.ssh/config` and
  to the machines you add. Right-click a machine for more.
- Cmd+K jumps to a session or connects to a machine.
- Ctrl+Shift+` goes to the Claude Code session that most needs you, from any app. A session you are not looking at also
  sends an alert when it needs you.
- The icon in the menu bar opens a window, the overlay or the settings.
- Cmd+, opens the settings: themes, your own colors, font, cursor, how the overlay looks, and start at login.
- Cmd+Q quits.

## Tests

These run without opening a window. Run them from `rune/`.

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
cargo run -- --window window-12 --snap ../build/window.png --scene sample --scale 2
```

## Left out

"Make room" works on macOS only. On Windows its settings are hidden.

## Parts

- Rune at commit `d139a5f`, cloned into `vendor/rune` by the build script.
- [libghostty-rs](https://github.com/uzaaft/libghostty-rs) for the terminal, which builds Ghostty's `libghostty-vt` with Zig 0.17.
- [portable-pty](https://crates.io/crates/portable-pty) for the shell process.

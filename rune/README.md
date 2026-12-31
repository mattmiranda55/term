# Rune prototype

A test of [Rune](https://github.com/anomalyco/rune) as the base for a version of Term that runs on Windows and macOS. It has a regular window and the overlay, with one shell each. The Swift app does not use anything in this folder.

Build it from the repository root:

```bash
scripts/build-rune.sh
```

Open it. The regular window appears, and the overlay waits for its shortcut:

```bash
open "build/Term Rune.app"
```

- Ctrl+` opens the overlay, focuses it when another app has the keyboard, or hides it.
- Dragging selects text and copies it. A double click picks a word and a triple click a line. Option selects a rectangle, and Shift selects when a program has the mouse.
- Cmd+C, Cmd+V and Cmd+A copy, paste and select all. Pasting text that could run a command asks first. Cmd+Shift+K clears the screen.
- Cmd+click opens web and mail links.
- Closing the regular window ends its shell and leaves the app running. Click the Dock icon to open it again.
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
cargo run -- --window window --snap ../build/window.png --scene sample --scale 2
```

## Left out

Tabs, splits, a second regular window, settings, and the notch shape. With a US keyboard, Option+E, I, N, U and ` start an accent, where the Swift app sends them as Alt. The regular window resizes freely instead of one character at a time.

## Parts

- Rune at commit `d139a5f`, cloned into `vendor/rune` by the build script.
- [libghostty-rs](https://github.com/uzaaft/libghostty-rs) for the terminal, which builds Ghostty's `libghostty-vt` with Zig 0.17.
- [portable-pty](https://crates.io/crates/portable-pty) for the shell process.

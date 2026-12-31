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
- Cmd+V pastes.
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

Text selection and copy, mouse input for programs, links, tabs, splits, a second regular window, settings, input methods, and the notch shape. The regular window resizes freely instead of one character at a time.

## Parts

- Rune at commit `d139a5f`, cloned into `vendor/rune` by the build script.
- [libghostty-rs](https://github.com/uzaaft/libghostty-rs) for the terminal, which builds Ghostty's `libghostty-vt` with Zig 0.17.
- [portable-pty](https://crates.io/crates/portable-pty) for the shell process.

# Rune prototype

A test of [Rune](https://github.com/anomalyco/rune) as the base for a version of Term that runs on Windows and macOS. It has the overlay and one shell. The Swift app does not use anything in this folder.

Build it from the repository root:

```bash
scripts/build-rune.sh
```

Open it. No window appears until you press the shortcut:

```bash
open "build/Term Rune.app"
```

- Ctrl+` opens the overlay, focuses it when another app has the keyboard, or hides it.
- Cmd+V pastes.
- Cmd+Q quits while the overlay has the keyboard.

## Tests

These run without opening a window. Run them from `rune/`.

```bash
cargo test
```

Draw a sample screen to a file:

```bash
cargo run -- --snap ../build/rune.png --scene sample --scale 2
```

## Left out

Text selection and copy, mouse input for programs, links, tabs, splits, settings, resizing, input methods, and the notch shape.

## Parts

- Rune at commit `d139a5f`, cloned into `vendor/rune` by the build script.
- [libghostty-rs](https://github.com/uzaaft/libghostty-rs) for the terminal, which builds Ghostty's `libghostty-vt` with Zig 0.17.
- [portable-pty](https://crates.io/crates/portable-pty) for the shell process.

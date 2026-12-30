# term (working name)

A personal macOS terminal that opens as an overlay on top of whatever you are using, or as a normal window.

## Decisions

- Swift and AppKit, with libghostty as the terminal engine. SwiftTerm is the fallback if benchmarks go badly.
- libghostty is pinned to `v1.4.0`, because its embedding API is internal and changes between releases.
- Changes to libghostty live in `patches/` and are applied by `scripts/build-ghostty.sh`. Recheck them when upgrading Ghostty.
- The overlay opens out of the notch, centered under the menu bar. It never becomes the active app, so the app behind it stays in front.
- The overlay is the default. It is translucent with an opacity slider, and stays on top when unfocused.
- Cmd+Shift+O moves the running shell between the overlay and a normal window. Term reopens in whichever was used last.
- Cmd+` opens or focuses the terminal, or hides it when it is already focused.
- Make room, which shrinks the other window to fit beside the terminal, is an option that is off by default.

## Prototype steps

1. A shell in a window
2. Confirm that idle and hidden terminals draw nothing
3. Overlay, shortcut and opacity
4. Make room for one window
5. App switching and edge cases for make room
6. Benchmarks against iTerm2

## Build

Needs Xcode with the Metal Toolchain (`xcodebuild -downloadComponent MetalToolchain`) and Zig 0.17.

```bash
scripts/build-ghostty.sh
scripts/build-app.sh
open build/Term.app
```

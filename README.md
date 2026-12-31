# term (working name)

A personal macOS terminal with normal windows, plus an overlay that opens on top of whatever you are using.

## Decisions

- Swift and AppKit, with libghostty as the terminal engine. SwiftTerm is the fallback if benchmarks go badly.
- libghostty is pinned to `v1.4.0`, because its embedding API is internal and changes between releases.
- Changes to libghostty live in `patches/` and are applied by `scripts/build-ghostty.sh`. Recheck them when upgrading Ghostty.
- The overlay opens out of the notch, centered under the menu bar. It never becomes the active app, so the app behind it stays in front.
- Term is a normal app that keeps running in the background when its windows are closed. The overlay and each window have their own shells.
- With the sidebar open, a window lists its sessions there, grouped by machine. With it closed, the same sessions are tabs in the title bar.
- Tabs use our own tab bar, because macOS tabs cannot be dropped onto a terminal to split it.
- Sessions are named after their folder. The dot is green at a prompt, yellow while a program runs, and pink on another machine.
- Claude Code tells Term whether it is working, needs you, or is done, through the program status messages (OSC 7501) that Ghostty reads but does not pass on without our patch. Nothing is installed in Claude Code, and any other program that sends them works too.
- When a program needs you, its session says so and shows what it is asking. If you are not looking at that terminal, you also get a Mac notification, and clicking it takes you there. An alert when it finishes is off by default.
- Cmd+Shift+` works in every app and goes to the session that most needs you: waiting for you first, then stopped with an error, then done. Press it again for the next one. It opens the overlay without leaving the app you are in, but a session in a window brings Term to the front and hides the overlay.
- Cmd+K jumps to any session in any window, or connects to a machine. Sessions that need you are listed first. Cmd+Shift+K clears the terminal.
- The overlay has its own tabs but no splits. A button turns the selected tab into a window with its shell still running.
- A tab can be split into terminals side by side or stacked. Tabs and splits can be dragged into each other and between windows. Unfocused splits are dimmed.
- The sidebar lists SSH profiles. It reads hosts from `~/.ssh/config` and never writes to it. Profiles added in Term are kept in its own settings, without passwords.
- The sidebar groups logins that share a server address into one machine.
- The sidebar starts closed. Sessions move to the machine they are on, including when `ssh` was typed by hand.
- Connecting types `ssh` into a new local shell, so you are back at a local prompt when the connection ends.
- Closing a window, tab or split ends its shell and everything running in it, including background jobs. Hiding the overlay does not, and Cmd+W only hides it when one tab is left.
- Start at login is a setting, off by default. Started that way, Term opens no window.
- The default look is plain gray with white text. Settings has 8 themes, custom background, text and cursor colors, the font and its size, and the cursor shape. The colors around the terminal are worked out from the theme.
- Only the overlay is translucent. It has an opacity slider, blurs what is behind it, and stays on top when unfocused. Windows are solid.
- Cmd+` opens or focuses the overlay, or hides it when it is already focused.
- The overlay opens from the top, bottom, left or right of the screen. From the top it drops out of the notch.
- Make room shrinks the window you are using to fit next to the overlay, with a gap you can change, and puts it back when the overlay hides. It is off by default and needs the Accessibility permission.
- With make room on, an app you switch to takes the first window's place, and the first window stays behind it.

## Benchmarks

Term next to iTerm2 on a MacBook Air with an M5. Both windows were the same size and used the same font. 100% CPU is one full core, and lower is better.

| Test | Term | iTerm2 |
| --- | --- | --- |
| Idle, focused | 0.02% CPU | 11% CPU |
| Idle, unfocused | 0% CPU | 1.3% CPU |
| Spinner, focused | 1.2% CPU | 17% CPU |
| Steady output, focused | 2.1% CPU | 21% CPU |
| Steady output, hidden | 0.3% CPU | 12% CPU |
| Printing 100 MB of text | 0.28 s | 3.1 s |

With a game running at 60 fps beside the terminal, neither one slowed it down: no slow frames with Term, iTerm2 or no terminal open. The game was limited to 60 fps, so this does not show what happens above that.

iTerm2 used an everyday profile, not its defaults, and may do better with other settings. The full results are in [benchmarks/results.md](benchmarks/results.md), and the steps are in [benchmarks/README.md](benchmarks/README.md).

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

## Opening a downloaded copy

Term is not signed with an Apple developer certificate or checked by Apple, so macOS blocks a downloaded copy the first time you open it. To open it anyway:

1. Try to open Term, then close the warning.
2. Go to System Settings > Privacy & Security, scroll down and click Open Anyway.
3. Confirm with your password.

A copy you build yourself opens without the warning.

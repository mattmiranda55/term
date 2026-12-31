# Term and iTerm2 benchmarks

Two tests: how much CPU and GPU each terminal uses, and whether either one slows down a game. Results are added to `benchmarks/results.md`.

The other computer has to be a Mac with Apple silicon and macOS 26 or later.

## 1. Set up the computer

1. Install Xcode from the App Store and open it once.
2. Download the Metal Toolchain:

   ```bash
   xcodebuild -downloadComponent MetalToolchain
   ```

3. Install Zig 0.17 and the font Term uses:

   ```bash
   brew install zig
   brew install --cask font-paper-mono
   zig version
   ```

   If `zig version` does not start with `0.17`, the build may fail. This was built with 0.17.1.

4. Clone and build. The first script downloads Ghostty and builds it, so it takes much longer than the second.

   ```bash
   git clone git@github.com:mattmiranda55/term.git
   cd term
   scripts/build-ghostty.sh
   scripts/build-app.sh
   ```

The app is signed ad hoc, so no certificate or Apple ID is needed.

## 2. Make it a fair test

- Plug in the power, turn off Low Power Mode, and quit everything you do not need.
- In iTerm2, use Paper Mono at 13 points and turn off the blinking cursor. Term already does both.
- Turn off transparency and blur in iTerm2.
- Make both windows the same size. `stty size` prints the rows and columns.
- Use one window with one tab in each app, and keep Term's sidebar and overlay closed.
- Keep both windows on the same display.

## 3. CPU and GPU

Run the script from Apple's Terminal, not from the app being tested. Test one app at a time, with the other one quit. Pick a server that is quiet and safe to leave a connection open to.

```bash
open build/Term.app
scripts/benchmark.py run Term
```

It goes through 12 tests: an idle shell, idle SSH, a spinner and steady output, each focused, unfocused and hidden. Each one tells you what to do, gives you 8 seconds to switch windows, then measures for 30 seconds and plays a sound. Do not touch the keyboard or mouse while it measures.

When the script asks for the spinner or steady output, run that command inside the app being tested, from the `term` folder.

Then quit Term, open iTerm2, and run:

```bash
scripts/benchmark.py run iTerm2
```

#### Without typing in the app for every test

Start the worker once inside the app being tested. It connects to the server itself, so that has to work without a password.

```bash
scripts/benchmark.py worker your-server
```

Then, from another terminal, put the window in one state at a time and run the matching command. Each one does all four tests.

```bash
scripts/benchmark.py state Term focused --seconds 15
```

`scripts/benchmark.py job flood` runs the flood in the worker. Run `scripts/benchmark.py job idle` before repeating it.

Last, run this inside each app to time a large amount of output. Do it three times in each, because the first run is often different.

```bash
scripts/benchmark.py flood
```

### Reading the numbers

- 100% CPU is one full core. 100% GPU is the whole GPU.
- Lower is better for everything except the flood speed.
- WindowServer is the part of macOS that puts windows on screen. Everything on screen adds to it, so compare it between the two apps and ignore the number itself.
- `reset` in the GPU column means the counter restarted during the test. Run that one again with `scripts/benchmark.py once Term "Spinner, focused"`.
- Programs running inside the terminal are not counted, only the terminal app.

## 4. Game frame rate

Use the game that slowed down with iTerm2 open.

1. Turn off V-Sync and any frame rate limit in the game. Otherwise a slowdown can hide under the limit.
2. Show the frame rate with the game's own counter. If it has none and uses Metal, this turns on Apple's:

   ```bash
   open --env MTL_HUD_ENABLED=1 -a "Name of the game"
   ```

3. Pick a spot you can return to, such as a save or a replay. Use the same graphics settings and window size every time.
4. For each row below, play the same 60 seconds and write down the average and the lowest frame rate. Do the whole table three times, changing the order, so a warm computer does not make the later rows look worse.

Quit the terminal that is not being tested. For "busy", run `scripts/benchmark.py spinner` in it first.

| Setup | Average | Lowest |
| --- | --- | --- |
| No terminal open | | |
| iTerm2 idle, visible | | |
| iTerm2 busy, visible | | |
| iTerm2 busy, hidden | | |
| Term idle, visible | | |
| Term busy, visible | | |
| Term busy, hidden | | |
| Term overlay open over the game | | |

If the game only runs full screen, the visible rows need a second display. Skip them if there is none, and say so.

To see how much the terminal itself uses while the game runs, start this and switch back to the game:

```bash
scripts/benchmark.py once Term "Game running, terminal idle"
```

## 5. Send the results back

Copy the filled in game table into `benchmarks/results.md`, along with the game, its settings, and anything you skipped. Then:

```bash
git add benchmarks/results.md
git commit -m "Add benchmark results"
git push
```

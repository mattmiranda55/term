# Results

Term in these results is the Swift version, which Term no longer uses. Its last commit is `e84f100`.

MacBook Air, Apple M5, macOS 27.3.1, plugged in, Low Power Mode off. Both windows were 80x25 on the same display, in Paper Mono 13.

## Term and iTerm2 side by side

CPU, where 100% is one full core:

| Test | Term | iTerm2 |
| --- | --- | --- |
| Idle shell, focused | 0.02% | 11.13% |
| Idle shell, unfocused | 0.00% | 1.25% |
| Idle shell, hidden | 0.00% | 1.03% |
| Spinner, focused | 1.22% | 17.29% |
| Spinner, unfocused | 1.22% | 10.96% |
| Spinner, hidden | 0.08% | 8.54% |
| Steady output, focused | 2.11% | 20.60% |
| Steady output, unfocused | 2.10% | 14.08% |
| Steady output, hidden | 0.33% | 12.35% |
| 100 MB of output | 0.28 s | 3.12 s |

Idle SSH was the same as the idle shell in both apps. The full tables are below.

## How this was measured

- Each test ran for 15 seconds instead of 30. Term's focused tests were also run for 30 seconds and gave the same CPU to within 0.03 points.
- "Idle shell" had the benchmark's worker waiting in the window, not a shell prompt.
- iTerm2 used an everyday profile, not its defaults. The blinking cursor is on there, so the worker switched it to a steady one. The idle cursor was checked and was not blinking. Its cursor guide and animated cursor movement were left on, and iTerm2's idle number may be lower with those off.
- Do not compare the WindowServer columns between the apps. Other windows were on screen for some tests and not for others.
- Google Chrome and Claude were open during both.

## Game frame rate

A 3D game running at 60 fps in a 1920x1080 window, playing the same automatic sequence each time. Each setup ran twice, with the order changed for the second round.

| Setup | Lowest average fps | Slow frames | Slowest frame | GPU time per frame | Terminal CPU |
| --- | --- | --- | --- | --- | --- |
| No terminal open | 60.0 | 0 | 16.8 ms | 10.3 and 10.1 ms | – |
| iTerm2 idle, visible | 60.0 | 0 | 16.8 ms | 10.6 and 10.4 ms | 15.6% and 1.6% |
| iTerm2 busy, visible | 60.0 | 0 | 16.8 ms | 10.4 and 10.4 ms | 21.7% and 14.1% |
| Term busy, visible | 60.0 | 0 | 16.8 ms | 10.7 and 10.2 ms | 0.4% and 1.5% |

Neither terminal slowed the game down. "Busy" is the spinner.

- The game was limited to 60 fps, so this only shows that both terminals leave enough room for 60. It cannot show a difference above that.
- There was one display, so the terminal was beside the game and partly covered by it.
- iTerm2's CPU was very different between its two rounds. Why is not known.
- Two of Term's runs were stopped early and are not counted, because another window covered Term or the game was not in front.
- Skipped: a third round, iTerm2 busy and hidden, Term idle, Term busy and hidden, Term's overlay over the game, and a full-screen game.

## Term a4ef9a3, 2026-12-30 21:40

Apple M5, macOS 27.3.1

| Test | CPU | GPU | Wakeups/s | Memory | WindowServer CPU | WindowServer GPU |
| --- | --- | --- | --- | --- | --- | --- |
| Idle shell, focused | 0.02% | 0.00% | 22.5 | 53 MB | 9.3% | 1.8% |
| Idle SSH, focused | 0.02% | 0.00% | 23.4 | 52 MB | 9.4% | 1.8% |
| Spinner, focused | 1.22% | 0.85% | 41.0 | 90 MB | 12.0% | 2.3% |
| Steady output, focused | 2.11% | 0.87% | 49.4 | 103 MB | 13.4% | 2.6% |

## Term a4ef9a3, 2026-12-30 21:42

Apple M5, macOS 27.3.1

| Test | CPU | GPU | Wakeups/s | Memory | WindowServer CPU | WindowServer GPU |
| --- | --- | --- | --- | --- | --- | --- |
| Idle shell, unfocused | 0.00% | 0.00% | 0.5 | 53 MB | 15.7% | 3.5% |
| Idle SSH, unfocused | 0.00% | 0.00% | 0.6 | 53 MB | 14.2% | 3.0% |
| Spinner, unfocused | 1.22% | 0.84% | 23.0 | 91 MB | 12.0% | 2.3% |
| Steady output, unfocused | 2.10% | 0.91% | 32.8 | 103 MB | 13.2% | 2.4% |

## Term a4ef9a3, 2026-12-30 21:45

Apple M5, macOS 27.3.1

| Test | CPU | GPU | Wakeups/s | Memory | WindowServer CPU | WindowServer GPU |
| --- | --- | --- | --- | --- | --- | --- |
| Idle shell, hidden | 0.00% | 0.00% | 0.7 | 35 MB | 9.4% | 1.8% |
| Idle SSH, hidden | 0.00% | 0.00% | 0.7 | 35 MB | 9.5% | 1.8% |
| Spinner, hidden | 0.08% | 0.00% | 0.7 | 35 MB | 9.3% | 1.8% |
| Steady output, hidden | 0.33% | 0.00% | 16.9 | 48 MB | 9.2% | 1.8% |

Flood, Term: 100 MB in 0.29 s, 347 MB/s, 80x25 window

Flood, Term: 100 MB in 0.28 s, 353 MB/s, 80x25 window

Flood, Term: 100 MB in 0.28 s, 351 MB/s, 80x25 window

## iTerm2 3.7.11, 2026-12-30 21:51

Apple M5, macOS 27.3.1

| Test | CPU | GPU | Wakeups/s | Memory | WindowServer CPU | WindowServer GPU |
| --- | --- | --- | --- | --- | --- | --- |
| Idle shell, unfocused | 1.25% | 0.07% | 9.3 | 136 MB | 9.2% | 1.8% |
| Idle SSH, unfocused | 1.40% | 0.08% | 10.3 | 136 MB | 9.5% | 1.8% |
| Spinner, unfocused | 10.96% | 0.61% | 162.0 | 134 MB | 12.0% | 2.4% |
| Steady output, unfocused | 14.08% | 1.29% | 108.4 | 138 MB | 12.6% | 2.7% |

## iTerm2 3.7.11, 2026-12-30 21:53

Apple M5, macOS 27.3.1

| Test | CPU | GPU | Wakeups/s | Memory | WindowServer CPU | WindowServer GPU |
| --- | --- | --- | --- | --- | --- | --- |
| Idle shell, focused | 11.13% | 0.98% | 89.9 | 144 MB | 12.6% | 2.7% |
| Idle SSH, focused | 11.12% | 1.01% | 96.3 | 144 MB | 12.7% | 2.6% |
| Spinner, focused | 17.29% | 1.34% | 188.7 | 146 MB | 13.6% | 3.0% |
| Steady output, focused | 20.60% | 3.17% | 145.0 | 143 MB | 14.0% | 3.2% |

## iTerm2 3.7.11, 2026-12-30 21:55

Apple M5, macOS 27.3.1

| Test | CPU | GPU | Wakeups/s | Memory | WindowServer CPU | WindowServer GPU |
| --- | --- | --- | --- | --- | --- | --- |
| Idle shell, hidden | 1.03% | 0.05% | 9.5 | 138 MB | 4.0% | 0.0% |
| Idle SSH, hidden | 1.01% | 0.06% | 10.3 | 139 MB | 3.8% | 0.0% |
| Spinner, hidden | 8.54% | 0.60% | 48.1 | 139 MB | 4.6% | 0.0% |
| Steady output, hidden | 12.35% | 1.17% | 19.1 | 141 MB | 4.5% | 0.0% |

Flood, iTerm2: 100 MB in 3.12 s, 32 MB/s, 80x25 window

Flood, iTerm2: 100 MB in 3.12 s, 32 MB/s, 80x25 window

Flood, iTerm2: 100 MB in 3.10 s, 32 MB/s, 80x25 window

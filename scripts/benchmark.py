#!/usr/bin/env python3
"""Measures Term and iTerm2. See benchmarks/README.md for the steps."""

import argparse
import ctypes
import datetime
import os
import pathlib
import plistlib
import re
import subprocess
import sys
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
RESULTS = ROOT / "benchmarks" / "results.md"
# What the worker should be doing. In a folder that git ignores.
JOB = ROOT / "build" / "benchmark-job"
SECONDS = 30
SECONDS_TO_SWITCH = 8

APPS = {
    "Term": ["/Term.app/Contents/MacOS/Term"],
    "Term Rune": ["/Term Rune.app/Contents/MacOS/term-rune"],
    "iTerm2": ["/iTerm.app/Contents/", "/iTermServer"],
}
MAIN_PROGRAM = {
    "Term": "/Term.app/Contents/MacOS/Term",
    "Term Rune": "/Term Rune.app/Contents/MacOS/term-rune",
    "iTerm2": "/iTerm.app/Contents/MacOS/iTerm2",
}

WORK = [
    ("Idle shell", "Open one window with a new shell and leave it at the prompt."),
    ("Idle SSH", "In that window, connect to your server with ssh and leave it at the prompt."),
    ("Spinner", "Leave ssh with `exit`, then run: scripts/benchmark.py spinner"),
    ("Steady output", "Stop the spinner with Ctrl+C, then run: scripts/benchmark.py stream"),
]
STATES = [
    ("Focused", "click the {app} window so it has the keyboard"),
    ("Unfocused", "click this window, and keep all of the {app} window visible"),
    ("Hidden", "click the {app} window, then hide it with Cmd+H"),
]


# Reading usage


class Usage(ctypes.Structure):
    """The start of rusage_info_v0 from <sys/resource.h>."""

    _fields_ = [("uuid", ctypes.c_uint8 * 16)] + [
        (name, ctypes.c_uint64)
        for name in (
            "user_time", "system_time", "idle_wakeups", "interrupt_wakeups", "pageins",
            "wired", "resident", "footprint", "start", "exit",
        )
    ]


class Timebase(ctypes.Structure):
    _fields_ = [("numerator", ctypes.c_uint32), ("denominator", ctypes.c_uint32)]


libc = ctypes.CDLL("/usr/lib/libSystem.dylib", use_errno=True)
timebase = Timebase()
libc.mach_timebase_info(ctypes.byref(timebase))


def processes():
    """Every process as (pid, CPU seconds, command). `ps` can also read WindowServer, which belongs to another user."""
    output = subprocess.run(
        ["ps", "-axww", "-o", "pid=,time=,command="], capture_output=True, text=True, check=True).stdout
    for line in output.splitlines():
        pid, cpu, command = line.split(None, 2)
        seconds = 0.0
        for part in cpu.replace("-", ":").split(":"):
            seconds = seconds * 60 + float(part)
        yield int(pid), seconds, command


def app_pids(app):
    # iTerm2 starts its shells through `login`, which has iTerm2's path in its arguments but is not part of the app.
    found = {
        pid: command for pid, _, command in processes()
        if any(path in command for path in APPS[app]) and not command.split()[0].endswith("login")
    }
    if not any(MAIN_PROGRAM[app] in command for command in found.values()):
        sys.exit(f"{app} is not running. Open it and try again.")
    return set(found)


def window_server():
    return next((pid, cpu) for pid, cpu, command in processes() if command.split()[0].endswith("/WindowServer"))


def usage(pid):
    result = Usage()
    if libc.proc_pid_rusage(pid, 0, ctypes.byref(result)) != 0:
        raise OSError(ctypes.get_errno(), f"Could not read process {pid}")
    return result


def gpu_seconds():
    """GPU time for each process, from the graphics driver's own counters."""
    output = subprocess.run(
        ["ioreg", "-r", "-c", "AGXDeviceUserClient", "-l", "-w0"], capture_output=True, text=True, check=True).stdout
    totals = {}
    for client in output.split("+-o ")[1:]:
        creator = re.search(r'"IOUserClientCreator" = "pid (\d+),', client)
        if creator:
            spent = sum(int(value) for value in re.findall(r'"accumulatedGPUTime"=(\d+)', client))
            totals[int(creator[1])] = totals.get(int(creator[1]), 0) + spent / 1e9
    if not totals:
        sys.exit("This Mac does not report GPU time. The script needs Apple silicon.")
    return totals


def snapshot(pids):
    server, server_cpu = window_server()
    gpu = gpu_seconds()
    usages = [usage(pid) for pid in pids]
    ticks = sum(item.user_time + item.system_time for item in usages)
    return {
        "at": time.monotonic(),
        "cpu": ticks * timebase.numerator / timebase.denominator / 1e9,
        "wakeups": sum(item.idle_wakeups + item.interrupt_wakeups for item in usages),
        "memory": sum(item.footprint for item in usages),
        "gpu": sum(gpu.get(pid, 0) for pid in pids),
        "server_cpu": server_cpu,
        "server_gpu": gpu.get(server, 0),
    }


def measure(app, seconds):
    pids = app_pids(app)
    before = snapshot(pids)
    time.sleep(seconds)
    if app_pids(app) != pids:
        sys.exit(f"{app} started or stopped a process during the test. Run this test again.")
    after = snapshot(pids)
    elapsed = after["at"] - before["at"]

    def rate(key):
        return (after[key] - before[key]) / elapsed

    return {
        "cpu": f"{rate('cpu') * 100:.2f}%",
        # A counter goes backwards when the app closes one of its connections to the graphics driver.
        "gpu": f"{rate('gpu') * 100:.2f}%" if rate("gpu") >= 0 else "reset",
        "wakeups": f"{rate('wakeups'):.1f}",
        "memory": f"{after['memory'] / 1e6:.0f} MB",
        "server_cpu": f"{rate('server_cpu') * 100:.1f}%",
        "server_gpu": f"{rate('server_gpu') * 100:.1f}%",
    }


# Saving results


def output_of(*command):
    return subprocess.run(command, capture_output=True, text=True, check=True).stdout.strip()


def version(app):
    if app != "iTerm2":
        return output_of("git", "-C", str(ROOT), "rev-parse", "--short", "HEAD")
    path = next(command for _, _, command in processes() if MAIN_PROGRAM["iTerm2"] in command)
    info = pathlib.Path(path.split("/Contents/")[0]) / "Contents" / "Info.plist"
    return plistlib.loads(info.read_bytes())["CFBundleShortVersionString"]


def save(text):
    with RESULTS.open("a") as file:
        file.write(text)


def start_table(app):
    now = datetime.datetime.now().strftime("%Y-%m-%d %H:%M")
    save(
        f"\n## {app} {version(app)}, {now}\n\n"
        f"{output_of('sysctl', '-n', 'machdep.cpu.brand_string')}, macOS {output_of('sw_vers', '-productVersion')}\n\n"
        "| Test | CPU | GPU | Wakeups/s | Memory | WindowServer CPU | WindowServer GPU |\n"
        "| --- | --- | --- | --- | --- | --- | --- |\n")


def save_row(label, result):
    save(f"| {label} | " + " | ".join(result.values()) + " |\n")
    print(f"  CPU {result['cpu']}, GPU {result['gpu']}, {result['wakeups']} wakeups/s, {result['memory']}")


# Commands


def count_down(seconds):
    for left in range(seconds, 0, -1):
        print(f"\r  Starting in {left} ", end="", flush=True)
        time.sleep(1)
    print("\r  Measuring. Leave everything alone until the sound.")


def run(app):
    app_pids(app)
    start_table(app)
    for work, setup in WORK:
        print(f"\n{work}\n  {setup}")
        for state, action in STATES:
            answer = input(f"\n  {work}, {state.lower()}: press Return, then {action.format(app=app)}. (s skips) ")
            if answer.strip().lower() == "s":
                save(f"| {work}, {state.lower()} | skipped | | | | | |\n")
                continue
            count_down(SECONDS_TO_SWITCH)
            save_row(f"{work}, {state.lower()}", measure(app, SECONDS))
            subprocess.run(["afplay", "/System/Library/Sounds/Glass.aiff"], check=True)
    print(f"\nSaved to {RESULTS.relative_to(ROOT)}")


def once(app, label, seconds):
    app_pids(app)
    count_down(SECONDS_TO_SWITCH)
    start_table(app)
    save_row(label, measure(app, seconds))


def worker(server):
    """Run once inside the terminal being tested. It then does whatever `state` and `job` ask for."""
    jobs = {name: [sys.executable, __file__, name] for name in ("spinner", "stream", "flood")}
    jobs["ssh"] = ["ssh", "-t", server]
    JOB.write_text("idle")
    current, child = None, None
    try:
        while True:
            wanted = JOB.read_text()
            if wanted != current:
                if child:
                    child.terminate()
                    child.wait()
                # A clean screen with a cursor that does not blink, so neither app draws for that.
                print("\033c\033[2 q", end="", flush=True)
                size = os.get_terminal_size()
                print(f"{wanted}, {size.columns}x{size.lines}", flush=True)
                current, child = wanted, subprocess.Popen(jobs[wanted]) if wanted in jobs else None
            time.sleep(0.5)
    finally:
        if child:
            child.terminate()
        subprocess.run(["stty", "sane"])


def state(app, name, seconds):
    """Measures all four kinds of work, with the window already focused, unfocused or hidden."""
    app_pids(app)
    start_table(app)
    for job, label in [("idle", "Idle shell"), ("ssh", "Idle SSH"), ("spinner", "Spinner"), ("stream", "Steady output")]:
        JOB.write_text(job)
        time.sleep(4)
        print(f"{label}, {name}")
        save_row(f"{label}, {name}", measure(app, seconds))
    JOB.write_text("idle")


def spinner():
    """Redraws one line ten times a second, like a command line tool that is working."""
    start = time.monotonic()
    while True:
        for frame in "⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏":
            print(f"\r{frame} Working... {time.monotonic() - start:.0f}s", end="", flush=True)
            time.sleep(0.1)


def lines(count):
    return "".join(
        f"\033[3{n % 7 + 1}m{n:06d}\033[0m The quick brown fox jumps over the lazy dog 0123456789 /usr/local/bin\n"
        for n in range(count))


def stream():
    """Prints 1,000 lines a second, so both apps get the same work."""
    block = lines(100)
    due = time.monotonic()
    while True:
        sys.stdout.write(block)
        sys.stdout.flush()
        due += 0.1
        time.sleep(max(0, due - time.monotonic()))


def flood():
    """Prints 100 MB as fast as the terminal takes it."""
    block = lines(10_000).encode()
    count = 100_000_000 // len(block)
    size = os.get_terminal_size()
    start = time.monotonic()
    for _ in range(count):
        view = memoryview(block)
        while view:
            view = view[os.write(1, view):]
    elapsed = time.monotonic() - start
    name = {"iTerm.app": "iTerm2", "ghostty": "Term", "term-rune": "Term Rune"}[os.environ["TERM_PROGRAM"]]
    speed = count * len(block) / elapsed / 1e6
    text = f"{name}: 100 MB in {elapsed:.2f} s, {speed:.0f} MB/s, {size.columns}x{size.lines} window"
    save(f"\nFlood, {text}\n")
    print(text)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("run", help="measure one app in every state").add_argument("app", choices=APPS)
    one = commands.add_parser("once", help="take a single measurement")
    one.add_argument("app", choices=APPS)
    one.add_argument("label")
    one.add_argument("--seconds", type=int, default=SECONDS)
    commands.add_parser("worker", help=worker.__doc__).add_argument("server", help="a quiet computer to ssh to")
    several = commands.add_parser("state", help=state.__doc__)
    several.add_argument("app", choices=APPS)
    several.add_argument("name", choices=("focused", "unfocused", "hidden"))
    several.add_argument("--seconds", type=int, default=SECONDS)
    commands.add_parser("job", help="tell the worker what to do").add_argument(
        "job", choices=("idle", "ssh", "spinner", "stream", "flood"))
    for name in ("spinner", "stream", "flood"):
        commands.add_parser(name, help=globals()[name].__doc__)
    arguments = parser.parse_args()
    try:
        if arguments.command == "run":
            run(arguments.app)
        elif arguments.command == "once":
            once(arguments.app, arguments.label, arguments.seconds)
        elif arguments.command == "worker":
            worker(arguments.server)
        elif arguments.command == "state":
            state(arguments.app, arguments.name, arguments.seconds)
        elif arguments.command == "job":
            JOB.write_text(arguments.job)
        else:
            globals()[arguments.command]()
    except KeyboardInterrupt:
        print()


if __name__ == "__main__":
    main()

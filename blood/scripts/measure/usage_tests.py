#!/usr/bin/env python3
"""Plays usage.swift's refusals and its stop at the first touch with made-up facts. No window, and nobody at the Mac is needed."""
import os
import pathlib
import subprocess
import tempfile
import time

HERE = pathlib.Path(__file__).resolve().parent
USAGE = HERE.parent.parent / "build/usage"
MAY = [("idle 300", 0, ""), ("idle 299", 1, "someone used this Mac 299 s ago"), ("idle 400 locked 1", 1, "the screen is locked"),
       ("idle 400 asleep 1", 1, "the display sleeps"), ("idle 400 filled 1", 1, "an app is in full screen"),
       ("idle 400 mic 1", 1, "a microphone is in use"), ("idle 400 playing Films", 1, "Films keeps the display awake")]
RUNS = [("before its window", "", "none"), ("at rest", "window 1", "none"), ("while events are sent", "window 1", "roll:400,400")]


def usage(facts, *args):
    """Starts it with a file of facts, which the test can change."""
    file = pathlib.Path(tempfile.mkstemp(dir=place)[1])
    file.write_text(facts)
    return file, subprocess.Popen([USAGE, *map(str, args)], env={**os.environ, "MEASURE_FAKE": str(file), "MEASURE_PROBE": ""},
                                  stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)


def ended(process, code, words):
    said = process.communicate(timeout=20)[0].strip()
    assert process.returncode == code and words in said and "\n" not in said, (process.args[1:], process.returncode, said)


def alive(name):
    listed = subprocess.run(["ps", "-axo", "command="], capture_output=True, text=True).stdout.splitlines()
    return [line for line in listed if line.endswith(name) and line.startswith(("/bin/bash ", "/bin/sleep "))]


if not USAGE.exists() or USAGE.stat().st_mtime < (HERE / "usage.swift").stat().st_mtime:
    USAGE.parent.mkdir(exist_ok=True)
    subprocess.run(["swiftc", "-O", HERE / "usage.swift", "-o", USAGE], check=True)
slowest = 0.0
with tempfile.TemporaryDirectory() as place:
    for facts, code, words in MAY:
        ended(usage(facts, "may")[1], code, words)
    ended(usage("idle 400", "touched", "nobody")[1], 2, "usage: ")
    ended(usage("idle 0", "touched", os.getpid())[1], 0, "someone used this Mac")
    gone = subprocess.Popen(["true"])
    gone.wait()
    ended(usage("idle 400", "touched", gone.pid)[1], 1, "ended")
    file, waits = usage("idle 400", "touched", os.getpid())
    time.sleep(0.3)
    assert waits.poll() is None, "it didn't wait for a touch"
    file.write_text("idle 0")
    ended(waits, 0, "someone used this Mac")
    for number, (when, facts, action) in enumerate(RUNS):
        # An app without a window, which has started something itself. The odd number of seconds tells it from others, and ends it if this test fails.
        seconds = f"61.{os.getpid()}{number}"
        app = pathlib.Path(place) / f"app {seconds}"
        app.write_text(f"#!/bin/bash\n/bin/sleep {seconds} &\nwait\n")
        app.chmod(0o755)
        file, run = usage(f"idle 400 {facts}", "try", *(f"{place}/{n}{number}" for n in ("shared", "samples", "log")), 2, 60, action, "-", "--", app)
        for _ in range(100):
            if len(alive(seconds)) == 2:
                break
            time.sleep(0.05)
        time.sleep(1.5)  # by then it sends events
        assert len(alive(seconds)) == 2 and run.poll() is None, f"{when}: it doesn't run: {alive(seconds)}"
        file.write_text(f"idle 0 {facts}")
        touched = time.monotonic()
        while alive(seconds) and time.monotonic() - touched < 5:  # it takes 0.05 s, but other checks run beside this one
            time.sleep(0.02)
        slowest = max(slowest, time.monotonic() - touched)
        assert not alive(seconds), f"{when}: left 5 s after the touch: {alive(seconds)}"
        ended(run, 0, "thrown away")
    ended(usage("idle 400 window 1", "try", *["-"] * 3, 1, 1, "none", "-", "--", "/usr/bin/true")[1], 2, "not for an app")
    app = subprocess.Popen(["/bin/bash", "-c", f"/bin/sleep 62.{os.getpid()} & wait"])
    file, guard = usage("idle 400", "end", app.pid)
    time.sleep(0.3)
    assert app.poll() is None and guard.poll() is None, "it didn't wait for a reason"
    file.write_text("idle 400 locked 1")
    ended(guard, 0, "the screen is locked")
    assert app.wait(5) == -9 and not alive(f"62.{os.getpid()}"), "usage end left something"
    # The verdict on memory: Rust's runs, Blood's runs (memory, pictures), what the proof shows, and the word for it.
    steady, jumps = [(72, 1)] * 5, [(72, 1), (72, 1), (91.6, 2), (72, 1), (72, 1)]
    for rust, blood, proof, word in [
            (jumps, [(40, 1)] * 5, jumps, "better"), (jumps, [(70, 1)] * 5, jumps, "no worse"),  # 50.4, and 47.2 is needed
            (jumps, [(40, 1)] * 5, steady, "no worse"), (jumps, [(60, 2)] * 5, jumps, "WORSE"), (steady, [(74.5, 1)] * 5, jumps, "WORSE"),
            (steady, [(73.9, 1)] * 5, jumps, "no worse"), (jumps, [(40, 1)] * 5, [(72, 1), (91.6, 1)], "no worse"),
            (jumps, [(75, 1)] * 5, steady, "WORSE"), (jumps, [(75, 1)] * 5, [(72, 1), (91.6, 1)], "no worse"),  # 3 MB over the middle total
            (jumps, [(40, 1)] * 4, jumps, "not judged: 5 Rust and 4")]:
        for side, runs in enumerate([rust, blood, proof]):
            lines = [f"0{i}:{side}\tscreens\tidle\t{m}\t{n}\t{n * 19.6}\t-" for i, (m, n) in enumerate(runs)]
            (pathlib.Path(place) / f"v{side}").write_text("\n".join(["when\tapp\tscene\tmemory\tpictures\tpictures_mb\tspoiled", *lines]))
        said = subprocess.run([HERE / "table.py", "--verdict", *(f"{place}/v{s}" for s in (2, 0, 1))], capture_output=True, text=True)
        assert f"| {word}" in said.stdout, (rust, blood, word, said.stdout, said.stderr)
print(f"OK: {len(MAY)} answers to may, 4 to touched, 1 to end, no real app on made-up facts, and a touch at {len(RUNS)} moments of a run, 10 verdicts on memory, all gone after {slowest:.2f} s at most")

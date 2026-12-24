#!/usr/bin/env python3
"""Reads what measure.sh recorded and prints every round, the medians, the noise and the limits: table.py results.tsv
   table.py --steady SAMPLES.tsv N     what each N seconds of one long run say, beside all of it"""
import csv
import statistics
import sys
from collections import defaultdict

SCENES = {"idle": "Idle, visible", "hidden": "Idle, hidden", "spinner": "One spinner", "scroll": "Scrolling a 2,000-card board",
          "drag": "A drag", "chat": "A long chat", "chat-scroll": "Scrolling that chat", "both": "Both screens in view",
          "long": "30 minutes in view", "start": "Start"}
ORDER = list(SCENES)
AT_REST = ("idle", "hidden")
NAMES = {"screens": "Two screens", "whole": "Whole app"}


def table(*cells):
    print("| " + " | ".join(cells) + " |")


def rule(figures, points):
    """Median, noise (highest less lowest; at least `points` of a core for CPU, 5% of the rest), and the two limits."""
    middle = statistics.median(figures)
    noise = max(max(figures) - min(figures), points or 0.05 * middle)
    return middle, noise, middle + noise, middle - max(2 * noise, 0.1 * middle)


def rounds(rows, key):
    """One figure a round of each call of measure.sh: the median, for a scene that ran more than once in it."""
    by = defaultdict(list)
    for r in rows:
        by[r["call"], r["round"]].append(float(r[key]))
    return [statistics.median(v) for v in by.values()]


def main(path):
    kept, spoiled, thrown = defaultdict(list), 0, 0
    for r in csv.DictReader(open(path), delimiter="\t"):
        if r["spoiled"] == "-":
            r["fps"] = float(r["frames"]) / max(float(r["seconds"]), 1)
            kept[r["app"], r["source"], r["focus"], not r["cpu"] and (r["pictures"] == "-" and 2 or 1)].append(r)
        else:
            spoiled += r["spoiled"] != "thrown away"
            thrown += r["spoiled"] == "thrown away"
    print(f"CPU in % of one core, memory in MB, time in ms, frames a second. {spoiled} spoiled runs are left out, "
          f"and {thrown} thrown away because the Mac was in use.")
    for (app, source, focus, memory_only), rows in sorted(kept.items()):
        print(f"\n**{NAMES[app]}**, {source}. The focus was {'' if focus == '1' else 'not '}taken, in any scene. "
              f"Processes counted: {', '.join(sorted({p for r in rows for p in r['processes'].split('+')}))}.\n")
        # The same scene measured for another time is a row of its own.
        kinds = sorted({(r["scene"], int(r["seconds"])) for r in rows}, key=lambda k: (ORDER.index(k[0]), k[1]))
        scenes = {k: [r for r in rows if (r["scene"], int(r["seconds"])) == k] for k in kinds}
        named = {k: SCENES[k[0]] + (f", {k[1]} s" if k[1] else "") for k in kinds}
        if memory_only:
            print("These runs lack the count of the pictures held.\n" if memory_only == 2 else "")
            memory_table(scenes, named)
            continue
        print("Every round:\n")
        table("Scene", "Average CPU", "Peak CPU", "Window server", "Memory", "Peak memory", "Frames", "Time", "Rest of the Mac")
        table(*["---"] * 9)
        for s, rs in scenes.items():
            each = lambda key, digits: ", ".join(f"{v:.{digits}f}" for v in rounds(rs, key))
            table(named[s], *(["n/a"] * 6 + [each("start", 0), "n/a"] if s[0] == "start" else
                              [each("cpu", 2), each("cpu_peak", 2), each("window_server", 1), each("memory", 1),
                               each("memory_peak", 1), each("fps", 1), "n/a", each("others", 0)]))
        print("\nThe middle round, and the noise:\n")
        table("Scene", "Average CPU", "Noise", "Peak CPU", "Noise", "Window server", "Memory", "Noise", "Frames", "Time", "Noise")
        table(*["---"] * 11)
        limits = []
        for s, rs in scenes.items():
            if s[0] == "start":
                middle, noise, worse, _ = rule(rounds(rs, "start"), 0)
                table(named[s], *["n/a"] * 8, f"{middle:.0f}", f"{noise:.0f}")
                limits.append((named[s], "n/a", "n/a", "n/a", f"{worse:.0f}", "not asked"))
                continue
            cpu, peak, memory = rule(rounds(rs, "cpu"), 0.5), rule(rounds(rs, "cpu_peak"), 0.5), rule(rounds(rs, "memory"), 0)
            table(named[s], *(f"{v:.2f}" for v in cpu[:2] + peak[:2]), f"{statistics.median(rounds(rs, 'window_server')):.1f}",
                  *(f"{v:.1f}" for v in memory[:2]), f"{statistics.median(rounds(rs, 'fps')):.1f}", "n/a", "n/a")
            better = f"{memory[3]:.1f}" if s[0] in AT_REST else "not asked"
            if s[0] == "spinner" and app == "whole":
                better = "not counted as a gain: no native layer"
            limits.append((named[s], f"{cpu[2]:.2f}", f"{peak[2]:.2f}", f"{memory[2]:.1f}", "n/a", better))
        print("\nThe limits. No worse: at most the middle and the noise. Better: lower by more than twice the noise and at least 10%:\n")
        table("Scene", "Average CPU at most", "Peak CPU at most", "Memory at most", "Time at most", "Better: memory under")
        table(*["---"] * 6)
        for each in limits:
            table(*each)


def memory_table(scenes, named):
    # Without the names of the other apps, which are the user's own: this table goes into PRs.
    print("Memory and frames at rest, on a busy Mac. Not measured here: CPU and start.\n")
    table("Scene", "Memory, every round", "Middle", "Noise", "Peak memory", "Pictures held", "Their MB", "Frames before", "Frames drawn", "Rest of the Mac", "Other apps over 20%", "Window")
    table(*["---"] * 12)
    for s, rs in scenes.items():
        middle, noise, *_ = rule(rounds(rs, "memory"), 0)
        each = lambda key: ", ".join(r[key] for r in rs)
        table(named[s], each("memory"), f"{middle:.1f}", f"{noise:.1f}", each("memory_peak"), each("pictures"), each("pictures_mb"),
              each("frames_before"), each("frames"), each("others"),
              ", ".join(" + ".join(w for w in r["busy"].split() if w.endswith("%")) or "none" for r in rs), ", ".join(sorted({r["size"] for r in rs})))


def steady(path, n):
    rows = [tuple(map(float, line.split("\t"))) for line in open(path)]
    for at, part in [(0, rows)] + [(at, rows[at:at + n]) for at in range(0, len(rows) - n + 1, n)]:
        cpu, memory = statistics.mean(r[0] for r in part), statistics.mean(r[1] for r in part)
        print(f"{len(part)} s from second {at}: CPU {cpu:.2f}%, memory {memory:.1f} MB")


if len(sys.argv) == 4 and sys.argv[1] == "--steady":
    steady(sys.argv[2], int(sys.argv[3]))
elif len(sys.argv) == 2 and not sys.argv[1].startswith("-"):
    main(sys.argv[1])
else:
    sys.exit(__doc__)

#!/usr/bin/env python3
"""Reads what measure.sh recorded and prints every round, the medians, the noise and the limits: table.py results.tsv
   table.py --steady SAMPLES.tsv N     what each N seconds of one long run say, beside all of it
   table.py --verdict PROOF.tsv RUST.tsv BLOOD.tsv     Blood's memory by the rule in PLAN.md; README.md says what PROOF has to show"""
import csv
import itertools
import statistics
import sys
from collections import defaultdict

SCENES = {"idle": "Idle, visible", "hidden": "Idle, hidden", "spinner": "One spinner", "scroll": "Scrolling a 2,000-card board",
          "drag": "A drag", "chat": "A long chat", "chat-scroll": "Scrolling that chat", "long": "30 minutes in view", "start": "Start"}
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
            if memory_only == 1 and app == "screens":
                proven, why = cause(counted(path))
                print(f"\nThe pictures held are {'' if proven else 'not '}proven to cause the jumps{why and ': ' + why}.")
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
    print("Memory and frames at rest, on a busy Mac. Not measured here: CPU and start.\n")
    table("Scene", "Memory, every round", "Middle", "Noise", "Peak memory", "Pictures held", "Their MB", "Frames before", "Frames drawn", "Rest of the Mac", "Other processes over 20%", "Window")
    table(*["---"] * 12)
    for s, rs in scenes.items():
        middle, noise, *_ = rule(rounds(rs, "memory"), 0)
        each = lambda key: ", ".join(r[key] for r in rs)
        table(named[s], each("memory"), f"{middle:.1f}", f"{noise:.1f}", each("memory_peak"), each("pictures"), each("pictures_mb"),
              each("frames_before"), each("frames"), each("others"),
              each("busy"), ", ".join(sorted({r["size"] for r in rs})))


def counted(path):
    """The good runs that have the count of pictures: app and scene, and of each when, memory, pictures and their MB."""
    by = defaultdict(list)
    for r in csv.DictReader(open(path), delimiter="\t"):
        if r["spoiled"] == "-" and r["pictures"] != "-":
            by[r["app"], r["scene"]].append((r["when"], float(r["memory"]), int(r["pictures"]), float(r["pictures_mb"])))
    return by


def cause(by):
    """Whether the pictures are proven to cause the jumps, and why not."""
    pairs = [(x, y) for (app, _), runs in by.items() if app == "screens" for x, y in itertools.combinations(runs, 2)]
    if any(abs((x[1] - y[1]) - (x[3] - y[3])) > 5 for x, y in pairs):
        return False, "two runs of a scene differ by over 5 MB more or less than their pictures do"
    return (True, "") if any(abs(x[1] - y[1]) > 10 for x, y in pairs) else (False, "no scene had a jump of over 10 MB")


def judge(ours, theirs, proven):
    """Blood's runs of one scene against Rust's: the word, and the figures behind it."""
    middle = lambda runs, figure: statistics.median(map(figure, runs))
    total, rest = lambda r: r[1], (lambda r: r[1] - r[3]) if proven else (lambda r: r[1])
    if min(len(ours), len(theirs)) < 5:
        return f"not judged: {len(theirs)} Rust and {len(ours)} Blood runs of at least 5", []
    lead = list(itertools.accumulate(side for _, side in sorted([(r[0], 1) for r in ours] + [(r[0], -1) for r in theirs])))
    if max(map(abs, lead)) > 2:
        return "not judged: the sides weren't measured in turn", []
    rust, noise, worse, better = rule([rest(r) for r in theirs], 0)
    blood, more = middle(ours, rest), middle(ours, total) - middle(theirs, total)
    pictures = not proven or middle(ours, lambda r: r[2]) <= middle(theirs, lambda r: r[2])
    word = "better" if blood < better and pictures and more < 0 else "no worse" if blood <= worse and pictures and (more <= 2 or not proven) else "WORSE"
    ranges = lambda runs: f"{middle(runs, total):.1f} ({min(map(total, runs)):.1f} to {max(map(total, runs)):.1f})"
    return word, [f"{rust:.1f}", f"{noise:.1f}", f"{blood:.1f}", *(f"{middle(s, lambda r: r[2]):g}" for s in (theirs, ours)), ranges(theirs), ranges(ours)]


def verdict(proof, rust, blood):
    (proven, why), theirs, ours = cause(counted(proof)), counted(rust), counted(blood)
    print("The pictures are proven to cause the jumps, so memory is judged without them, by their count and by the total.\n" if proven
          else f"The pictures are not proven to cause the jumps: {why}. So the old rule counts, on the whole memory.\n")
    table("Scene", "Verdict", "Judged memory: Rust", "Noise", "Blood", "Pictures: Rust", "Blood", "Total: Rust (range)", "Blood (range)")
    table(*["---"] * 9)
    for key in sorted(theirs.keys() | ours.keys(), key=lambda k: (k[0], ORDER.index(k[1]))):
        word, figures = judge(ours[key], theirs[key], proven)
        table(f"{NAMES[key[0]]}: {SCENES[key[1]]}", word, *(figures or ["n/a"] * 7))


def steady(path, n):
    rows = [tuple(map(float, line.split("\t"))) for line in open(path)]
    for at, part in [(0, rows)] + [(at, rows[at:at + n]) for at in range(0, len(rows) - n + 1, n)]:
        cpu, memory = statistics.mean(r[0] for r in part), statistics.mean(r[1] for r in part)
        print(f"{len(part)} s from second {at}: CPU {cpu:.2f}%, memory {memory:.1f} MB")


if len(sys.argv) == 4 and sys.argv[1] == "--steady":
    steady(sys.argv[2], int(sys.argv[3]))
elif len(sys.argv) == 5 and sys.argv[1] == "--verdict":
    verdict(*sys.argv[2:])
elif len(sys.argv) == 2 and not sys.argv[1].startswith("-"):
    main(sys.argv[1])
else:
    sys.exit(__doc__)

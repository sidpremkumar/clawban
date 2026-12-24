#!/usr/bin/env python3
"""Sums up what measure.txt recorded in the real window: frames.py OUT_DIR"""
import csv
import sys

rows = [tuple(map(int, r)) for r in list(csv.reader(open(f"{sys.argv[1]}/frames.csv")))[1:]]


def line(name, values):
    v = sorted(values)
    at = lambda p: v[round((len(v) - 1) * p)]
    print(f"{name}: p50 {at(.5):.2f}  p95 {at(.95):.2f}  p99 {at(.99):.2f}  max {v[-1]:.2f} ms")


pairs = list(zip(rows, rows[1:]))
took = (rows[-1][0] - rows[0][0]) / 1e9
gaps = [(b[0] - a[0]) / 1e6 for a, b in pairs]
print(f"window: {len(rows)} frames in {took:.1f} s, {len(rows) / took:.1f} a second; {sum(g > 12.5 for g in gaps)} gaps over 12.5 ms")
line("time between frames", gaps)
line("CPU between frames, all the main thread did", [(b[1] - a[1]) / 1e3 for a, b in pairs])
if not all(r[3] for r in rows):
    line("CPU of the thread that draws", [(b[2] - a[2]) / 1e6 for a, b in pairs])

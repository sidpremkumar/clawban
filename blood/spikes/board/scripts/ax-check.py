#!/usr/bin/env python3
"""Checks the accessibility trees drag.txt saved: each card in its new column and place. ax-check.py OUT_DIR"""
import re
import sys


def columns(path):
    """The cards of each list in the tree, by number, with what each row says about its place."""
    lists, row = [], None
    for line in open(path, encoding="utf-8"):
        if "Role=AXList" in line:
            lists.append([])
        elif "Role=AXRow" in line:
            row = int(re.search(r"Index=(\d+)", line)[1])
        elif found := re.search(r"Value=No\. (\d+)", line):
            lists[-1].append((int(found[1]), row))
    return lists


# Tree, card, its column and place, both from 0.
WANT = [
    ("drag-before", 15, 1, 0),
    ("drag-mouse", 15, 0, 1),
    ("drag-within", 1, 0, 2),
    ("drag-empty", 16, 2, 0),
    ("drag-escaped", 15, 0, 0),
    ("drag-nothing", 15, 0, 0),
    ("drag-keyboard", 2, 1, 2),
    ("drag-keyback", 2, 1, 2),
]
bad = 0
for name, card, column, place in WANT:
    cols = columns(f"{sys.argv[1]}/{name}.ax")
    at = [(c, i, row) for c, cards in enumerate(cols) for i, (n, row) in enumerate(cards) if n == card]
    ok = at == [(column, place, place)]
    bad += not ok
    print("ok " if ok else "BAD", name, f"card {card}: (column, place, AXIndex) {at}, wanted {(column, place, place)}")
sys.exit(bad > 0)

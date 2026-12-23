#!/usr/bin/env python3
"""Fails if a Blood library waits in a way PublicWaits.c doesn't handle: check-waits.py <libblood.a>

Follows the constants in each function, in the order the code is written, to the operation (w0) of every __ulock call. An
operation it can't work out fails too."""
import re, subprocess, sys

HANDLED = {("wait", 0x1000001), ("wake", 0x1000001), ("wake", 0x1000101)}
SUMS = {"add": int.__add__, "sub": int.__sub__, "orr": int.__or__}
run = lambda *a: subprocess.run(a, check=True, capture_output=True, text=True, errors="replace").stdout
library = sys.argv[1]
number = lambda text: int(text.lstrip("#"), 0)

calls, registers, pending, where = [], {}, {}, "?"
for line in run("xcrun", "objdump", "-dr", "--no-show-raw-insn", library).splitlines():
    if start := re.match(r"[0-9a-f]+ <(.*)>:$", line):
        where, registers = start[1], {}
    elif call := re.search(r"BRANCH26\s+___ulock_(\w+)", line):
        calls.append((where, call[1], pending.get("0")))
    elif step := re.match(r"\s+[0-9a-f]+:\s+(\S+)\s*([^;<]*)", line):
        name, operands = step[1], [o.strip() for o in step[2].split(",")]
        if name in ("bl", "blr", "b"):
            pending = dict(registers) # The name of what is called is on the next line.
            if name != "b": registers = {r: v for r, v in registers.items() if int(r) >= 19}
            continue
        to = re.fullmatch(r"[wx](\d+)", operands[0])
        if not to or name.startswith(("st", "cmp", "cb", "tb")): continue
        source = re.fullmatch(r"[wx](\d+)", operands[1]) if len(operands) > 1 else None
        known = registers.get(source[1]) if source else None
        value = None
        if name == "mov": value = known if source else 0 if "zr" in operands[1] else number(operands[1]) if "#" in operands[1] else None
        elif name == "movk" and to[1] in registers:
            shift = number(operands[2].split()[1]) if len(operands) > 2 else 0
            value = registers[to[1]] & ~(0xFFFF << shift) | number(operands[1]) << shift
        elif name in SUMS and known is not None and len(operands) == 3 and operands[2].startswith("#"):
            value = SUMS[name](known, number(operands[2]))
        registers.pop(to[1], None)
        if value is not None: registers[to[1]] = value

wrong = [f"{where}: {kind} {'unknown' if op is None else hex(op)}" for where, kind, op in calls if (kind, op) not in HANDLED]
if not calls: wrong.append("no wait calls found: Blood may wait in another way now")
if "ulock" in run("strings", "-a", library): wrong.append("a wait function is looked up by name while running")
print(f"waits: {len(calls)} calls, operations {', '.join(sorted({f'{k} {o:#x}' for _, k, o in calls if o is not None}))}")
if wrong: sys.exit("error: PublicWaits.c doesn't cover this Blood:\n  " + "\n  ".join(wrong))

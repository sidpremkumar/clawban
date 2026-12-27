#!/usr/bin/env python3
"""All cores' time since the Mac started, in ticks: user, system, idle and niced, as macOS counts it (HOST_CPU_LOAD_INFO).

check.sh reads them as each step begins and ends: what the Mac did meanwhile, and how much of it was niced, as our checks are."""
import ctypes

system = ctypes.CDLL("/usr/lib/libSystem.dylib")
info, count = (ctypes.c_uint * 4)(), ctypes.c_uint(4)
if system.host_statistics(system.mach_host_self(), 3, info, ctypes.byref(count)) != 0:
    info = [0, 0, 0, 0]
print(" ".join(str(one) for one in info))

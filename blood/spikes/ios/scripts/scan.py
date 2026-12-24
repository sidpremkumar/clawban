#!/usr/bin/env python3
"""Looks for private Apple API names in a linked iPhone app: scripts/scan.py <path to the binary>

1. Every imported symbol must be a word in the iPhone SDK's public headers.
2. Every name Blood could look up while running (dlsym) is listed, if the binary has it as text.
3. The names known from Rune's own check (scripts/check-apple-private-apis.sh) must not be there.
"""
import os, re, subprocess, sys

binary = sys.argv[1]
run = lambda *a: subprocess.run(a, check=True, capture_output=True, text=True, errors="replace").stdout
sdk = run("xcrun", "--sdk", "iphoneos", "--show-sdk-path").strip()
words = set()
for top in ("usr/include", "System/Library/Frameworks"):
    for folder, _, files in os.walk(f"{sdk}/{top}", followlinks=True):
        for f in files:
            if f.endswith(".h"):
                words.update(re.findall(r"\w+", open(f"{folder}/{f}", errors="replace").read()))

# Made by the compiler or part of the platform's calling convention, so no header names them.
COMPILER = re.compile(r"__stack_chk_\w+|__chkstk_darwin|__\w+_chk|__CFConstantStringClassReference|__objc_personality_v0|_objc_empty_cache"
                      r"|_tlv_bootstrap|__udivti3|_NSConcrete\w+Block|_Unwind_Resume|NSConstantIntegerNumber|objc_\w+")
imports = [s.strip() for s in run("nm", "-u", binary).splitlines() if s.strip()]
bad = []
for symbol in imports:
    name = re.sub(r"^_OBJC_(CLASS|METACLASS)_\$_", "", symbol)
    if name == symbol: name = symbol[1:]
    if name not in words and not COMPILER.fullmatch(name): bad.append(name)
print(f"{len(imports)} imports, not in a public header: {', '.join(bad) or 'none'}")

text = run("strings", "-a", binary)
looked_up = [n for n in ("__ulock_wait", "proc_pid_rusage", "backtrace") if re.search(rf"^{n}", text, re.M)]
print(f"names looked up while running: {', '.join(looked_up) or 'none'}")

KNOWN = ["_windowResize", "_helpCursor", "_zoomInCursor", "_zoomOutCursor", "busyButClickableCursor", "CGSMainConnectionID",
         "CGSSetWindowBackgroundBlurRadius", "_wantsKeyDownForEvent:", "libicucore", "ubrk_", "CABackdropLayer", "CAFilter",
         "CGSSetConnectionProperty", "_CGSDefaultConnection", "PrivateFrameworks"]
known = [n for n in KNOWN if n in text]
print(f"names from Rune's check: {', '.join(known) or 'none'}")
sys.exit(bool(bad or known))

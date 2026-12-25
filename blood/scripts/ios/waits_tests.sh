#!/bin/bash
# What ios/app/waits.sh says to small libraries, each with one way in which a clang writes the operation of a wait. Usage: waits_tests.sh
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
failed=0
T="$(mktemp -d "${TMPDIR:-/tmp}/waits-tests.XXXXXX")" && [ -n "$T" ] || exit 1
trap 'rm -rf "$T"' EXIT
# is NAME WANTED CODE..: a library with one file for each CODE, in which NAME: starts a function and ; ends a line.
is() {
    local name="$1" wanted="$2" files=() said
    shift 2; rm -f "$T"/*
    for code in "$@"; do
        files+=("$T/${#files[@]}.o")
        printf '.subsections_via_symbols\n.globl _first\n_first: ret\n%s\n' "${code//;/$'\n'}" | xcrun --sdk iphoneos clang -target arm64-apple-ios18.0 -x assembler -c - -o "${files[${#files[@]}-1]}" || exit 1
    done
    xcrun libtool -static -o "$T/it.a" "${files[@]}" && said="$(ios/app/waits.sh "$T/it.a" 2>&1)" && said="ok, $said"
    said="$(paste -sd ' ' - <<<"$said")"
    if [ "$said" = "$wanted" ]; then echo "ok    $name"; else printf 'FAIL  %s:\n%s\ninstead of\n%s\n' "$name" "$said" "$wanted"; failed=1; fi
}
no="error: PublicWaits.c doesn't cover this Blood:"
all="mov w0, #0x101; movk w0, #0x100, lsl #16"
wrong="mov w0, #0x102; movk w0, #0x100, lsl #16"
is "written in place" "ok, waits: 1 calls, operations wake 0x1000101" "_one: $all; bl ___ulock_wake; ret"
is "  a wrong operation" "waits: 1 calls, operations wake 0x1000102 $no   _one: wake 0x1000102" "_one: $wrong; bl ___ulock_wake; ret"
is "in a function of its own" "ok, waits: 2 calls, operations wake 0x1000101" \
    "_one: bl _OUTLINED_FUNCTION_0; str x8, [x28]; bl ___ulock_wake; bl _OUTLINED_FUNCTION_0; b ___ulock_wake; _OUTLINED_FUNCTION_0: $all; ret"
is "  a wrong operation" "waits: 1 calls, operations wake 0x1000102 $no   _one: wake 0x1000102" \
    "_one: $all; bl _OUTLINED_FUNCTION_0; bl ___ulock_wake; ret; _OUTLINED_FUNCTION_0: $wrong; ret"
is "  one that can't be known" "waits: 1 calls, operations  $no   _one: wake unknown" \
    "_one: $all; bl _OUTLINED_FUNCTION_0; bl ___ulock_wake; ret; _OUTLINED_FUNCTION_0: ldr w0, [x1]; ret"
is "  it changes a register that other calls leave alone" "waits: 1 calls, operations wake 0x2 $no   _one: wake 0x2" \
    "_one: mov w19, #0x101; movk w19, #0x100, lsl #16; bl _OUTLINED_FUNCTION_0; mov w0, w19; bl ___ulock_wake; ret; _OUTLINED_FUNCTION_0: mov w19, #0x2; ret"
is "  each file has its own" "waits: 2 calls, operations wake 0x1000101, wake 0x1000102 $no   _two: wake 0x1000102" \
    "_one: bl _OUTLINED_FUNCTION_0; b ___ulock_wake; _OUTLINED_FUNCTION_0: $all; ret" "_two: bl _OUTLINED_FUNCTION_0; b ___ulock_wake; _OUTLINED_FUNCTION_0: $wrong; ret"
is "with the wait in it too" "ok, waits: 1 calls, operations wait 0x1000001" \
    "_one: mov w0, #0x1; movk w0, #0x100, lsl #16; bl _OUTLINED_FUNCTION_0; ret; _OUTLINED_FUNCTION_0: mov x1, x19; b ___ulock_wait"
is "  after it, nothing is known of the registers a call may change" "waits: 2 calls, operations wait 0x1000001 $no   _one: wake unknown" \
    "_one: mov w0, #0x1; movk w0, #0x100, lsl #16; bl _OUTLINED_FUNCTION_0; bl ___ulock_wake; ret; _OUTLINED_FUNCTION_0: mov x1, x19; b ___ulock_wait"
is "one that calls another" "ok, waits: 1 calls, operations wake 0x1000101" \
    "_one: bl _OUTLINED_FUNCTION_1; bl ___ulock_wake; ret; _OUTLINED_FUNCTION_0: $all; ret; _OUTLINED_FUNCTION_1: mov x1, x19; b _OUTLINED_FUNCTION_0"
exit $failed

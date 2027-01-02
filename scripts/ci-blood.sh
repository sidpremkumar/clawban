#!/bin/bash
# Shared Blood toolchain cache helper for CI workflows and scripts/ci-bundle.sh.
# Keeps locking ($at.using shared flock, $at.making exclusive lockf), toolchain.sh fetch,
# and 7-day unused-toolchain pruning in one place.
#
# Usage:
#   scripts/ci-blood.sh [--dir DIR] [--hold-pid FILE] [--watch-pid PID]
#     Prints the ready toolchain directory ($at, with $at/bin/blood) on stdout.
#   scripts/ci-blood.sh --release FILE
#     Releases the shared $at.using lock held by the PID in FILE.
set -euo pipefail

if [ "${1:-}" = "--release" ]; then
    file="${2:?usage: ci-blood.sh --release FILE}"
    if [ -s "$file" ]; then
        pid="$(cat "$file" 2>/dev/null || true)"
        [ -z "$pid" ] || kill "$pid" 2>/dev/null || true
    fi
    rm -f "$file" "$file.ready"
    exit 0
fi

dir="" hold_pid="" watch_pid=""
while [ $# -gt 0 ]; do
    case "$1" in
        --dir) dir="${2:?--dir needs a path}"; shift 2 ;;
        --hold-pid) hold_pid="${2:?--hold-pid needs a path}"; shift 2 ;;
        --watch-pid) watch_pid="${2:?--watch-pid needs a pid}"; shift 2 ;;
        *) echo "ci-blood: unknown arg $1" >&2; exit 2 ;;
    esac
done

want="$(git ls-tree HEAD blood/pack/toolchain.sh blood/package.lock | git hash-object --stdin)"
bloods="${dir:-${CLAWBAN_BLOODS:-$HOME/Library/Caches/clawban-blood-kept/bloods}}"
mkdir -p "$bloods"
at="$bloods/blood-${want:0:16}"

if [ -n "$hold_pid" ]; then
    if [ -s "$hold_pid" ]; then
        old_pid="$(cat "$hold_pid" 2>/dev/null || true)"
        [ -z "$old_pid" ] || kill "$old_pid" 2>/dev/null || true
    fi
    mkdir -p "$(dirname "$hold_pid")"
    rm -f "$hold_pid" "$hold_pid.ready"
    : >>"$at.using"
    python3 -c '
import fcntl, os, sys, time
lock_path, ready_path, watch = sys.argv[1], sys.argv[2], int(sys.argv[3])
fd = os.open(lock_path, os.O_RDWR | os.O_CREAT, 0o644)
fcntl.flock(fd, fcntl.LOCK_SH)
with open(ready_path, "w") as f:
    f.write("held\n")
deadline = time.monotonic() + 6 * 3600
while time.monotonic() < deadline:
    if watch > 0:
        try:
            os.kill(watch, 0)
        except OSError:
            break
    time.sleep(1)
' "$at.using" "$hold_pid.ready" "${watch_pid:-0}" </dev/null >/dev/null 2>&1 &
    holder=$!
    printf '%s\n' "$holder" >"$hold_pid"
    ready=""
    for ((i = 0; i < 600; i++)); do
        if grep -qs held "$hold_pid.ready" 2>/dev/null; then ready=1; break; fi
        kill -0 "$holder" 2>/dev/null || break
        sleep 0.1
    done
    [ -n "$ready" ] || { kill "$holder" 2>/dev/null || true; rm -f "$hold_pid" "$hold_pid.ready"; echo "ci-blood: failed to hold $at.using" >&2; exit 1; }
fi

if ! lockf -k "$at.making" /bin/bash -c '[ -e "$1.done" ] || { [ ! -e "$1" ] || { chmod -R u+w "$1" 2>/dev/null; rm -rf "$1"; }; blood/pack/toolchain.sh "$1" && : >"$1.done"; }' _ "$at" >&2; then
    if [ -n "$hold_pid" ]; then
        [ -z "${holder:-}" ] || kill "$holder" 2>/dev/null || true
        rm -f "$hold_pid" "$hold_pid.ready"
    fi
    exit 1
fi
touch "$at.done"

for old in $(find "$bloods" -mindepth 1 -maxdepth 1 -name 'blood-*.done' -mtime +7 2>/dev/null); do
    old="${old%.done}"
    lockf -k -t 0 "$old.using" /bin/bash -c 'rm -f "$1.done"; chmod -R u+w "$1" 2>/dev/null; rm -rf "$1"' _ "$old" 2>/dev/null || true
done

printf '%s\n' "$at"

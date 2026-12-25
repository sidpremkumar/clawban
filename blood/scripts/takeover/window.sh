#!/bin/bash
# How long the packed app takes until it is up after a takeover, in its real window, at rest and on a busy Mac. takeover.blood waits two minutes
# for that (`up_ms`), which has to be set well above what this finds. Usage: window.sh --hands-off [ROUNDS] [--built FOLDER]
#
# IT OPENS REAL WINDOWS THAT COME TO THE FRONT, so it runs only when the user knows of it. For that --hands-off. It needs the Mac untouched for
# five minutes before and then for as long as the rounds take: about 4 minutes with 5 ROUNDS of each kind. No round begins after 10 minutes, so
# it is over after 13 at the latest. It builds and packs first, which nobody has to wait for with their hands off.
# It refuses, with 3, unless nobody is at the Mac (../measure/usage.swift: touched within five minutes, locked, display asleep, full screen, a
# microphone in use, something played), looks again before each round, and ends all it started at the first touch.
#
# Everything is in a folder in /tmp: two apps with the id dev.clawban.blood.window, HOME, and the data folder, with 2,000 made-up cards. macOS is
# asked for nothing, as CLAWBAN_REOPEN is set. Its engine is one for development, which does nothing outside.
# It prints a line for each round, such as
#   round 3 busy   in its place after 812 ms, up after 2140 ms, window on screen after 2210 ms
# counted from the start of `--apply-update`, then the slowest of each kind, and how often that fits into the two minutes. It ends with 1 when a
# round didn't come up or the slowest fits less than four times.
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
is_told=0 rounds=5 built=""
while [ $# -gt 0 ]; do case "$1" in
    --hands-off) is_told=1 ;;
    --built) built="$(cd "${2:?--built needs a folder}" && pwd)" || exit 2; shift ;;
    *[!0-9]* | "" | 0) echo "window: what is $1?" >&2; exit 2 ;;
    *) rounds="$1" ;;
esac; shift; done
[ $is_told = 1 ] || { sed -n '2,10p' "$0" >&2; exit 2; }
usage=build/usage limit=120000 id=dev.clawban.blood.window
mkdir -p build
[ "$usage" -nt scripts/measure/usage.swift ] || swiftc -O scripts/measure/usage.swift -o "$usage" || exit 1
may() { local why; why="$("$usage" may)" || { echo "window: refused: ${why:-usage failed}" >&2; exit 3; }; }
may
# So that no window gets past the rule on a test's word.
[ -z "${MEASURE_FAKE:-}" ] || { echo "window: made-up facts are for window_tests.sh, not for an app" >&2; exit 2; }
why="$(python3 scripts/facts.py busy measurement)" || { echo "window: refused: ${why:-facts.py busy failed}" >&2; exit 3; }

T="$(cd "$(mktemp -d /tmp/clawban-window.XXXXXX)" && pwd -P)" && [ -n "$T" ] || exit 1
loads=()
# Whatever runs out of this folder, and nothing else.
ours() { ps -axo pid=,comm= | awk -v place="$T/" '{ pid = $1; sub(/^ *[0-9]+ /, "") } index($0, place) == 1 { print pid }'; }
quiet() { local one; for one in "${loads[@]:-}"; do [ -z "$one" ] || kill "$one" 2>/dev/null; done; loads=(); }
end_ours() { local one; for _ in 1 2 3 4 5; do [ -n "$(ours)" ] || return 0; for one in $(ours); do kill -9 "$one" 2>/dev/null; done; sleep 0.1; done; [ -z "$(ours)" ]; }
finish() { quiet; end_ours; [ -z "${watch:-}" ] || kill "$watch" 2>/dev/null; rm -rf "${T:?}"; }
trap finish EXIT
trap 'exit 130' INT TERM
trap 'echo "window: stopped, and nothing is counted" >&2; exit 3' USR1

if [ -z "$built" ]; then
    built="$T/programs"; mkdir "$built"
    for one in clawban:mac clawban-engine:engine.main clawban-mcp-server:mcp.server clawban-mcp:mcp.bridge clawban-rex-hook:rex.hook clawban-workshop:workshop.main; do
        nice "${BLOOD:-$HOME/.blood/bin/blood}" --db build/db/build build "${one#*:}.main" -o "$built/${one%%:*}" || exit 1
    done
fi
for one in old:1 new:2; do
    PACK_ID=$id PACK_VERSION="0.1.${one#*:}" PACK_BUILD="20261224000${one#*:}" pack/pack.sh "$T/${one%:*}.app" --built "$built" >"$T/said" 2>&1 || { cat "$T/said"; exit 1; }
done
scripts/measure/data.py "$T/made" >/dev/null && [ -f "$T/made/whole/both/clawban/settings.json" ] || { echo "window: no made-up data" >&2; exit 1; }
cat >"$T/there.m" <<'END'
#import <CoreGraphics/CoreGraphics.h>
#import <Foundation/Foundation.h>
#include <time.h>
// Milliseconds since the Mac started. With a pid: 0 once a window of it is on screen.
int main(int n, char **a) { @autoreleasepool {
    if (n < 2) return printf("%llu\n", clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1000000), 0;
    for (NSDictionary *w in CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly, kCGNullWindowID)))
        if ([w[@"kCGWindowOwnerPID"] intValue] == atoi(a[1]) && [w[@"kCGWindowBounds"][@"Height"] intValue] > 200) return 0;
    return 1;
} }
END
clang -fobjc-arc -framework Foundation -framework CoreGraphics "$T/there.m" -o "$T/there" || exit 1

place="$T/lab/apps/Clawban.app" ready="$T/lab/updates/ready-1" bin=Contents/MacOS
state="$T/lab/apps/.clawban-update/state.json" staged="$ready/unpacked/Clawban.app"
may
( "$usage" touched $$ >"$T/touch"; code=$?; [ $code = 1 ] || { cat "$T/touch" >&2; kill -USR1 $$; } ) & watch=$!
caffeinate -d -w $$ &
begun=$SECONDS failed=0 slowest_rest=0 slowest_busy=0
app() { ps -axo pid=,comm= | awk -v app="$place/$bin/clawban" '{ pid = $1; sub(/^ *[0-9]+ /, "") } $0 == app { print pid; exit }'; }
round() {
    local kind="$1" n="$2" from in_place="" up="" seen="" now
    [ $((SECONDS - begun)) -lt 600 ] || { echo "window: ten minutes are over, so round $n $kind isn't begun"; failed=1; return; }
    end_ours || { echo "window: something of the last round doesn't end" >&2; exit 1; }
    rm -rf "${T:?}/lab" "${T:?}/home" "${T:?}/data"
    mkdir -p "$T/lab/apps" "$ready/unpacked" "$T/home" && cp -R "$T/old.app" "$place" && cp -R "$T/new.app" "$staged" && cp -R "$T/made/whole/both/clawban" "$T/data" || exit 1
    # One more than there are cores, so that everything has to wait for its turn.
    [ "$kind" = rest ] || for _ in $(seq $(($(sysctl -n hw.ncpu) + 1))); do yes >/dev/null & loads+=($!); disown $!; done
    from="$("$T/there")"
    HOME="$T/home" CLAWBAN_HOME="$T/data" CLAWBAN_REOPEN=off "$staged/$bin/clawban" --apply-update --wait 0 --dest "$place" --staged "$staged" --ready-dir "$ready" \
        --exe-rel $bin/clawban --version 0.1.2 --sha256 ab --updates "$T/lab/updates" --relaunch >/dev/null 2>&1 &
    disown $!
    while now=$(($("$T/there") - from)); [ -z "$seen" ] && [ $now -lt $((limit + 45000)) ]; do
        [ -n "$in_place" ] || [ "$(plutil -extract CFBundleVersion raw "$place/Contents/Info.plist" 2>/dev/null)" != 202612240002 ] || in_place=$now
        [ -n "$up" ] || ! grep -q '"is_up":true' "$state" 2>/dev/null || up=$now
        [ -z "$up" ] || ! "$T/there" "$(app)" || seen=$now
        [ -z "$up" ] || [ $now -lt $((up + 10000)) ] || break
        [ ! -e "$T/lab/updates/apply-error.json" ] || break
        sleep 0.02
    done
    quiet
    if [ -n "$in_place" ] && [ -n "$up" ] && [ -n "$seen" ]; then
        printf 'round %s %-6s in its place after %s ms, up after %s ms, window on screen after %s ms\n' "$n" "$kind" "$in_place" "$up" "$seen"
        # The app's own two minutes begin once it is in its place.
        now=$((up - in_place)); if [ "$kind" = rest ]; then [ $now -le $slowest_rest ] || slowest_rest=$now; else [ $now -le $slowest_busy ] || slowest_busy=$now; fi
    else
        failed=1; printf 'round %s %-6s FAIL: in its place %s, up %s, window %s. %s\n' "$n" "$kind" "${in_place:-never}" "${up:-never}" "${seen:-never}" "$(cat "$T/lab/updates/apply-error.json" 2>/dev/null)"
    fi
    end_ours
    may
}
for n in $(seq "$rounds"); do for kind in rest busy; do round $kind "$n"; done; done
most=$slowest_busy; [ $slowest_rest -le "$most" ] || most=$slowest_rest
echo "slowest from its place until it is up: $slowest_rest ms at rest, $slowest_busy ms busy. The limit is $limit ms$([ "$most" = 0 ] || echo ", $((limit / most)) times that")"
[ "$most" -gt 0 ] && [ $((limit / most)) -ge 4 ] || failed=1
exit $failed

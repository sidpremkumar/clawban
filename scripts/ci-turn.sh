#!/bin/bash
# Whether main's keeping (slow.yml, check.sh --keep) has its turn now, and so gives its place to nobody: exit 0 and why, else exit 1 and nothing.
# It has when the line of what is kept began from nothing 24 hours ago or more, as Release warns of then, or when nothing is kept: on a busy day a
# PR's check always waits, and a fill that gives way to each never ends. A turn is noted as it begins, in KEPT/turn, and for 6 hours after that there
# is no other, whatever became of it: so a fill that fails or takes too long holds PRs up once, and then gives way again as before.
# Usage: scripts/ci-turn.sh   (KEPT: another folder than ~/Library/Caches/clawban-blood-kept, for its tests)
set -uo pipefail
kept="${KEPT:-$HOME/Library/Caches/clawban-blood-kept}" now="$(date +%s)"
# The whole number in FILE, or 0 when there is none.
number() { local said; said="$(cat "$1" 2>/dev/null)"; [[ "$said" =~ ^[0-9]{1,12}$ ]] && echo "$((10#$said))" || echo 0; }
fresh="$(number "$kept/now/fresh")" turn="$(number "$kept/turn")"
[ $((now - fresh)) -ge $((24 * 3600)) ] || exit 1
[ $((now - turn)) -ge $((6 * 3600)) ] || exit 1
# Without the note it could hold PRs up each hour: then it has no turn.
mkdir -p "$kept" && echo "$now" >"$kept/turn" || exit 1
if [ "$fresh" = 0 ]; then echo "nothing is kept"; else echo "what is kept began from nothing $(((now - fresh) / 3600)) hours ago"; fi

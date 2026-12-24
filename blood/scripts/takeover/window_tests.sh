#!/bin/bash
# When window.sh refuses, with made-up facts. It never gets as far as an app: no window, and nobody at the Mac is needed.
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
facts="$(mktemp)" failed=0
trap 'rm -f "${facts:?}"' EXIT
# refuses CODE WORDS FACTS [ARGS]
refuses() {
    local code=0 said; echo "$3" >"$facts"
    said="$(MEASURE_FAKE="$facts" scripts/takeover/window.sh "${@:4}" 2>&1)" || code=$?
    if [ $code = "$1" ] && [[ "$said" == *"$2"* ]]; then echo "ok    $3 ${*:4}"; else failed=1; echo "FAIL  $3 ${*:4}: $code $said"; fi
}
refuses 2 "IT OPENS REAL WINDOWS" "idle 400"
while IFS='|' read -r fact words; do refuses 3 "refused: $words" "$fact" --hands-off; done <<'END'
idle 299|someone used this Mac 299 s ago
idle 400 locked 1|the screen is locked
idle 400 asleep 1|the display sleeps
idle 400 filled 1|an app is in full screen
idle 400 mic 1|a microphone is in use
idle 400 playing Films|Films keeps the display awake
END
refuses 2 "not for an app" "idle 400" --hands-off
refuses 2 "what is 3x?" "idle 400" --hands-off 3x
[ -z "$(ls -d /tmp/clawban-window.* 2>/dev/null)" ] || { failed=1; echo "FAIL  it made a folder"; }
exit $failed

#!/bin/bash
# Every case of the proof, on temporary folders with made-up boards and ports the system picks. About a minute.
# Usage: ./proof.sh [--built]
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$HOME/.blood/bin:$PATH" BLOOD_TOOLCHAIN=0.0.20
[[ "$(blood --version)" == "blood 0.0.20 "* ]] || { echo "proof: this needs blood 0.0.20" >&2; exit 1; }
why="$(../../scripts/facts.py busy measurement)" || { echo "proof: $why" >&2; exit 1; }
out="$(mktemp -d)" && [ -n "$out" ]
trap 'rm -rf "$out"' EXIT
if [ "${1:-}" != --built ]; then
    blood build --release -o clawban-engine
    blood build proof.server.main --release -o clawban-mcp-server
    # The MCP trial's bridge as it is, built from a copy so that its folder stays untouched.
    cp -R ../../spikes/mcp/{package.blood,package.lock,src} "$out"
    echo 'Workspace { members: ["."] }' >"$out/workspace.blood"
    (cd "$out" && blood build --release -o bridge) && mv "$out/bridge" .
fi
failed=0
# These measure time, so they run alone. The others run side by side.
for case in quick extra; do python3 proof.py $case || failed=1; done
for case in right session traps hello alone kills idle; do
    (python3 proof.py $case >"$out/$case.txt" 2>&1 || echo FAILED >>"$out/$case.txt") &
done
wait
for case in right session traps hello alone kills idle; do cat "$out/$case.txt"; done
if grep -q '^FAILED' "$out"/*.txt || [ $failed = 1 ]; then echo "SOME CASES FAILED"; exit 1; fi
echo "all of it passed"

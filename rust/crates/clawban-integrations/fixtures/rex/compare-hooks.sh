#!/bin/bash
# Gives two rex hook binaries every input in hook-inputs/ and compares what they print and write, byte for byte.
#   compare-hooks.sh <swift hook> <rust hook>
# Both get --state-dir, a temporary folder each, through run-hook.sh, so neither writes where an installed app looks.
# Only the two timestamps are blanked first: the runs are not at the same moment.
# With RECORD=1 the first binary's files are saved in hook-outputs/, which the hook's own tests compare with.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
stamps='s/"updated_at":"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z","updated_at_epoch":[0-9]+(\.[0-9]+)?/"updated_at":"","updated_at_epoch":0/'
failed=0

for input in "$here"/hook-inputs/*.json; do
    name=$(basename "$input" .json)
    for side in 1 2; do
        out=$work/$side/$name
        mkdir -p "$out"
        "$here/run-hook.sh" "${!side}" "$out/state" "$input" >"$out/stdout"
        for file in "$out"/state/*.json; do
            [ -e "$file" ] && LC_ALL=C sed -E -i '' "$stamps" "$file"
        done
    done
    if diff -r "$work/1/$name" "$work/2/$name"; then
        written=$(cat "$work/1/$name"/state/*.json 2>/dev/null | wc -c | tr -d ' ') || written=0
        echo "same  $name ($written bytes)"
    else
        echo "DIFFERENT  $name"
        failed=1
    fi
    if [ "${RECORD:-}" = 1 ]; then
        rm -f "$here/hook-outputs/$name.json"
        cat "$work/1/$name"/state/*.json >"$here/hook-outputs/$name.json" 2>/dev/null ||
            rm "$here/hook-outputs/$name.json"
    fi
done
exit $failed

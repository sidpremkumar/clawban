#!/bin/bash
# Runs a command once no Rust check is running on this Mac: scripts/when-quiet.sh <command...>
# A shell that only mentions the check in its arguments doesn't count.
busy() { ps -axo command= | grep -qE '^([^ ]*/)?(ba|z)?sh ([^ ]*/)?scripts/check\.sh( |$)|^([^ ]*/)?scripts/check\.sh( |$)'; }
for ((i = 0; i < 100; i++)); do
    busy || exec "$@"
    ((i == 0)) && echo "Waiting for a Rust check to finish" >&2
    sleep 5
done
echo "A Rust check is still running. Nothing was started." >&2
exit 75

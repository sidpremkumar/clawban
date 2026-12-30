#!/bin/bash
# Watches GitHub for another run that waits for a runner, and ends PID when one does: for main's keeping and its cones (slow.yml), which hold the
# Mac's place. A PR's check asks for that place only once it has a runner, and with both runners taken it never gets that far, so a check that
# waits for the place can't be all that makes them give way. It writes why into FILE (CLAWBAN_CHECK_GIVES_WAY, which slow.yml reads) and sends
# TERM. It looks at once, and then every EVERY seconds (20), until PID has ended.
# Waiting: a run of any workflow but this one that is queued, waiting, pending or requested, or one in progress with a job that is queued or
# waits, as a check whose first job has no runner yet. A run that is only running isn't waiting: Release goes on beside it.
# With --any, for the slow steps and the sanitizers, which give way to any other run: also one that is only running.
# With --after SECONDS, for keeping that has its turn (ci-turn.sh): it looks at no run, and ends PID once these have passed, whoever waits or not.
# Usage: GH_TOKEN=.. GITHUB_REPOSITORY=.. GITHUB_RUN_ID=.. scripts/ci-gives-way.sh [--any | --after SECONDS] PID FILE
set -uo pipefail
any="" after=""
case "${1:-}" in --any) any=yes; shift ;; --after) after="${2:?usage: ci-gives-way.sh --after SECONDS PID FILE}"; shift 2 ;; esac
it="${1:?usage: ci-gives-way.sh [--any] PID FILE}" file="${2:?usage: ci-gives-way.sh [--any] PID FILE}" every="${EVERY:-20}"
R="repos/$GITHUB_REPOSITORY"

# What waits, as "RUN-ID WORKFLOW STATUS", or nothing. What can't be asked counts as nothing: then the next look asks again.
waits() {
    local runs id
    runs="$(gh api "$R/actions/runs?per_page=50" --jq ".workflow_runs[] | select(.id != $GITHUB_RUN_ID and .status != \"completed\") | \"\(.id) \(.name | gsub(\" \"; \"_\")) \(.status)\"")" || return 0
    while read -r id name status; do
        [ -n "$id" ] || continue
        case "$status" in
            queued | waiting | pending | requested) echo "$id $name $status"; return 0 ;;
            in_progress)
                if [ -n "$any" ]; then echo "$id $name in_progress"; return 0; fi
                if gh api "$R/actions/runs/$id/jobs?per_page=100" --jq '.jobs[] | select(.status == "queued" or .status == "waiting" or .status == "pending") | .name' 2>/dev/null | grep -q .; then
                    echo "$id $name a job queued"; return 0
                fi ;;
        esac
    done <<<"$runs"
}

while [ -n "$after" ] && kill -0 "$it" 2>/dev/null; do
    if [ $SECONDS -ge "$after" ]; then
        echo "its turn of $((after / 60)) minutes is over" >"$file"
        kill -TERM "$it" 2>/dev/null
        exit 0
    fi
    sleep "$every"
done

while kill -0 "$it" 2>/dev/null; do
    said="$(waits)"
    if [ -n "$said" ]; then
        echo "another run $([ -n "$any" ] && echo "runs or waits" || echo "waits for a runner"): ${said//_/ }" >"$file"
        kill -TERM "$it" 2>/dev/null
        exit 0
    fi
    sleep "$every"
done

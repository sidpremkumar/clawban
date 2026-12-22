#!/bin/bash
# Runs a rex hook binary as a coding agent does: one event on stdin, in a pane Clawban manages.
#   run-hook.sh <binary> <outdir> [input.json]
# The input is hook-inputs/claude-permission.json unless given; the CLI is the first part of its name.
# <outdir> gets the state file, if the event has one. It is always passed on as --state-dir, and has to be a folder: the
# Swift hook takes an empty one for the shipped app's own.
set -euo pipefail
binary=${1:?a hook binary} outdir=${2:?a folder for the state file}
input=${3:-${BASH_SOURCE[0]%/*}/hook-inputs/claude-permission.json}
name=${input##*/}

CLAWBAN_AGENT_ID=cb_0123456789abcdef0123456789abcdef REX_BLOCK=block:01a2726e-b61e-7f43-9f7e-50d7a73c0001 \
    exec "$binary" --provider "${name%%-*}" --state-dir "$outdir" <"$input"

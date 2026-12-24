#!/bin/bash
# Fails when the workspace breaks the layout rules in AGENTS.md: file and folder sizes, dependency edges, and where
# `unsafe` and the banned calls may appear.
set -euo pipefail
RUST_DIR="$(cd "$(dirname "$0")/.." && pwd)"
exec "$(dirname "$0")/xtask.sh" check-layout "$RUST_DIR"

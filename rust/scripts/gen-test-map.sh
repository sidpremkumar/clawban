#!/bin/bash
# Tracks which Swift tests the Rune port has ported. rust/docs/test-map/README.md explains the format.
#   gen-test-map.sh           every Swift test file there was, its test count, and how many are mapped
#   gen-test-map.sh --check   fails when a Swift test has no row, and lists the files with one
set -euo pipefail
exec "$(dirname "$0")/xtask.sh" gen-test-map "$@"

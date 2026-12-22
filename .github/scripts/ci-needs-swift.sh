#!/usr/bin/env bash
# .github/scripts/ci-needs-swift.sh — does a pull request need ci.yml's Swift build and test (job "build-and-test")?
# Reads the PR's changed file paths on stdin, one per line, and prints one word:
#
#   false   every path is part of the Rust port (rust/, docs/proof/rune/, rust.yml, rust-ios.yml)
#   true    anything else, or no paths at all
#
# When in doubt it says true: a PR that mixes Rust and Swift changes, touches ci.yml or scripts/, or whose file list
# came out empty (e.g. git failed) builds Swift. Pushes and manual runs never ask: ci.yml always builds them.
#
# It lives under .github/ (not scripts/) so changing it plans no beta (scripts/ci-release-plan.sh ignores .github/).
#
# Usage: git diff --name-only --no-renames BASE HEAD | .github/scripts/ci-needs-swift.sh [-v]
#   (-v explains the decision on stderr). Tests: .github/scripts/ci-needs-swift-test.sh
set -uo pipefail
VERBOSE="${1:-}"

# Paths that only the Rust port builds from. Extended regex, matched against each whole path.
RUST_ONLY='^(rust/.+|docs/proof/rune/.+|\.github/workflows/rust\.yml|\.github/workflows/rust-ios\.yml)$'

say() { if [ "$VERBOSE" = "-v" ]; then printf '%s\n' "$@" >&2; fi; }

n=0
while IFS= read -r path || [ -n "$path" ]; do
  path="${path%$'\r'}"
  [ -z "$path" ] && continue
  n=$((n + 1))
  if ! [[ "$path" =~ $RUST_ONLY ]]; then
    say "$path is not Rust-port-only → build Swift"
    echo true; exit 0
  fi
done

if [ "$n" -eq 0 ]; then
  say "No changed files listed → build Swift"
  echo true; exit 0
fi
say "All $n changed files are Rust-port-only → skip the Swift build"
echo false

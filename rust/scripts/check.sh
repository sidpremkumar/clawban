#!/bin/bash
# Everything CI checks. Run it before you push: `cd rust && scripts/check.sh`.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo fmt --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
scripts/check-layout.sh
scripts/gen-test-map.sh --check
# The release scripts, here and in scripts/. No network, no signing, and `gh` is a fake. Side by side: they mostly wait.
/usr/bin/python3 -I -m unittest discover -s scripts/tests -p 'test_beta_*.py' &
NOTES=$!
/usr/bin/python3 -I -m unittest discover -s scripts/tests -p 'test_release_*.py'
wait $NOTES

#!/bin/bash
# Everything CI checks. Run it before you push: `cd rust && scripts/check.sh`.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo fmt --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
scripts/check-layout.sh

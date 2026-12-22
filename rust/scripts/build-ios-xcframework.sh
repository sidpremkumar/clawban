#!/bin/bash
# Builds rust/apps/ios for the iPhone and the Simulator and packages both as
# rust/apps/ios/shell/Frameworks/ClawbanRune.xcframework, which the Xcode target ClawbanIOSRuneSpike links.
#
# The work is Rune's own scripts/ios-lib, run from the checkout Cargo pinned in Cargo.lock. The scheme runs this before
# Xcode plans a build, and the target's pre-build phase runs it again so that a Rust error fails the build.
#
# Usage: rust/scripts/build-ios-xcframework.sh
set -euo pipefail

# Xcode exports SDKROOT, LIBRARY_PATH and hundreds more, which break the build scripts Cargo compiles for the Mac.
# The lock keeps two builds (Xcode and a terminal, say) from packaging into the same folder at once.
if [ -z "${CLAWBAN_CLEAN_ENV:-}" ]; then
  mkdir -p "$(dirname "$0")/../target"
  exec lockf -k "$(dirname "$0")/../target/ios-xcframework.lock" env -i CLAWBAN_CLEAN_ENV=1 HOME="$HOME" USER="${USER:-}" TMPDIR="${TMPDIR:-/tmp}" \
    PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin" \
    ${DEVELOPER_DIR:+DEVELOPER_DIR="$DEVELOPER_DIR"} /bin/bash "$0" "$@"
fi
cd "$(dirname "$0")/.."

# --locked: fail here rather than build from a changed Cargo.lock.
rune="$(cargo metadata --locked --format-version 1 | python3 -c '
import json, os, sys
manifest = next(p["manifest_path"] for p in json.load(sys.stdin)["packages"] if p["name"] == "rune")
print(os.path.abspath(os.path.join(manifest, "../../..")))')"

# The Swift package is a copy, because SwiftPM can't use a folder inside another repo. Fail when the pin moves on.
diff -r -x LICENSE -x .build -x .swiftpm "$rune/ios/RuneView" apps/ios/RuneView >&2 || {
  echo "error: rust/apps/ios/RuneView differs from the pinned Rune. Copy $rune/ios/RuneView over it." >&2
  exit 1
}

"$rune/scripts/ios-lib" "$PWD/apps/ios" --name ClawbanRune --out "$PWD/target/ios" --deployment-target 18.0

# Only touch what changed, so Xcode doesn't relink for nothing.
mkdir -p apps/ios/shell/Frameworks
rsync -a --checksum --delete target/ios/ClawbanRune.xcframework apps/ios/shell/Frameworks/

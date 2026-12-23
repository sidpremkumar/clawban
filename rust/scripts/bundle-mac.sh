#!/bin/bash
# Build Clawban.app with `rune bundle`, then add what `rune bundle` has no field for and sign the result:
#   - the helper binaries in Contents/MacOS: clawban-rex-hook, and the MCP bridge under two names. Agents' settings point
#     at Clawban.app/Contents/MacOS/clawban-mcp, which is what the Swift app calls it
#   - an id, a URL scheme and a display name of its own, unless the build is made to ship
#   - the updater's settings in Info.plist (left out unless all are given: such a build never updates itself)
#
#   scripts/bundle-mac.sh [--debug]      build target/bundle/Clawban.app
#   scripts/bundle-mac.sh --identity     print the bundle id and URL scheme that build has
#   scripts/bundle-mac.sh --tool <bin>   print the path of `rune` or `rune-update-sign` at the pinned Rune rev,
#                                        building it first if needed (a few minutes, once per rev)
#
# Environment, all optional:
#   VERSION, BUILD             default 0.1.<commit count> and the UTC time, as scripts/rune/publish-update.sh does
#   CLAWBAN_SHIPPED            1 makes the app users install: the id and scheme in apps/mac/rune.toml, called Clawban. It works
#                              in the real data folder, so don't open one beside an installed Clawban. Anything else makes
#                              "Clawban Lab", which has an id, a folder and links of its own
#   CARGO_TARGET_DIR           where cargo builds, as always; the bundle is in target/bundle all the same
#   APPLE_SIGN_IDENTITY        the identity to sign with; ad hoc without it
#   CLAWBAN_SIGN_HOME          run codesign with this HOME, to find the identity in a keychain of its own (lab-signing.sh)
#   CLAWBAN_STABLE_FEED, CLAWBAN_BETA_FEED, CLAWBAN_UPDATE_KEY, CLAWBAN_UPDATE_TEAM   the updater's settings
#   CLAWBAN_UPDATE_REQUIREMENT a codesign requirement instead of "Apple Development, that team", or "any"; debug
#                              builds only
#   SPARKLE_PUBLIC_KEY         the Swift app's SUPublicEDKey. Sparkle refuses an update that drops the key, so the build it
#                              hands over to, and every build a Swift copy may still update to, has to carry it
#   SPARKLE_STABLE_FEED, SPARKLE_BETA_FEED   the Swift app's SUFeedURL and ClawbanBetaFeedURL. The Rune app doesn't read
#                              them. They are there so that a build which has to go back to Sparkle finds its feeds
#
# Whether a copy gets betas (ClawbanBetaUpdates) isn't in the bundle: the same build goes to both tracks. It is a
# preference of the copy, under the name the Swift app uses, so it survives the handover.
#
# A debug build is what the update lab needs: Rune refuses a feed on http://127.0.0.1 in a release build.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
ID=$(sed -n 's/^id = "\(.*\)"$/\1/p' apps/mac/rune.toml)
SCHEME=$(sed -n 's/^schemes = \["\(.*\)"\]$/\1/p' apps/mac/rune.toml)
DISPLAY_NAME=Clawban
if [ "${CLAWBAN_SHIPPED:-}" != 1 ]; then ID=$ID.runelab SCHEME=$SCHEME-runelab DISPLAY_NAME="Clawban Lab"; fi
# <name in the bundle>:<binary>
HELPERS=(clawban-mcp:clawban-mcp-bridge clawban-mcp-bridge:clawban-mcp-bridge clawban-rex-hook:clawban-rex-hook)
die() { printf 'error: %s\n' "$*" >&2; exit 1; }

tool() {
  local rev root package features=()
  rev=$(sed -n 's/^rune = .*rev = "\([0-9a-f]*\)".*/\1/p' Cargo.toml)
  [ -n "$rev" ] || die "no Rune rev in Cargo.toml"
  root=$ROOT/target/rune-tools/$rev
  case "$1" in
    rune) package=rune-cli ;;
    rune-update-sign) package=rune-update features=(--features manifest-sign) ;;
    *) die "unknown tool $1" ;;
  esac
  if [ ! -x "$root/bin/$1" ]; then
    echo "Building $1 at Rune ${rev:0:8}" >&2
    CARGO_TARGET_DIR=$ROOT/target/rune-tools/build cargo install -q --locked --root "$root" \
      --git https://github.com/anomalyco/rune --rev "$rev" "$package" --bin "$1" ${features[@]+"${features[@]}"} >&2
  fi
  echo "$root/bin/$1"
}

RELEASE=(--release) PROFILE=release
case "${1:-}" in
  --tool) tool "${2:?--tool needs a name}"; exit ;;
  --identity) echo "$ID $SCHEME"; exit ;;
  --debug) RELEASE=() PROFILE=debug ;;
  "") ;;
  *) die "unknown argument $1" ;;
esac

VERSION=${VERSION:-0.1.$(git rev-list --count HEAD)}
BUILD=${BUILD:-$(date -u +%Y%m%d%H%M)}
RUNE=$(tool rune)
APP=$ROOT/target/bundle/Clawban.app
BUILT=${CARGO_TARGET_DIR:-target}/$PROFILE

cargo build --locked ${RELEASE[@]+"${RELEASE[@]}"} -p clawban-mac -p clawban-mcp-bridge -p clawban-rex-hook
# Ad hoc here, whatever identity is set: adding the helpers would break this signature, so the real one comes last.
env -u APPLE_SIGN_IDENTITY "$RUNE" bundle --manifest-path apps/mac/Cargo.toml --bin-path "$BUILT/clawban" \
  --out-dir target/bundle --version "$VERSION" --build-version "$BUILD" >/dev/null

PLIST=$APP/Contents/Info.plist
set_key() { plutil -replace "$1" -string "$2" "$PLIST"; }
set_key CFBundleIdentifier "$ID"
set_key CFBundleURLTypes.0.CFBundleURLName "$ID"
# As a whole: replacing one item of a list adds to it.
plutil -replace CFBundleURLTypes.0.CFBundleURLSchemes -json "[\"$SCHEME\"]" "$PLIST"
set_key CFBundleDisplayName "$DISPLAY_NAME"
[ -z "${SPARKLE_PUBLIC_KEY:-}" ] || set_key SUPublicEDKey "$SPARKLE_PUBLIC_KEY"
[ -z "${SPARKLE_STABLE_FEED:-}" ] || set_key SUFeedURL "$SPARKLE_STABLE_FEED"
[ -z "${SPARKLE_BETA_FEED:-}" ] || set_key ClawbanBetaFeedURL "$SPARKLE_BETA_FEED"
if [ -n "${CLAWBAN_UPDATE_KEY:-}" ]; then
  set_key ClawbanUpdatePublicKey "$CLAWBAN_UPDATE_KEY"
  set_key ClawbanUpdateStableFeed "${CLAWBAN_STABLE_FEED:?needed with CLAWBAN_UPDATE_KEY}"
  set_key ClawbanUpdateBetaFeed "${CLAWBAN_BETA_FEED:?needed with CLAWBAN_UPDATE_KEY}"
  set_key ClawbanUpdateTeam "${CLAWBAN_UPDATE_TEAM:?needed with CLAWBAN_UPDATE_KEY}"
  [ -z "${CLAWBAN_UPDATE_REQUIREMENT:-}" ] || set_key ClawbanUpdateRequirement "$CLAWBAN_UPDATE_REQUIREMENT"
fi

# Inside out: codesign seals the helpers into the app's signature. No hardened runtime, like the Swift app (D5: not
# notarised, so nothing asks for it).
IDENTITY=${APPLE_SIGN_IDENTITY:--}
sign() { HOME=${CLAWBAN_SIGN_HOME:-$HOME} codesign --force --sign "$IDENTITY" "$@"; }
for helper in "${HELPERS[@]}"; do
  cp "$BUILT/${helper#*:}" "$APP/Contents/MacOS/${helper%%:*}"
  sign --identifier "$ID.${helper%%:*}" "$APP/Contents/MacOS/${helper%%:*}"
done
sign --identifier "$ID" "$APP"

# What a release can't do without.
codesign --verify --deep --strict "$APP" || die "signature check failed"
plutil -lint -s "$PLIST" || die "Info.plist is broken"
has() { # <key> <value>
  local value
  value=$(plutil -extract "$1" raw "$PLIST" 2>/dev/null) || die "Info.plist has no $1"
  [ "$value" = "$2" ] || die "Info.plist has $1 = $value, not $2"
}
has CFBundleExecutable clawban
has CFBundleShortVersionString "$VERSION"
has CFBundleVersion "$BUILD"
has CFBundleDisplayName "$DISPLAY_NAME"
has CFBundleIdentifier "$ID"
has CFBundleURLTypes 1
has CFBundleURLTypes.0.CFBundleURLSchemes 1
has CFBundleURLTypes.0.CFBundleURLSchemes.0 "$SCHEME"
[ "$(codesign -dv "$APP" 2>&1 | sed -n 's/^Identifier=//p')" = "$ID" ] || die "the app isn't signed as $ID"
[ -s "$APP/Contents/Resources/$(plutil -extract CFBundleIconFile raw "$PLIST" | sed 's/\.icns$//').icns" ] || die "the app has no icon"
echo "$APP $VERSION ($BUILD), signed with ${APPLE_SIGN_IDENTITY:-an ad hoc signature}"

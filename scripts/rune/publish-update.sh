#!/bin/bash
# Build a beta of the Rune Mac app and publish it as a GitHub prerelease: rust/docs/releasing-rune.md.
#
#   scripts/rune/publish-update.sh --dry-run [--out <folder>]   everything but the upload; prints the gh commands instead
#   scripts/rune/publish-update.sh                              the real thing; normally only CI runs it
#
# It writes, into a new temporary folder or the empty one given:
#   Clawban.app, Clawban-<version>.zip   the build
#   appcast.xml                          offers it to Swift copies, which update through Sparkle, on either track
#   beta.json, stable.json               offer it to Rune copies. Both are signed now, so promoting needs no key:
#                                        nobody reads stable.json until scripts/rune/promote-release.sh
#
# One key signs both, a file on the build Mac and never in this repo: ~/.clawban-release/sparkle-ed25519.key, the Sparkle key.
# CLAWBAN_SPARKLE_KEY_FILE names another file for the zip's Sparkle signature, CLAWBAN_MANIFEST_KEY_FILE for the manifests.
# Without it, and without the Apple Development identity, a dry run makes throwaway ones and says so. A real run
# refuses to start with a lab key, and for any commit that isn't on origin/main.
#
# Version: 0.1.<commit count>. Build number, and the manifests' sequence: the UTC time.
set -euo pipefail
cd "$(dirname "$0")/../.."
ROOT=$PWD
REPO=${CLAWBAN_RELEASES_REPO:-sidpremkumar/clawban}
RELEASE_ID=com.sidpremkumar.clawban
FEED_TAG=beta-feed
say() { printf '\n==> %s\n' "$*"; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }
# One value of project.yml, which stays the one place that names the Sparkle key, its feeds and the identity.
project() {
  local value
  value=$(sed -n "s/^ *$1: *//p" project.yml | head -1 | sed 's/^"\(.*\)"$/\1/')
  [ -n "$value" ] || die "project.yml has no $1"
  echo "$value"
}

DRY_RUN=0 OUT=
while [ $# -gt 0 ]; do
  case "$1" in
    --dry-run) DRY_RUN=1 ;;
    --out) OUT=${2:?--out needs a folder}; shift ;;
    *) die "unknown argument $1" ;;
  esac
  shift
done

for tool in cargo swift ditto git python3 xmllint plutil; do command -v "$tool" >/dev/null || die "$tool not found"; done

# --- Which keys, before anything is built ---------------------------------------------------------------------------
MANIFEST_KEY=${CLAWBAN_MANIFEST_KEY_FILE:-$HOME/.clawban-release/sparkle-ed25519.key}
SPARKLE_KEY=${CLAWBAN_SPARKLE_KEY_FILE:-$HOME/.clawban-release/sparkle-ed25519.key}
read -r BUNDLE_ID _ <<<"$(CLAWBAN_SHIPPED=1 rust/scripts/bundle-mac.sh --identity)"
SPARKLE_PUBLIC=$(project SUPublicEDKey)
IDENTITY=$(project CODE_SIGN_IDENTITY)
TEAM=$(project DEVELOPMENT_TEAM)
# The certificate's SHA-1: the keychain can hold several with that name, and codesign stops at a name that is ambiguous.
find_identity() { rust/scripts/signing-identity.py find "$IDENTITY" "$TEAM"; }

if [ "$DRY_RUN" = 0 ]; then
  [ -f "$MANIFEST_KEY" ] || die "no manifest key at $MANIFEST_KEY (rust/docs/releasing-rune.md)"
  SIGNED_WITH=$(scripts/rune/manifest-key.sh "$MANIFEST_KEY")
  echo "signed with: $SIGNED_WITH"
  case "$SIGNED_WITH" in "release key "*) ;; *) die "refusing to publish with a lab key: $MANIFEST_KEY isn't the key in scripts/rune/manifest-key.pub" ;; esac
  [ "$BUNDLE_ID" = "$RELEASE_ID" ] || die "rust/apps/mac/rune.toml has the bundle id $BUNDLE_ID, not $RELEASE_ID"
  [ -f "$SPARKLE_KEY" ] || die "no Sparkle key at $SPARKLE_KEY (docs/releasing.md)"
  [ "$(swift rust/scripts/ed25519.swift public "$SPARKLE_KEY")" = "$SPARKLE_PUBLIC" ] || die "$SPARKLE_KEY isn't the key in project.yml's SUPublicEDKey"
  SIGNER=$(find_identity)
  command -v gh >/dev/null && gh auth status >/dev/null 2>&1 || die "gh isn't logged in (gh auth login)"
  [ -z "$(git status --porcelain --untracked-files=no)" ] || die "there are uncommitted changes: a release has to be a commit"
  git fetch origin main --quiet
  git merge-base --is-ancestor HEAD origin/main || die "HEAD isn't on origin/main: only main is published"
fi
[ "$(git rev-parse --is-shallow-repository)" = false ] || die "this is a shallow clone, and the version is the commit count (git fetch --unshallow)"

SHA=$(git rev-parse --short HEAD)
VERSION=0.1.$(git rev-list --count HEAD)
BUILD=$(date -u +%Y%m%d%H%M)
TAG=v$VERSION
ZIP=Clawban-$VERSION.zip
URL=https://github.com/$REPO/releases/download/$TAG/$ZIP
if [ "$DRY_RUN" = 0 ] && git ls-remote --exit-code --tags origin "refs/tags/$TAG" >/dev/null 2>&1; then die "tag $TAG already exists on origin"; fi

[ -n "$OUT" ] || OUT=$(mktemp -d "${TMPDIR:-/tmp}/clawban-rune.XXXXXX")
mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
[ -z "$(ls -A "$OUT")" ] || die "$OUT isn't empty"
# Throwaway keys live here, apart from the output, and are gone at the end.
WORK=$(mktemp -d "${TMPDIR:-/tmp}/clawban-rune-keys.XXXXXX")
trap 'rm -rf "$WORK"' EXIT

if [ "$DRY_RUN" = 1 ]; then
  if [ ! -f "$MANIFEST_KEY" ]; then
    MANIFEST_KEY=$WORK/manifest.key
    "$(rust/scripts/bundle-mac.sh --tool rune-update-sign)" keygen --out "$MANIFEST_KEY" >/dev/null
  fi
  SIGNED_WITH=$(scripts/rune/manifest-key.sh "$MANIFEST_KEY")
  echo "signed with: $SIGNED_WITH"
  SIGNER=$(find_identity) || { SIGNER=; echo "note: a dry run goes on without it"; }
fi
MANIFEST_PUBLIC=$(swift rust/scripts/ed25519.swift public "$MANIFEST_KEY")
ZIP_PUBLIC=$SPARKLE_PUBLIC ZIP_SIGNED_WITH="the Sparkle key in project.yml"
if [ "$DRY_RUN" = 1 ] && [ ! -f "$SPARKLE_KEY" ]; then
  SPARKLE_KEY=$WORK/sparkle.key
  (umask 077 && head -c 32 /dev/urandom | base64 >"$SPARKLE_KEY")
  ZIP_PUBLIC=$(swift rust/scripts/ed25519.swift public "$SPARKLE_KEY")
  ZIP_SIGNED_WITH="lab key (Swift copies refuse it)"
elif [ "$DRY_RUN" = 1 ]; then
  [ "$(swift rust/scripts/ed25519.swift public "$SPARKLE_KEY")" = "$SPARKLE_PUBLIC" ] || die "$SPARKLE_KEY isn't the key in project.yml's SUPublicEDKey"
fi
if [ -n "$SIGNER" ]; then
  SIGN_HOME=$HOME APP_SIGNED_WITH="$IDENTITY, SHA-1 $SIGNER"
else
  # shellcheck source=rust/scripts/lab-signing.sh
  . rust/scripts/lab-signing.sh
  lab_signing_setup "$WORK/signing" LAB
  SIGNER=$(lab_sha1 LAB) SIGN_HOME=$LAB_SIGNING/home APP_SIGNED_WITH="a self-signed lab certificate (this Mac has no Apple Development identity)"
fi
# Before the build, which takes minutes: a wrong key or certificate shows at once.
echo "manifests will be signed with: $SIGNED_WITH, public key $MANIFEST_PUBLIC"
echo "zip will be signed for Sparkle with: $ZIP_SIGNED_WITH"
echo "app will be signed with: $APP_SIGNED_WITH"

# --- Build ----------------------------------------------------------------------------------------------------------
say "Building Clawban $VERSION ($BUILD) from $SHA"
[ -z "$(git status --porcelain --untracked-files=no)" ] || echo "note: uncommitted changes are in the build"
VERSION=$VERSION BUILD=$BUILD CLAWBAN_SHIPPED=1 \
  APPLE_SIGN_IDENTITY=$SIGNER CLAWBAN_SIGN_HOME=$SIGN_HOME \
  CLAWBAN_BETA_FEED=https://github.com/$REPO/releases/download/$FEED_TAG/beta.json \
  CLAWBAN_STABLE_FEED=https://github.com/$REPO/releases/latest/download/stable.json \
  CLAWBAN_UPDATE_KEY=$MANIFEST_PUBLIC CLAWBAN_UPDATE_TEAM=$TEAM CLAWBAN_UPDATE_REQUIREMENT= \
  SPARKLE_PUBLIC_KEY=$SPARKLE_PUBLIC SPARKLE_STABLE_FEED=$(project SUFeedURL) SPARKLE_BETA_FEED=$(project ClawbanBetaFeedURL) \
  rust/scripts/bundle-mac.sh >"$WORK/build.log" 2>&1 || { tail -40 "$WORK/build.log" >&2; die "the build failed"; }
APP=$OUT/Clawban.app
ditto rust/target/bundle/Clawban.app "$APP"
# It has the installed app's id. Left in the build folder, macOS could open it for a clawban:// link.
rm -rf rust/target/bundle/Clawban.app
codesign --verify --deep --strict "$APP" || die "signature check failed"
plist() { plutil -extract "$1" raw "$APP/Contents/Info.plist"; }
[ "$(plist SUPublicEDKey)" = "$SPARKLE_PUBLIC" ] || die "SUPublicEDKey isn't project.yml's: Swift copies would refuse the update"
for name in clawban clawban-mcp clawban-mcp-bridge clawban-rex-hook; do
  [ -x "$APP/Contents/MacOS/$name" ] || die "the bundle has no $name"
  codesign --verify --strict "$APP/Contents/MacOS/$name" || die "$name isn't signed"
  printf '  Contents/MacOS/%-20s signed as %s\n' "$name" "$(codesign -dv "$APP/Contents/MacOS/$name" 2>&1 | sed -n 's/^Identifier=//p')"
done
echo "  codesign --verify --deep --strict: ok"
# Would installed copies accept it? A lab certificate is one that they refuse.
[ "$SIGN_HOME" != "$HOME" ] || rust/scripts/signing-identity.py check "$APP" "$BUNDLE_ID" "$IDENTITY" "$TEAM"
echo "  Info.plist: $(plist CFBundleIdentifier), $(plist CFBundleShortVersionString) ($(plist CFBundleVersion)), SUPublicEDKey as in project.yml"
echo "  app signed with: $APP_SIGNED_WITH"

# --- Package and sign -----------------------------------------------------------------------------------------------
say "Packaging $ZIP"
ditto -c -k --sequesterRsrc --keepParent "$APP" "$OUT/$ZIP"
ATTRS=$("$(rust/scripts/sparkle.sh)/bin/sign_update" --ed-key-file "$SPARKLE_KEY" "$OUT/$ZIP") || die "Sparkle signing failed"
SIGNATURE=$(sed -n 's/.*sparkle:edSignature="\([^"]*\)".*/\1/p' <<<"$ATTRS")
swift rust/scripts/ed25519.swift verify "$ZIP_PUBLIC" "$SIGNATURE" "$OUT/$ZIP" || die "the zip's Sparkle signature is wrong"
echo "  $(du -h "$OUT/$ZIP" | cut -f1 | tr -d ' '), signed for Sparkle with: $ZIP_SIGNED_WITH"

# Notes as today: scripts/beta-notes.py groups the commits by beta for Sparkle's window. The release body names the commit,
# which scripts/ci-release-plan.sh compares the next push with.
NOTES=(--version "$VERSION" --build "$BUILD" --html-out "$OUT/notes.html" --notes-out "$OUT/notes.md")
if [ "$DRY_RUN" = 1 ]; then NOTES+=(--dry-run); else NOTES+=(--repo "$REPO"); fi
python3 -I scripts/beta-notes.py "${NOTES[@]}"
# shellcheck disable=SC2016
printf '%s\n\nBuilt from `%s` (build `%s`).\n' "$(cat "$OUT/notes.md")" "$SHA" "$BUILD" >"$OUT/release-body.md"
scripts/rune/appcast.sh "$VERSION" "$BUILD" "$URL" "$ATTRS" "$OUT/notes.html" >"$OUT/appcast.xml"
xmllint --noout "$OUT/appcast.xml" || die "appcast.xml isn't valid XML"

SIGN=$(rust/scripts/bundle-mac.sh --tool rune-update-sign)
for channel in beta stable; do
  "$SIGN" manifest --app clawban --artifact mac --channel $channel --version "$VERSION" --sequence "$BUILD" \
    --target "darwin-aarch64=$OUT/$ZIP@$URL" --notes-file "$OUT/notes.md" --key-file "$MANIFEST_KEY" -o "$OUT/$channel.json" >/dev/null
done
[ "$(plist ClawbanUpdatePublicKey)" = "$MANIFEST_PUBLIC" ] || die "the bundle doesn't trust the key that signed its manifests"
SHA256=$(shasum -a 256 "$OUT/$ZIP" | cut -d' ' -f1)
say "Manifests"
python3 -I - "$SHA256" "$OUT/beta.json" "$OUT/stable.json" <<'PY'
import json, sys
for path in sys.argv[2:]:
    manifest = json.load(open(path))
    target = manifest["release"]["targets"]["darwin-aarch64"]
    if target["sha256"] != sys.argv[1] or not target.get("signature"):
        sys.exit(f"error: {path} has the wrong checksum, or no signature")
    print(f"  {manifest['channel']}.json: channel {manifest['channel']}, version {manifest['release']['version']}, "
          f"sequence {manifest['sequence']}\n    sha256 {target['sha256']}")
PY
echo "  signed with: $SIGNED_WITH"

# --- Upload ---------------------------------------------------------------------------------------------------------
publish() {
  if [ "$DRY_RUN" = 1 ]; then { printf '  gh'; printf ' %q' "$@"; echo; } | sed "s#$OUT/##g"; else gh "$@"; fi
}
if [ "$DRY_RUN" = 1 ]; then say "Would run"; else say "Creating the GitHub prerelease $TAG"; fi
publish release create "$TAG" "$OUT/$ZIP" "$OUT/appcast.xml" "$OUT/beta.json" "$OUT/stable.json" --repo "$REPO" \
  --target "$(git rev-parse HEAD)" --prerelease --latest=false --title "Clawban $VERSION" --notes-file "$OUT/release-body.md"
# A rolling prerelease that always has the newest build's feeds. It exists since the Swift app's first beta.
if [ "$DRY_RUN" = 0 ] && ! gh release view "$FEED_TAG" --repo "$REPO" >/dev/null 2>&1; then
  gh release create "$FEED_TAG" --repo "$REPO" --target "$(git rev-parse HEAD)" --prerelease --latest=false \
    --title "Clawban beta feed" --notes "The feeds that copies opted in to beta updates read. Every build replaces them. Don't delete it."
fi
publish release upload "$FEED_TAG" "$OUT/appcast.xml" "$OUT/beta.json" --repo "$REPO" --clobber

echo
echo "Written to $OUT:"
(cd "$OUT" && ls -1 | sed 's/^/  /')
if [ "$DRY_RUN" = 1 ]; then
  printf '\nsigned with: %s\ndry run: nothing uploaded\n' "$SIGNED_WITH"
else
  say "Published beta $TAG. Beta copies pick it up within 30 min; scripts/rune/promote-release.sh releases it to everyone."
fi

#!/bin/bash
# Packs Clawban.app: the six programs, its icon and its Info.plist, signed from the inside out with the hardened runtime, then looked over by
# check.sh. It opens nothing. Usage: pack.sh APP [--built FOLDER]      pack.sh build/pack/Clawban.app
# What it packs is the last commit, from a clean copy of it, so what isn't committed isn't in the app. --built takes the programs of a folder
# instead, for tests: such an app says that its build is "dev", so it gets neither a certificate nor feeds.
# The app is made beside its place and gets there only once check.sh found nothing wrong. Until then, what was there stays.
#
# Environment, all optional:
#   BLOOD         the compiler, ~/.blood/bin/blood without it. Only the version that scripts/check.sh names is taken, so the build Mac needs that one.
#   PACK_ID       its bundle id, which has to begin with dev.clawban.blood. An app with the installed app's id would work in that one's folder and take
#                 its links, so this script doesn't make one.
#   PACK_VERSION  0.1.<commit count> without it
#   PACK_BUILD    the UTC time without it, as 202612212130
#   PACK_SIGN     the identity to sign with, `-` without it: no certificate
#   PACK_TEAM     with a certificate: the team that it has to be of
#   PACK_FEED, PACK_BETA_FEED, PACK_KEY, PACK_REQUIREMENT   the two feeds of updates, the public key they are signed with, and what macOS has to find
#                 in an update's signature. All four or none.
set -euo pipefail
die() { echo "pack: $*" >&2; exit 1; }
root="$(cd "$(dirname "$0")/.." && pwd)"
app="${1:-}" built=""
[ "${2:-}" != --built ] || built="$(cd "${3:?--built needs a folder}" && pwd)"
case "$app" in *.app) ;; *) die "usage: pack.sh APP [--built FOLDER], and APP ends in .app" ;; esac
# Where it really goes, before anything is written: also a folder that isn't there yet, behind a link.
up="$(dirname -- "$app")" rest="/$(basename -- "$app")"
while [ ! -e "$up" ] && [ ! -L "$up" ]; do rest="/$(basename -- "$up")$rest" up="$(dirname -- "$up")"; done
case "$rest/" in */../*) die "$app goes up from a folder that isn't there" ;; esac
up="$(realpath -- "$up" 2>/dev/null)" && [ -n "$up" ] || die "where $app would go can't be read"
app="${up%/}$rest"
[ ! -L "$app" ] || die "$app is a link"
case "$(tr '[:upper:]' '[:lower:]' <<< "$app")" in */applications/*) die "not into a folder of installed apps" ;; esac
id="${PACK_ID:-dev.clawban.blood.pack}" sign="${PACK_SIGN:--}"
# Only what this script made goes.
[ ! -e "$app" ] || [[ "$(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist" 2>/dev/null)" == dev.clawban.blood.* ]] || die "$app is there and isn't one of these"
[[ "$id" =~ ^dev\.clawban\.blood\.[a-z0-9.]+$ ]] || die "the id $id isn't one for development"
version="${PACK_VERSION:-0.1.$(git -C "$root" rev-list --count HEAD)}" build="${PACK_BUILD:-$(date -u +%Y%m%d%H%M)}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && "$build" =~ ^[0-9]{12}$ ]] || die "$version ($build) is no version"
# Where updates come from, and what one has to be signed like. Without all four, the app never looks for one.
feeds=()
if [ -n "${PACK_FEED:-}${PACK_BETA_FEED:-}${PACK_KEY:-}${PACK_REQUIREMENT:-}" ]; then
    feeds=("SUFeedURL=${PACK_FEED:?}" "ClawbanBetaFeedURL=${PACK_BETA_FEED:?}" "SUPublicEDKey=${PACK_KEY:?}" "ClawbanUpdateRequirement=${PACK_REQUIREMENT:?}")
fi
team=none
[ "$sign" = - ] || team="${PACK_TEAM:?which team is the certificate of?}"
[[ "$team" =~ ^(none|[A-Z0-9]{10})$ && ( "$sign" = - || "$team" != none ) ]] || die "$team is no team"
[ -z "$built" ] || [ "$sign" = - -a ${#feeds[@]} = 0 ] || die "--built is for tests, so not with a certificate or feeds"
# <name in the bundle>:<program>. The Rust app looks for its update's program under this first name in small letters, agents' settings name
# clawban-mcp and clawban-rex-hook, and the engine finds the other three beside itself.
programs=(clawban:mac clawban-engine:engine.main clawban-mcp-server:mcp.server clawban-mcp:mcp.bridge clawban-rex-hook:rex.hook clawban-workshop:workshop.main)

if [ -z "$built" ]; then
    blood="${BLOOD:-$HOME/.blood/bin/blood}" wanted="$(sed -n 's/^WANTED="\(.*\)"$/\1/p' "$root/scripts/check.sh")"
    have="$("$blood" --version 2>/dev/null || true)"
    [[ -n "$wanted" && "$have" == "$wanted"* ]] || die "wanted ${wanted% }, found ${have:-no blood}"
    # Always the same folder, or Blood would build everything anew.
    work="$root/build/pack" source="$root/build/pack/source" built="$root/build/pack/programs"
    mkdir -p "$built"
    rm -rf "$source"
    mkdir "$source"
    git -C "$root/.." archive HEAD blood | tar -x -C "$source"
    line='pub const BUILD: str = "dev"'
    [ "$(grep -cxF "$line" "$source/blood/data/engine.blood")" = 1 ] || die "data/engine.blood has no line for the build"
    sed -i '' "s/^$line\$/pub const BUILD: str = \"$version ($build)\"/" "$source/blood/data/engine.blood"
    # Blood clears its cache of packages by itself. What is there already isn't loaded again.
    (cd "$source/blood" && "$blood" pkg fetch >/dev/null) || die "the packages can't be fetched"
    for one in "${programs[@]}"; do
        (cd "$source/blood" && nice "$blood" --db "$work/db" build "${one#*:}.main" -o "$built/${one%%:*}") || die "${one#*:} doesn't build"
    done
fi

sparkle="$("$root/pack/sparkle.sh")/Sparkle.framework"
mkdir -p "$(dirname "$app")"
beside="$(mktemp -d "$(dirname "$app")/.pack.XXXXXX")"
trap 'rm -rf "$beside"' EXIT
place="$app" app="$beside/$(basename "$app")"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
plist="$app/Contents/Info.plist"
cp "$root/pack/AppIcon.icns" "$app/Contents/Resources/"
"$root/pack/info.sh" "$plist" "$id" "$version" "$build"
for pair in ${feeds[@]+"${feeds[@]}"}; do plutil -insert "${pair%%=*}" -string "${pair#*=}" "$plist"; done
# Always there, so that Sparkle never installs in silence, past our own look at the update.
plutil -insert SUAllowsAutomaticUpdates -bool false "$plist"
plutil -insert SUEnableAutomaticChecks -bool false "$plist"
for key in SURequireSignedFeed SUVerifyUpdateBeforeExtraction; do plutil -insert $key -bool true "$plist"; done
# Never. After 20 days of a wrong feed Sparkle would else take it as it is, and then an archive that only has a Developer ID of our team, not our key.
plutil -insert SUSignedFeedFailureExpirationInterval -integer 0 "$plist"

seal() { local said; said="$(codesign --force --timestamp=none --options runtime --sign "$sign" "$@" 2>&1)" || die "codesign refused ${*: -1}: $said"; }
# Sparkle without what only sandboxed apps need, for arm64 only, and signed by us from the inside out.
framework="$app/Contents/Frameworks/Sparkle.framework"
mkdir "$app/Contents/Frameworks"
ditto "$sparkle" "$framework"
(cd "$framework" && rm -rf XPCServices Headers PrivateHeaders Modules Versions/B/{XPCServices,Headers,PrivateHeaders,Modules})
for one in Autoupdate Updater.app/Contents/MacOS/Updater Sparkle; do lipo -thin arm64 "$framework/Versions/B/$one" -output "$framework/Versions/B/$one"; done
seal --identifier org.sparkle-project.Sparkle.Autoupdate "$framework/Versions/B/Autoupdate"
seal "$framework/Versions/B/Updater.app"
seal "$framework"
# The app itself is last, for its signature holds those of all the others.
for one in "${programs[@]:1}"; do
    cp "$built/${one%%:*}" "$app/Contents/MacOS/"
    seal --identifier "$id.${one%%:*}" "$app/Contents/MacOS/${one%%:*}"
done
cp "$built/clawban" "$app/Contents/MacOS/"
# Without a certificate macOS takes Sparkle for a stranger's, and wouldn't load it. With one, the app never gets this.
rights=()
if [ "$sign" = - ]; then
    printf '<plist version="1.0"><dict><key>com.apple.security.cs.disable-library-validation</key><true/></dict></plist>' >"$beside/rights.plist"
    rights=(--entitlements "$beside/rights.plist")
fi
seal --identifier "$id" ${rights[@]+"${rights[@]}"} "$app"
"$root/pack/check.sh" "$app" --id "$id" --version "$version" --build "$build" --team "$team" || die "the app isn't right, so it is no build"
rm -rf "$place"
mv "$app" "$place"
echo "$place $version ($build)"

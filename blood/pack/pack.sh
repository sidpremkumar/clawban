#!/bin/bash
# Packs Clawban.app: the eight programs, its icon and its Info.plist, signed from the inside out with the hardened runtime, then looked over by
# check.sh. It opens nothing. Usage: pack.sh APP [--built FOLDER | --release]      pack.sh build/pack/Clawban.app
# What it packs is the last commit, from a clean copy of it, so what isn't committed isn't in the app. --built takes the programs of a folder
# instead, for tests: such an app says that its build is "dev", so it gets neither a certificate nor feeds.
# --release makes the app that is installed: with its id, its name and its links. That takes a certificate by its SHA-1, the team it has to be of,
# the two feeds and their key.
# It never replaces anything.
# The app is made beside its place and gets there only once check.sh found nothing wrong. Until then, what was there stays.
#
# Environment, all optional:
#   BLOOD         the compiler, ~/.blood/bin/blood without it. Only the version that scripts/check.sh names is taken, so the build Mac needs that one.
#   PACK_ID       its bundle id, which has to begin with dev.clawban.blood. An app with the installed app's id would work in that one's folder and take
#                 its links, so only --release makes one.
#   PACK_VERSION  0.1.<commit count> without it
#   PACK_BUILD    the UTC time without it, as 202612212130
#   PACK_SIGN     the identity to sign with, `-` without it: no certificate
#   PACK_TEAM     with a certificate: the team that it has to be of
#   PACK_FEED, PACK_BETA_FEED, PACK_KEY   the two feeds of updates, and the public key they are signed with. All three or none.
#   PACK_REQUIREMENT   with those: what macOS has to find in an update's signature. Without it: this id and, with a certificate, an Apple
#                 certificate for development of the same team.
set -euo pipefail
die() { echo "pack: $*" >&2; exit 1; }
root="$(cd "$(dirname "$0")/.." && pwd)"
app="${1:-}" built="" release=""
case "${2:-}" in
    "") ;;
    --built) built="$(cd "${3:?--built needs a folder}" && pwd)" ;;
    --release) release=--release; [ $# = 2 ] || die "--release stands alone" ;;
    *) die "$2 is nothing it knows" ;;
esac
case "$app" in *.app) ;; *) die "usage: pack.sh APP [--built FOLDER | --release], and APP ends in .app" ;; esac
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
if [ -n "$release" ]; then
    [ ! -e "$app" ] || die "$app is there already"
    [ -z "${PACK_ID:-}${PACK_REQUIREMENT:-}" ] || die "a release has its own id, and its own rule for updates"
    [[ "$sign" =~ ^[0-9A-F]{40}$ ]] || die "a release needs a certificate, by its SHA-1"
    [[ "${PACK_TEAM:-}" =~ ^[A-Z0-9]{10}$ ]] || die "a release needs the team of its certificate"
    [ -n "${PACK_FEED:-}" ] && [ -n "${PACK_BETA_FEED:-}" ] && [ -n "${PACK_KEY:-}" ] || die "a release has to say where its updates come from: PACK_FEED, PACK_BETA_FEED and PACK_KEY"
    id=com.sidpremkumar.clawban
fi
[ -n "${PACK_VERSION:-}" ] || [ "$(git -C "$root" rev-parse --is-shallow-repository)" = false ] || die "this is a shallow clone, and the version is the number of commits"
version="${PACK_VERSION:-0.1.$(git -C "$root" rev-list --count HEAD)}" build="${PACK_BUILD:-$(date -u +%Y%m%d%H%M)}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && "$build" =~ ^[0-9]{12}$ ]] || die "$version ($build) is no version"
# Where updates come from, and what one has to be signed like. Without these, the app never looks for one.
feeds=() rule="identifier \"$id\""
[ "$sign" = - ] || rule="anchor apple generic and identifier \"$id\" and certificate 1[field.1.2.840.113635.100.6.2.1] exists and certificate leaf[field.1.2.840.113635.100.6.1.12] exists and certificate leaf[subject.OU] = \"${PACK_TEAM:-}\""
if [ -n "${PACK_FEED:-}${PACK_BETA_FEED:-}${PACK_KEY:-}${PACK_REQUIREMENT:-}" ]; then
    feeds=("SUFeedURL=${PACK_FEED:?}" "ClawbanBetaFeedURL=${PACK_BETA_FEED:?}" "SUPublicEDKey=${PACK_KEY:?}" "ClawbanUpdateRequirement=${PACK_REQUIREMENT:-$rule}")
fi
team=none
[ "$sign" = - ] || team="${PACK_TEAM:?which team is the certificate of?}"
[[ "$team" =~ ^(none|[A-Z0-9]{10})$ && ( "$sign" = - || "$team" != none ) ]] || die "$team is no team"
[ -z "$built" ] || [ "$sign" = - -a ${#feeds[@]} = 0 ] || die "--built is for tests, so not with a certificate or feeds"
# <name in the bundle>:<program>. The older app looks for its update's program under this first name in small letters, agents' settings name
# clawban-mcp and clawban-rex-hook, the engine finds clawban, clawban-mcp-server, clawban-workshop and clawban-gate beside itself, and the app clawban-engine and clawban-guard.
programs=(clawban:mac clawban-engine:engine.main clawban-mcp-server:mcp.server clawban-guard:recover.beside clawban-mcp:mcp.bridge clawban-rex-hook:rex.hook clawban-workshop:workshop.main clawban-gate:link)

if [ -z "$built" ]; then
    blood="${BLOOD:-$HOME/.blood/bin/blood}" wanted="$(sed -n 's/^WANTED="\(.*\)"$/\1/p' "$root/scripts/check.sh")"
    have="$("$blood" --version 2>/dev/null || true)"
    [[ -n "$wanted" && "$have" == "$wanted"* ]] || die "wanted ${wanted% }, found ${have:-no blood}"
    # Always the same folder, or Blood would build everything anew.
    work="$root/build/pack" source="$root/build/pack/source" built="$root/build/pack/programs"
    mkdir -p "$built"
    rm -rf "$source"
    mkdir "$source"
    # By way of a file: tar stops at the archive's end mark, and a git that still writes the zeros after it into a pipe ends with SIGPIPE, now and then
    # and without a word.
    git -C "$root/.." archive -o "$work/source.tar" HEAD blood
    tar -xf "$work/source.tar" -C "$source"
    rm "$work/source.tar"
    line='pub const BUILD: str = "dev"'
    [ "$(grep -cxF "$line" "$source/blood/build_id/build_id.blood")" = 1 ] || die "build_id/build_id.blood has no line for the build"
    sed -i '' "s/^$line\$/pub const BUILD: str = \"$version ($build)\"/" "$source/blood/build_id/build_id.blood"
    # Blood clears its cache of packages by itself. What is there already isn't loaded again.
    (cd "$source/blood" && "$blood" pkg fetch >/dev/null) || die "the packages can't be fetched"
    # Build Swift clawban-gate and 3 balanced Blood lanes concurrently; each lane gets its own --db (seeded via APFS clone from CLAWBAN_PACK_DB when set).
    logs="$work/logs"
    rm -rf "$logs" && mkdir -p "$logs"
    build_lane() {
        local slot="$1"; shift
        local db="$work/db-$slot" one
        if [ -n "${CLAWBAN_PACK_DB:-}" ] && [ -d "${CLAWBAN_PACK_DB}" ] && [ ! -d "$db" ]; then
            cp -cRp "$CLAWBAN_PACK_DB" "$db" 2>/dev/null || rm -rf "$db"
        fi
        for one in "$@"; do
            (cd "$source/blood" && "$blood" --db "$db" build "${one#*:}.main" -o "$built/${one%%:*}") || { echo "${one#*:} doesn't build" >&2; return 1; }
        done
    }
    pids=() names=()
    "$source/blood/link/build.sh" "$work/link" "$built/clawban-gate" >"$logs/link.log" 2>&1 & pids+=($!) names+=("clawban-gate")
    build_lane 1 clawban:mac clawban-guard:recover.beside >"$logs/lane1.log" 2>&1 & pids+=($!) names+=("lane1")
    build_lane 2 clawban-engine:engine.main clawban-mcp-server:mcp.server clawban-mcp:mcp.bridge >"$logs/lane2.log" 2>&1 & pids+=($!) names+=("lane2")
    build_lane 3 clawban-workshop:workshop.main clawban-rex-hook:rex.hook >"$logs/lane3.log" 2>&1 & pids+=($!) names+=("lane3")
    failed=""
    for i in "${!pids[@]}"; do
        if ! wait "${pids[$i]}"; then
            [ -n "$failed" ] || failed="${names[$i]}"
        fi
    done
    if [ -n "$failed" ]; then
        for f in "$logs"/*.log; do [ ! -s "$f" ] || cat "$f" >&2; done
        die "$failed doesn't build"
    fi
fi

sparkle="$("$root/pack/sparkle.sh")/Sparkle.framework"
mkdir -p "$(dirname "$app")"
beside="$(mktemp -d "$(dirname "$app")/.pack.XXXXXX")"
trap 'rm -rf "$beside"' EXIT
place="$app" app="$beside/$(basename "$app")"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
plist="$app/Contents/Info.plist"
cp "$root/pack/AppIcon.icns" "$app/Contents/Resources/"
"$root/pack/info.sh" "$plist" "$id" "$version" "$build" $release
for pair in ${feeds[@]+"${feeds[@]}"}; do plutil -insert "${pair%%=*}" -string "${pair#*=}" "$plist"; done
# Always there, so that Sparkle never installs in silence, past our own look at the update.
for key in SUAllowsAutomaticUpdates SUEnableAutomaticChecks; do plutil -insert $key -bool false "$plist"; done
for key in SURequireSignedFeed SUVerifyUpdateBeforeExtraction; do plutil -insert $key -bool true "$plist"; done
# Never. After 20 days of a wrong feed Sparkle would else take it as it is, and then an archive that only has a Developer ID of our team, not our key.
plutil -insert SUSignedFeedFailureExpirationInterval -integer 0 "$plist"

# What it says goes into a public log, so not whose certificate it is.
seal() {
    local said
    said="$(codesign --force --timestamp=none --options runtime --sign "$sign" "$@" 2>&1)" && return
    [ "$sign" = - ] || said="$(SIGN="$sign" perl -pe 's/\Q$ENV{SIGN}\E|"[^"]*"|Apple [A-Za-z]+: [^"\n]*/(the certificate)/gi' <<<"$said")"
    die "codesign refused ${*: -1}: $said"
}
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
# Only the app itself hears. Without a certificate macOS takes Sparkle for a stranger's, and wouldn't load it. With one, it never gets that right.
rights="<key>com.apple.security.device.audio-input</key><true/>"
[ "$sign" != - ] || rights+="<key>com.apple.security.cs.disable-library-validation</key><true/>"
echo "<plist version=\"1.0\"><dict>$rights</dict></plist>" >"$beside/rights.plist"
seal --identifier "$id" --entitlements "$beside/rights.plist" "$app"
"$root/pack/check.sh" "$app" --id "$id" --version "$version" --build "$build" --team "$team" $release || die "the app isn't right, so it is no build"
rm -rf "$place"
mv "$app" "$place"
echo "$place $version ($build)"

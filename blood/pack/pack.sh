#!/bin/bash
# Packs Clawban.app: the five programs, its icon and its Info.plist, signed from the inside out with the hardened runtime, then looked over by
# check.py. It opens nothing. Usage: pack.sh APP [--built FOLDER]      pack.sh build/pack/Clawban.app
# What it packs is the last commit, from a clean copy of it, so what isn't committed isn't in the app. --built takes the programs of a folder instead.
#
# Environment, all optional:
#   BLOOD         the compiler, ~/.blood/bin/blood without it. Only the version that scripts/check.sh names is taken, so the build Mac needs that one.
#   PACK_ID       its bundle id, which has to begin with dev.clawban.blood. An app with the installed app's id would work in that one's folder and take
#                 its links, so this script doesn't make one.
#   PACK_VERSION  0.1.<commit count> without it
#   PACK_BUILD    the UTC time without it, as 202612212130
#   PACK_SIGN     the identity to sign with, `-` without it: no certificate
set -euo pipefail
die() { echo "pack: $*" >&2; exit 1; }
root="$(cd "$(dirname "$0")/.." && pwd)"
app="${1:-}" built=""
[ "${2:-}" != --built ] || built="$(cd "${3:?--built needs a folder}" && pwd)"
case "$app" in *.app) ;; *) die "usage: pack.sh APP [--built FOLDER], and APP ends in .app" ;; esac
mkdir -p "$(dirname "$app")"
app="$(cd "$(dirname "$app")" && pwd -P)/$(basename "$app")"
[ ! -L "$app" ] || die "$app is a link"
case "$(tr '[:upper:]' '[:lower:]' <<< "$app")" in /applications/*|*/users/*/applications/*) die "not into a folder of installed apps" ;; esac
id="${PACK_ID:-dev.clawban.blood.pack}" sign="${PACK_SIGN:--}"
# Only what this script made goes.
[ ! -e "$app" ] || [[ "$(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist" 2>/dev/null)" == dev.clawban.blood.* ]] || die "$app is there and isn't one of these"
[[ "$id" =~ ^dev\.clawban\.blood\.[a-z0-9.]+$ ]] || die "the id $id isn't one for development"
version="${PACK_VERSION:-0.1.$(git -C "$root" rev-list --count HEAD)}" build="${PACK_BUILD:-$(date -u +%Y%m%d%H%M)}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && "$build" =~ ^[0-9]{12}$ ]] || die "$version ($build) is no version"
# <name in the bundle>:<program>. The Rust app looks for its update's program under this first name in small letters, agents' settings name
# clawban-mcp and clawban-rex-hook, and the engine finds the other two beside itself.
programs=(Clawban:mac clawban-engine:engine.main clawban-mcp-server:mcp.server clawban-mcp:mcp.bridge clawban-rex-hook:rex.hook)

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

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
plist="$app/Contents/Info.plist"
cp "$root/pack/AppIcon.icns" "$app/Contents/Resources/"
# As text: the engine and the bridge read their app's id there (`store.bundle_of`).
plutil -create xml1 "$plist"
for pair in CFBundleDevelopmentRegion=en CFBundleExecutable=Clawban CFBundleIconFile=AppIcon "CFBundleIdentifier=$id" CFBundleInfoDictionaryVersion=6.0 \
    "CFBundleDisplayName=Clawban Blood" CFBundleName=Clawban CFBundlePackageType=APPL "CFBundleShortVersionString=$version" "CFBundleVersion=$build" \
    LSApplicationCategoryType=public.app-category.productivity LSMinimumSystemVersion=15.0 NSPrincipalClass=NSApplication; do
    plutil -insert "${pair%%=*}" -string "${pair#*=}" "$plist"
done
for key in NSHighResolutionCapable NSSupportsAutomaticGraphicsSwitching; do plutil -insert $key -bool true "$plist"; done
plutil -insert CFBundleURLTypes -json "[{\"CFBundleURLName\":\"$id\",\"CFBundleURLSchemes\":[\"clawban-${id##*.}\"]}]" "$plist"

seal() { codesign --force --timestamp=none --options runtime --sign "$sign" "$@" 2>/dev/null || die "codesign refused ${*: -1}"; }
# The app itself is last, for its signature holds those of all the others.
for one in "${programs[@]:1}"; do
    cp "$built/${one%%:*}" "$app/Contents/MacOS/"
    seal --identifier "$id.${one%%:*}" "$app/Contents/MacOS/${one%%:*}"
done
cp "$built/Clawban" "$app/Contents/MacOS/"
seal --identifier "$id" "$app"
/usr/bin/python3 -I "$root/pack/check.py" "$app" --id "$id" --version "$version" --build "$build" || die "the app isn't right, so it is no build"
echo "$app $version ($build)"

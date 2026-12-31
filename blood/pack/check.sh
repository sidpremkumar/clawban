#!/bin/bash -p
# check.sh APP --id ID --team TEAM|none [--version V] [--build B] [--release]: whether a finished Clawban.app is what it has to be. It only reads
# the app. --release: it has a release's name and links, a certificate, and where its updates come from.
# What can't be read counts as wrong. Each program has the hardened runtime, no entitlement but the app's own HEARS (and see LOADS_ANY), and a
# signature like the others'. TEAM is whose certificate it has. With -p, no function of the caller's stands in for a program, and PATH is macOS's own.
set -uo pipefail
export PATH=/usr/bin:/bin:/usr/sbin:/sbin LC_ALL=C
unset CDPATH GREP_OPTIONS
PROGRAMS="clawban clawban-engine clawban-gate clawban-guard clawban-mcp clawban-mcp-server clawban-rex-hook clawban-workshop"
SPARKLE=Contents/Frameworks/Sparkle.framework/Versions/B
THEIRS="$SPARKLE/Autoupdate $SPARKLE/Sparkle $SPARKLE/Updater.app/Contents/MacOS/Updater"
LOADS_ANY=com.apple.security.cs.disable-library-validation HEARS=com.apple.security.device.audio-input
LOWEST=15.0
usage() { echo "usage: check.sh APP --id ID --team TEAM|none [--version V] [--build B] [--release]" >&2; exit 2; }
app="" id="" version="" build="" team="" release=""
while [ $# -gt 0 ]; do
    case "$1" in
        --id | --version | --build | --team) [ -n "${2:-}" ] || usage; printf -v "${1#--}" %s "$2"; shift ;;
        --release) release=1 ;;
        -*) usage ;;
        *) [ -z "$app" ] || usage; app="$1" ;;
    esac
    shift
done
[ -n "$app" ] && [ -n "$id" ] && [ -n "$team" ] || usage
[ -z "$release" ] || [ "$team" != none ] || usage
name="Clawban Blood" links="clawban-${id##*.}"
[ -z "$release" ] || name=Clawban links=clawban
app="$(cd -- "$app" && pwd -P)" && [ -n "$app" ] || exit 1
home="${HOME%/}/"
T="$(mktemp -d "${TMPDIR:-/tmp}/clawban-check.XXXXXX")" && [ -n "$T" ] || exit 1
trap 'rm -rf "$T"' EXIT

# `wrong` and all that calls it run in this shell and never in `$(..)`, or what they found would be lost.
failed=0
wrong() { printf 'WRONG %s\n' "$1"; failed=1; }
same() { [ "$2" = "$3" ] || wrong "$1 is ${2:-missing} instead of $3"; }
# Runs a program, whose words are in $T/out and $T/err then.
run() { "$@" >"$T/out" 2>"$T/err" </dev/null || wrong "$1 $2 failed: $(cat "$T/err")"; }
# What a file of `find -print0` lists, in order and on one line.
listed() { while IFS= read -r -d '' one; do printf '%q\n' "$one"; done <"$1" | sort | paste -sd ' ' -; }

info="$app/Contents/Info.plist"
# $1 of Info.plist, which has to be a $2, or "".
# A line break at the end of a text, which $(..) would drop, stays in sight as "\n".
value() { plutil -extract "$1" raw -expect "$2" -n -o - "$info" 2>/dev/null | perl -0777 -pe 's/\n/\\n/g'; }
look_at_info() {
    local raw after key="<key>CFBundleIdentifier</key>" one has=0
    [ "$(head -c 5 "$info")" = "<?xml" ] && [ "$(tr -d '\0' <"$info" | wc -c)" = "$(wc -c <"$info")" ] || wrong "Info.plist isn't text, so its own programs can't read it"
    # As `id_in` in store/place.blood reads it: there once, with its text right after it.
    raw="$(tr -d '\0' <"$info")" after="${raw#*"$key"}"
    after="${after#"${after%%[![:space:]]*}"}"
    [[ "$raw" == *"$key"* && "$after" != *"$key"* && "$after" == "<string>$id</string>"* ]] || wrong "Info.plist doesn't say $id once in the way its own programs read it"
    xmllint --nonet --noout "$info" 2>/dev/null && plutil -lint -s "$info" >/dev/null 2>&1 || { wrong "Info.plist can't be read"; return; }
    same "the program that starts" "$(value CFBundleExecutable string)" clawban
    same "its name" "$(value CFBundleDisplayName string)" "$name"
    same "how many kinds of links it takes" "$(value CFBundleURLTypes array) $(value CFBundleURLTypes.0.CFBundleURLSchemes array)" "1 1"
    same "the links it takes" "$(value CFBundleURLTypes.0.CFBundleURLSchemes.0 string)" "$links"
    same "the lowest macOS" "$(value LSMinimumSystemVersion string)" $LOWEST
    [ -z "$version" ] || same CFBundleShortVersionString "$(value CFBundleShortVersionString string)" "$version"
    [ -z "$build" ] || same CFBundleVersion "$(value CFBundleVersion string)" "$build"
    for one in SUAllowsAutomaticUpdates SUEnableAutomaticChecks; do same $one "$(value $one bool)" false; done
    for one in SURequireSignedFeed SUVerifyUpdateBeforeExtraction; do same $one "$(value $one bool)" true; done
    # Without this 0, after 20 days Sparkle would take a feed that isn't signed.
    same SUSignedFeedFailureExpirationInterval "$(value SUSignedFeedFailureExpirationInterval integer)" 0
    for one in SUFeedURL ClawbanBetaFeedURL SUPublicEDKey ClawbanUpdateRequirement; do
        if plutil -type $one "$info" >/dev/null 2>&1; then [ -n "$(value $one string)" ] && has=$((has + 1)) || wrong "$one has no text"; fi
    done
    [ -z "$release" ] || [ $has = 4 ] || wrong "a release has to say where its updates come from"
    [ $has = 0 ] || [ $has = 4 ] || wrong "it has only some of SUFeedURL, ClawbanBetaFeedURL, SUPublicEDKey, ClawbanUpdateRequirement"
    for one in NSMicrophoneUsageDescription NSSpeechRecognitionUsageDescription; do [ -n "$(value $one string)" ] || wrong "$one is missing, and macOS ends an app that wants to hear without it"; done
    # Without this, a release would turn away every update that is signed as it is.
    one="$(value ClawbanUpdateRequirement string)"
    [ -z "$one" ] || codesign --verify "-R=$one" "$app" >/dev/null 2>&1 || wrong "it doesn't meet its own ClawbanUpdateRequirement"
    one="$(value CFBundleIconFile string)"
    [ -n "$one" ] && [ -f "$app/Contents/Resources/$one.icns" ] || wrong "the app has no icon"
}

# What codesign says of the program last looked at.
signs() { sed -n "s/^$1=//p" "$T/about" | tail -1; }
# Adds its team to $T/teams, or `none` without a certificate.
look_at_program() {
    local path="$1" name="${1##*/}" whose lowest line own right first=1
    run codesign --display --verbose=4 "$path"
    cp "$T/err" "$T/about" || wrong "what signed $name can't be read"
    if [ "${path%/*}" = "$app/Contents/MacOS" ]; then
        if [ "$name" = clawban ]; then same "the id that $name is signed with" "$(signs Identifier)" "$id"; else same "the id that $name is signed with" "$(signs Identifier)" "$id.$name"; fi
    fi
    run file -b "$path"
    if grep -q executable "$T/out" && ! grep -Eq '^CodeDirectory v=[0-9a-f]+ size=[0-9]+ flags=0x[0-9a-f]+\(([^)]*,)?runtime[,)]' "$T/about"; then wrong "$name has no hardened runtime"; fi
    whose="$(signs TeamIdentifier)"
    case "$(signs Signature)" in *adhoc*) whose=none ;; esac
    printf '%s\0' "${whose:-unknown}" >>"$T/teams" || wrong "the team of $name can't be kept"
    # Written anew by plutil each key has a line of its own, at whatever depth, and the text of a value can't look like one.
    run codesign --display --entitlements - --xml "$path"
    if [ "$(tr -d '[:space:]' <"$T/out" | wc -c)" -gt 0 ]; then
        if plutil -convert xml1 -o "$T/rights" "$T/out" >/dev/null 2>&1 && grep -q '^<dict' "$T/rights"; then
            while IFS= read -r line; do
                [[ "$line" == *"<key>"* ]] || continue
                right="${line#*<key>}" right="${right%%</key>*}"
                # Only the app itself: it hears, and as in engine/caller.blood, without a certificate and not under the installed app's id, it loads Sparkle.
                [[ "$path" == "$app/Contents/MacOS/clawban" && ( "$line" == $'\t'"<key>$HEARS</key>" || ( "$line" == $'\t'"<key>$LOADS_ANY</key>" && "$whose" == none && "$id" == dev.clawban.blood.* ) ) ]] || wrong "$name has the entitlement $right"
            done <"$T/rights"
        else wrong "what $name may do can't be read"; fi
    fi
    [ "$path" != "$app/Contents/MacOS/clawban" ] || [ "$(plutil -extract "${HEARS//./\\.}" raw -expect bool -o - "$T/out" 2>/dev/null)" = true ] || wrong "$name may not hear: macOS gives it silence, and asks nobody"
    run lipo -archs "$path"
    same "what $name runs on" "$(sed 's/ *$//' "$T/out")" arm64
    run otool -l "$path"
    lowest="$(sed -nE 's/^ +minos ([^ ]+)$/\1/p' "$T/out")"
    [[ "$lowest" =~ ^[0-9]+(\.[0-9]+)*$ ]] && [ "$(printf '%s\n' "$lowest" $LOWEST | sort -V | tail -1)" = $LOWEST ] || wrong "$name doesn't run on macOS $LOWEST: $lowest"
    run otool -D "$path"
    own="$(tail -n +2 "$T/out")"
    run otool -L "$path"
    while IFS= read -r line || [ -n "$line" ]; do
        if [ $first = 1 ]; then first=0; continue; fi
        line="${line#"${line%%[![:space:]]*}"}" line="${line%%[[:space:]]*}"
        case "$line" in /usr/lib/* | /System/Library/*) ;; *) [ -n "$line" ] && [ "$line" = "$own" ] || wrong "$name needs $line, which isn't macOS's" ;; esac
    done <"$T/out"
    [ $first = 0 ] || wrong "what $name needs can't be read"
    # Whoever gets the app shouldn't learn who built it, and where. Only 1 says that it isn't there.
    grep -aqF -- "$home" "$path"
    case $? in 0) wrong "$name has the path of a home folder in it" ;; 1) ;; *) wrong "$name can't be read" ;; esac
}

(cd "$app/Contents/MacOS" && find . -mindepth 1 -maxdepth 1 -print0) >"$T/names" || wrong "Contents/MacOS can't be read"
same "what is in Contents/MacOS" "$(listed "$T/names" | sed 's#\./##g')" "$PROGRAMS"
look_at_info
: >"$T/teams" && : >"$T/others" && find "$app" -mindepth 1 -print0 >"$T/all" || wrong "the app can't be read"
while IFS= read -r -d '' path <&3; do
    if [ -L "$path" ]; then
        to="$(realpath "$path" 2>/dev/null)" && [[ "$to" == "$app" || "$to" == "$app"/* ]] || wrong "${path##*/} leads out of the app"
    elif [ -f "$path" ]; then
        magic="$(od -An -tx1 -N4 "$path" 2>/dev/null)" || wrong "${path##*/} can't be read"
        case "${magic//[[:space:]]/}" in
            cffaedfe | cafebabe | cafebabf | cefaedfe)
                look_at_program "$path"
                [ "${path%/*}" = "$app/Contents/MacOS" ] || printf '%s\0' "${path#"$app"/}" >>"$T/others" || wrong "${path##*/} can't be kept" ;;
        esac
    fi
done 3<"$T/all"
same "the programs outside Contents/MacOS" "$(listed "$T/others")" "$THEIRS"
same "who signed its programs" "$(listed "$T/teams" | tr ' ' '\n' | uniq | paste -sd ' ' -)" "$team"
run codesign --verify --deep --strict "$app"
[ $failed != 0 ] || echo "ok: the app is as it has to be"
exit $failed

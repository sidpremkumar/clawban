#!/bin/bash
# Does an app with the hardened runtime, and without the entitlement for it, load a Sparkle that the same certificate signed?
# Usage: trial.sh [CERTIFICATE]. With the SHA-1 of one, its last line has to be the ANSWER. NO ANSWER, with exit 10, is no pass: this Mac loads one of no
# team as well. Without a certificate all is signed ad hoc and nothing of it is started: that only shows that the bundles and the look at them are right.
# Its folder is made in TRIAL_IN, /tmp without it, and goes at the end. It stops at the first thing that isn't as expected.
set -euo pipefail
SRC="$(cd "$(dirname "$0")" && pwd)"; export PATH="$PATH:$HOME/.blood/bin" MACOSX_DEPLOYMENT_TARGET=15.0
KEY="${1:--}" ID=com.example.signtrial; [ $# = 0 ] || [[ $# = 1 && "$KEY" =~ ^[0-9A-F]{40}$ ]] || { echo "STOP: a certificate's SHA-1, or nothing"; exit 1; }
T="$(mktemp -d "${TRIAL_IN:-/tmp}/trial.XXXXXX")" && T="$(cd "$T" && pwd -P)" && [ -n "$T" ] || exit 1
trap 'rm -rf "$T"' EXIT
# At most this many seconds: a codesign that waits for an answer to a question of macOS's is ended, and with it the question.
within() { perl -e 'alarm shift; exec @ARGV or die' "$@"; }
sign() { within 30 codesign --force --timestamp=none --options runtime --sign "$KEY" "$@" || { echo "STOP: codesign ended with $? at ${*: -1}"; exit 1; }; }
entitlements() { "$SRC/entitlements.sh" "$1"; }

# 1. Sparkle and the program.
sparkle="$("$SRC/../../pack/sparkle.sh")"
ditto "$SRC" "$T/src"
(cd "$T/src" && nice blood --db "$T/db" build -o "$T/signtrial")

# 2. Two bundles: in A Sparkle is signed again from the inside out, in B it stays as it is downloaded, which is ad hoc and of no team. B has to
# fail, or A shows nothing.
for app in A B; do
    C="$T/$app/Signtrial.app/Contents"; mkdir -p "$C/MacOS" "$C/Frameworks"
    cp "$T/signtrial" "$C/MacOS/signtrial"; ditto "$sparkle/Sparkle.framework" "$C/Frameworks/Sparkle.framework"
    plutil -create xml1 "$C/Info.plist"
    for pair in CFBundleExecutable=signtrial "CFBundleIdentifier=$ID" CFBundleName=Signtrial CFBundlePackageType=APPL CFBundleShortVersionString=1 CFBundleVersion=1 LSMinimumSystemVersion=15.0; do
        plutil -insert "${pair%%=*}" -string "${pair#*=}" "$C/Info.plist"
    done
    plutil -insert LSUIElement -bool YES "$C/Info.plist"
done
F="$T/A/Signtrial.app/Contents/Frameworks/Sparkle.framework"
sign "$F/Versions/B/XPCServices/Installer.xpc"
sign --preserve-metadata=entitlements "$F/Versions/B/XPCServices/Downloader.xpc"
sign "$F/Versions/B/Autoupdate"
sign "$F/Versions/B/Updater.app"
sign "$F"
sign "$T/A/Signtrial.app"
sign "$T/B/Signtrial.app"
codesign --verify --deep --strict "$T/A/Signtrial.app"

# With TRIAL_PAIR, an empty folder: the two are kept in there as pair.zip, with its sum, and neither is started here. Only Sparkle is wrong with B:
# it is of no team, and its Autoupdate says which app it was signed for.
if [ -n "${TRIAL_PAIR:-}" ]; then
    [ "$KEY" != - ] && [ -d "$TRIAL_PAIR" ] && [ -z "$(ls -A "$TRIAL_PAIR")" ] || { echo "STOP: a pair needs a certificate and an empty folder"; exit 1; }
    entitlements "$T/A/Signtrial.app"
    if entitlements "$T/B/Signtrial.app" >"$T/found"; then echo "STOP: nothing is wrong with B"; exit 1; fi
    cat "$T/found"
    [ "$(grep '^WRONG' "$T/found" | sort)" = "$(printf 'WRONG %s\n' "2 teams, or none" "Autoupdate arm64: com.apple.application-identifier" "Autoupdate x86_64: com.apple.application-identifier")" ] || { echo "STOP: something else is wrong with B"; exit 1; }
    mkdir "$T/pair" && mv "$T/A" "$T/B" "$T/pair/"
    ditto -c -k --norsrc --noextattr --noqtn --noacl "$T/pair" "$TRIAL_PAIR/pair.zip"
    (cd "$TRIAL_PAIR" && shasum -a 256 pair.zip | tee SHA256SUMS)
    echo "PAIR: both are kept, and neither was started"; exit 0
fi

# 3. What it is about. Run by its path, not with `open`.
if [ "$KEY" != - ]; then
    A=0; within 20 "$T/A/Signtrial.app/Contents/MacOS/signtrial" || A=$?; echo "A, same team: exit $A"
    [ "$A" = 0 ] || { echo "STOP: it does not load"; exit 1; }
    B=0; within 20 "$T/B/Signtrial.app/Contents/MacOS/signtrial" || B=$?; echo "B, a Sparkle of no team: exit $B (1 is that it doesn't load)"
    entitlements "$T/A/Signtrial.app"
else
    # Ad hoc has no team, so exactly that has to be what is wrong with A.
    entitlements "$T/A/Signtrial.app" >"$T/found" && { echo "FAIL: no team, and the check said ok"; exit 1; }
    cat "$T/found"
    [ "$(grep '^WRONG' "$T/found")" = "WRONG 1 teams, or none" ] || { echo "FAIL: something else is wrong"; exit 1; }
fi

# 4. That the check itself finds a bad one: on a copy, signed ad hoc, which is never started.
ditto "$T/A/Signtrial.app" "$T/C.app"
for key in get-task-allow cs.disable-library-validation cs.allow-dyld-environment-variables; do
    echo "<plist version=\"1.0\"><dict><key>com.apple.security.$key</key><true/></dict></plist>" >"$T/bad.plist"
    codesign --force --options runtime --timestamp=none --entitlements "$T/bad.plist" --sign - "$T/C.app"
    if entitlements "$T/C.app" >"$T/found"; then echo "FAIL: $key not found"; exit 1; fi
    grep -q "$key (NEVER)" "$T/found" || { echo "FAIL: $key isn't named"; exit 1; }
    echo "the check finds $key"
done
codesign --force --timestamp=none --sign - "$T/C.app"
if entitlements "$T/C.app" >"$T/found"; then echo "FAIL: no hardened runtime, and the check said ok"; exit 1; fi
grep -q "signtrial .*no hardened runtime" "$T/found" || { echo "FAIL: the missing hardened runtime isn't named"; exit 1; }
echo "the check finds a program without the hardened runtime"
[ "$KEY" != - ] || { echo "READY: nothing was started, no certificate was used"; exit 0; }
[ "$B" != 0 ] || { echo "NO ANSWER: this Mac doesn't tell the two apart"; exit 10; }
[ "$B" = 1 ] || { echo "STOP: B ended with $B before it said whether it loads"; exit 1; }
echo "ANSWER: it loads without the entitlement"

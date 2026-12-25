#!/bin/bash
# What scripts/testflight.sh does, in which order, and what is left when one step fails: in a made-up repo, with stand-ins that only note what
# they were given. Nothing is built, signed or sent, and no key is read. Usage: upload_tests.sh
set -uo pipefail
cd "$(dirname "$0")/../../.." || exit 1
failed=0
T="$(mktemp -d /tmp/clawban-upload.XXXXXX)" && [ -n "$T" ] || exit 1
trap 'rm -rf "$T"' EXIT
R="$T/repo"; export CALLS="$T/calls" CLAWBAN_ASC_ENV="$T/env"
mkdir -p "$R/scripts" "$R/rust/scripts" "$R/blood/ios/app" "$T/bin"
cp scripts/testflight.sh "$R/scripts/"
printf 'DONZO_ASC_KEY_ID=made-up\nDONZO_ASC_ISSUER_ID=made-up\nDONZO_ASC_KEY_PATH=/nowhere\n' >"$T/env"
stand_in() { printf '#!/bin/bash\necho "%s $*" >>"$CALLS"\n%s\ncase " ${FAIL:-} " in *" %s "*) exit 1 ;; esac\n' "$2" "${3:-}" "$2" >"$1"; chmod +x "$1"; }
stand_in "$R/rust/scripts/xtask.sh" xtask 'case "$*" in *next-version*) echo 1.0.9 ;; esac'
stand_in "$R/blood/ios/app/build.sh" build
stand_in "$T/bin/codesign" codesign
stand_in "$T/bin/xcodebuild" xcodebuild
git init -q --bare "$T/origin"
git() { command git -C "$R" -c user.name=Mara -c user.email=mara@example.invalid -c commit.gpgsign=false "$@"; }
git init -q -b main && git remote add origin "$T/origin" && git commit -q --allow-empty -m One && git commit -q --allow-empty -m Two || exit 1
is() { if [ "$2" = "$3" ]; then echo "ok    $1"; else printf 'FAIL  %s:\n%s\ninstead of\n%s\n' "$1" "$2" "$3"; failed=1; fi; }
# run NAME=VALUE..: the names of what was called, whether it went well, and the tags that origin has.
run() {
    : >"$CALLS"; rm -rf "$T/origin/refs/tags/"* "$R/build"
    env PATH="$T/bin:$PATH" "$@" "$R/scripts/testflight.sh" >"$T/said" 2>&1 && went=well || went=failed
    echo "$(cut -d' ' -f1 "$CALLS" | paste -sd ' ' -), $went, tags: $(command git -C "$T/origin" tag | paste -sd ' ' -)"
}
is "an upload" "$(run NO_WAIT=1)" "xtask xtask build codesign xcodebuild, well, tags: ios-build-2"
is "  the app gets its version, the count of commits, its id and its signature" "$(grep '^build' "$CALLS")" \
    "build archive 1.0.9 2 PRODUCT_BUNDLE_IDENTIFIER=com.sidpremkumar.clawban.ios CODE_SIGNING_ALLOWED=YES CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=Apple Distribution DEVELOPMENT_TEAM=TD6ZPWX7QD PROVISIONING_PROFILE_SPECIFIER=Clawban iOS App Store"
is "  what is sent is what was looked over" "$(grep -o 'archivePath [^ ]*' "$CALLS")" "archivePath blood/build/ios/ClawbanPhone.xcarchive"
is "  with the same profile" "$(plutil -extract provisioningProfiles json -o - "$R/build/ios/ExportOptions.plist")" '{"com.sidpremkumar.clawban.ios":"Clawban iOS App Store"}'
is "without NO_WAIT it waits for Apple" "$(run A=1)" "xtask xtask build codesign xcodebuild xtask, well, tags: ios-build-2"
is "ARCHIVE_ONLY sends nothing" "$(run ARCHIVE_ONLY=1)" "xtask xtask build codesign, well, tags: "
is "no profile: nothing is built" "$(run FAIL=xtask)" "xtask, failed, tags: "
is "an app that isn't right isn't sent" "$(run FAIL=build)" "xtask xtask build, failed, tags: "
is "nor one without a good signature" "$(run FAIL=codesign)" "xtask xtask build codesign, failed, tags: "
is "an upload that fails leaves no tag, so the next push tries again" "$(run FAIL=xcodebuild)" "xtask xtask build codesign xcodebuild, failed, tags: "
is "the real id stands nowhere in blood/ios" "$(command git grep --untracked -lF 'com.sidpremkumar.clawban.ios' -- blood/ios)" ""
exit $failed

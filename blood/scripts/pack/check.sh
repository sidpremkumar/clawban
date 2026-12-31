#!/bin/bash
# Packs eight programs that do nothing, breaks the app in one way after the other, and sees that pack/check.sh names each. It starts none of them.
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
T="$(mktemp -d /tmp/clawban-pack.XXXXXX)" && [ -n "$T" ] || exit 1
trap 'rm -rf "$T"' EXIT
failed=0 id=dev.clawban.blood.pack
ok() { echo "ok    $1"; }
no() { echo "FAIL  $1"; failed=1; }
mkdir "$T/programs"
echo 'int main(void) { return 0; }' >"$T/one.c"
for name in clawban clawban-engine clawban-gate clawban-guard clawban-mcp-server clawban-mcp clawban-rex-hook clawban-workshop; do clang -arch arm64 -mmacosx-version-min=15.0 "$T/one.c" -o "$T/programs/$name" || exit 1; done
export PACK_VERSION=0.1.7 PACK_BUILD=202612230000
if pack/pack.sh "$T/good.app" --built "$T/programs" >"$T/said" 2>&1; then ok "an app is packed: $(tail -1 "$T/said" | sed "s#$T/##")"; else no "the app isn't packed: $(cat "$T/said")"; exit 1; fi

# finds WORDS COMMAND..: after that command, in the folder of a copy, the check fails with these words. `seal` signs the copy again. Four at a
# time, each in a folder $W of its own; `found` says how those went that are still to be told.
n=0 told=0
finds() {
    n=$((n + 1)); W="$T/$n"; mkdir "$W" || exit 1
    look "$@" >"$W/said" &
    [ $((n % 4)) != 0 ] || found
}
found() {
    wait
    while [ $told -lt $n ]; do
        told=$((told + 1))
        if [ -s "$T/$told/said" ]; then cat "$T/$told/said"; else no "case $told said nothing"; fi
        grep -qs ^ok "$T/$told/said" || failed=1
        rm -rf "${T:?}/$told"
    done
}
look() {
    local words="$1"; shift
    ditto "$T/good.app" "$W/bad.app"
    (cd "$W/bad.app/Contents" && "$@") >/dev/null 2>&1 || { no "$words: the app can't be broken so"; return; }
    if pack/check.sh "$W/bad.app" --id "$id" --version 0.1.7 --build 202612230000 --team none >"$W/found"; then no "nobody saw: $words"
    elif grep -q "WRONG .*$words" "$W/found"; then ok "found: $words"; else no "$words isn't among: $(cat "$W/found")"; fi
}
seal() { codesign --force --options runtime --identifier "$id" --sign - "$@" .. ; }
gives() { echo "<plist version=\"1.0\"><dict><key>com.apple.security.$1</key><true/></dict></plist>" >"$W/right"; seal --entitlements "$W/right"; }
for right in get-task-allow cs.allow-dyld-environment-variables; do finds "clawban has the entitlement com.apple.security.$right" gives "$right"; done
says() { plutil -replace "$@" Info.plist && seal; }
loads() { echo "<plist version=\"1.0\"><dict><key>com.apple.security.$2</key><true/></dict></plist>" >"$W/right"; codesign --force --options runtime --identifier "$id.$1" --entitlements "$W/right" --sign - "MacOS/$1" && seal; }
finds "clawban-engine has the entitlement com.apple.security.get-task-allow" loads clawban-engine get-task-allow
for right in cs.disable-library-validation device.audio-input; do for name in clawban-engine clawban-gate clawban-guard clawban-mcp clawban-mcp-server clawban-rex-hook clawban-workshop; do finds "$name has the entitlement com.apple.security.$right" loads "$name" "$right"; done; done
finds "clawban may not hear" seal
for one in NSMicrophoneUsageDescription NSSpeechRecognitionUsageDescription; do finds "$one is missing" says $one -string ""; done
finds "SUAllowsAutomaticUpdates is true" says SUAllowsAutomaticUpdates -bool true
unsigned_feed() { plutil -remove SURequireSignedFeed Info.plist && seal; }
finds "SURequireSignedFeed is missing" unsigned_feed
some_day() { plutil -remove SUSignedFeedFailureExpirationInterval Info.plist && seal; }
finds "SUSignedFeedFailureExpirationInterval is missing" some_day
half() { plutil -insert SUFeedURL -string https://example.com/feed Info.plist && seal; }
finds "it has only some of SUFeedURL" half
fed() { for pair in SUFeedURL=https://example.com/a ClawbanBetaFeedURL=https://example.com/b SUPublicEDKey=made-up "ClawbanUpdateRequirement=$1"; do plutil -insert "${pair%%=*}" -string "${pair#*=}" Info.plist || return 1; done; seal; }
for other in "identifier com.example.other" "no requirement"; do finds "it doesn't meet its own ClawbanUpdateRequirement" fed "$other"; done
stranger() { cp MacOS/clawban-mcp Frameworks/Sparkle.framework/Versions/B/Helper && codesign --force --options runtime --sign - Frameworks/Sparkle.framework && seal; }
finds "the programs outside Contents/MacOS" stranger
soft() { codesign --force --identifier "$id.clawban-mcp" --sign - MacOS/clawban-mcp && seal; }
finds "clawban-mcp has no hardened runtime" soft
other_name() { codesign --force --options runtime --identifier "$id.other" --sign - MacOS/clawban-mcp && seal; }
finds "the id that clawban-mcp is signed with" other_name
gone() { rm MacOS/clawban-rex-hook && seal; }
finds "what is in Contents/MacOS" gone
more() { cp MacOS/clawban-mcp MacOS/more && seal; }
finds "what is in Contents/MacOS" more
binary() { plutil -convert binary1 Info.plist && seal; }
finds "Info.plist isn't text" binary
twice() { perl -0pi -e 's#<key>CFBundleIdentifier</key>#<!-- <key>CFBundleIdentifier</key> -->$&#' Info.plist && seal; }
finds "once in the way its own programs read it" twice
older() { plutil -replace CFBundleVersion -string 202612220000 Info.plist && seal; }
finds "CFBundleVersion is" older
finds "codesign --verify failed" sh -c 'echo " " >>Resources/AppIcon.icns'
no_icon() { rm Resources/AppIcon.icns && seal; }
finds "the app has no icon" no_icon
out() { ln -s /etc/hosts Resources/hosts && seal; }
finds "hosts leads out of the app" out
newer() { clang -arch arm64 -mmacosx-version-min=26.0 "$T/one.c" -o MacOS/clawban-mcp && codesign --force --options runtime --identifier "$id.clawban-mcp" --sign - MacOS/clawban-mcp && seal; }
finds "clawban-mcp doesn't run on macOS" newer
library() { echo 'int seven(void) { return 7; }' >"$W/two.c"; clang -arch arm64 -dynamiclib "$W/two.c" -install_name @rpath/two.dylib -o "$W/two.dylib" && echo 'int seven(void); int main(void) { return seven(); }' >"$W/three.c" && clang -arch arm64 -mmacosx-version-min=15.0 "$W/three.c" "$W/two.dylib" -o MacOS/clawban-mcp && codesign --force --options runtime --identifier "$id.clawban-mcp" --sign - MacOS/clawban-mcp && seal; }
finds "clawban-mcp needs @rpath/two.dylib" library
where() { echo "const char *at = \"$HOME/made-up\"; int main(void) { return !at; }" >"$W/four.c"; clang -arch arm64 -mmacosx-version-min=15.0 "$W/four.c" -o MacOS/clawban-mcp && codesign --force --options runtime --identifier "$id.clawban-mcp" --sign - MacOS/clawban-mcp && seal; }
finds "has the path of a home folder" where
finds "the program that starts is clawban-mcp" says CFBundleExecutable -string clawban-mcp
finds "the lowest macOS is 26.0" says LSMinimumSystemVersion -string 26.0
finds "SUEnableAutomaticChecks is true" says SUEnableAutomaticChecks -bool true
finds "SUVerifyUpdateBeforeExtraction is false" says SUVerifyUpdateBeforeExtraction -bool false
finds "CFBundleShortVersionString is 0.1.8" says CFBundleShortVersionString -string 0.1.8
finds 'CFBundleShortVersionString is 0.1.7\\n instead' says CFBundleShortVersionString -string $'0.1.7\n'
finds 'CFBundleVersion is 202612230000\\n instead' says CFBundleVersion -string $'202612230000\n'
finds 'the lowest macOS is 15.0\\n instead' says LSMinimumSystemVersion -string $'15.0\n'
finds "SUFeedURL has no text" says SUFeedURL -string ""
finds "Info.plist can't be read" sed -i '' '/^<.dict>/d' Info.plist
# What macOS reads, though it isn't strict XML: words after the end, an attribute without quotes, two dashes in a comment.
loose() { sed -i '' "$1" Info.plist && plutil -lint -s Info.plist && seal; }
for one in 's#^</plist>#&more#' 's#^<dict>#<dict a=b>#' 's#^<dict>#<!-- a -- b -->&#'; do finds "Info.plist can't be read" loose "$one"; done
finds "clawban-mcp can't be read" chmod 000 MacOS/clawban-mcp
finds "its name is Clawban instead of Clawban Blood" says CFBundleDisplayName -string Clawban
finds "the links it takes is clawban instead of clawban-pack" says CFBundleURLTypes.0.CFBundleURLSchemes.0 -string clawban
finds "how many kinds of links it takes is 1 2" plutil -insert CFBundleURLTypes.0.CFBundleURLSchemes.1 -string clawban Info.plist
intel() { clang -arch x86_64 -mmacosx-version-min=15.0 "$T/one.c" -o MacOS/clawban-mcp && codesign --force --options runtime --identifier "$id.clawban-mcp" --sign - MacOS/clawban-mcp && seal; }
finds "what clawban-mcp runs on is x86_64" intel
bare() { codesign --remove-signature MacOS/clawban-mcp; }
finds "who signed its programs is none unknown" bare
found

# Only an app for development is let off: the same app under another id isn't.
if pack/check.sh "$T/good.app" --id com.example.app --team none >"$T/found"; then no "another id was let off"
elif grep -q "WRONG clawban has the entitlement com.apple.security.cs.disable-library-validation" "$T/found"; then ok "found: that entitlement under another id"; else no "$(cat "$T/found")"; fi
if pack/check.sh "$T/good.app" --id "$id" --team ABCDE12345 >"$T/found"; then no "an app without a certificate passed for one of a team"
elif grep -q "WRONG who signed its programs is none instead of ABCDE12345" "$T/found"; then ok "found: an app without a certificate where a team is wanted"; else no "$(cat "$T/found")"; fi

# A compiler that has everything built already, for what isn't done with --built.
made="$(sed -n 's/^WANTED="\(.*\)"$/\1/p' scripts/check.sh)"
cat >"$T/blood" <<END
#!/bin/bash
case "\$1" in
    --version) echo "$made" ;;
    --db) out="\${!#}"; cp "$T/programs/\$(basename "\$out")" "\$out" ;;
esac
END
chmod +x "$T/blood"
feeds=(PACK_FEED=https://example.com/a PACK_BETA_FEED=https://example.com/b PACK_KEY=made-up PACK_REQUIREMENT="identifier $id")
if env BLOOD="$T/blood" "${feeds[@]}" pack/pack.sh "$T/fed.app" >"$T/said" 2>&1; then ok "an app that looks for updates is packed"; else no "$(cat "$T/said")"; fi

# refuses WORDS COMMAND..: the script makes nothing, and says why.
refuses() { local words="$1"; shift; if env "$@" >"$T/said" 2>&1; then no "it didn't refuse: $words"; elif grep -q -- "$words" "$T/said"; then ok "refused: $words"; else no "$words isn't in: $(cat "$T/said")"; fi; }
refuses "isn't one for development" PACK_ID=com.sidpremkumar.clawban pack/pack.sh "$T/real.app" --built "$T/programs"
refuses "isn't one for development" PACK_ID=dev.clawban.blood pack/pack.sh "$T/real.app" --built "$T/programs"
refuses "not into a folder of installed apps" pack/pack.sh /Applications/Never.app --built "$T/programs"
refuses "PACK_BETA_FEED" PACK_FEED=https://example.com/a pack/pack.sh "$T/other.app" --built "$T/programs"
ln -s /Applications "$T/apps"
refuses "not into a folder of installed apps" pack/pack.sh "$T/apps/Never.app" --built "$T/programs"
refuses "found no blood" BLOOD=/usr/bin/false pack/pack.sh "$T/other.app"
printf '#!/bin/sh\necho "blood 0.0.1 (made up)"\n' >"$T/old"; chmod +x "$T/old"
refuses "found blood 0.0.1" BLOOD="$T/old" pack/pack.sh "$T/other.app"
refuses "not into a folder of installed apps" pack/pack.sh /System/Volumes/Data/Applications/Never.app --built "$T/programs"
refuses "not into a folder of installed apps" pack/pack.sh "$T/a/Applications/b/Never.app" --built "$T/programs"
ln -s nowhere "$T/dead"
refuses "would go can't be read" pack/pack.sh "$T/dead/new/Never.app" --built "$T/programs"
refuses "goes up from a folder that isn't there" pack/pack.sh "$T/new/../../Applications/Never.app" --built "$T/programs"
mkdir "$T/APPLICATIONS" && ln -s "$T/APPLICATIONS" "$T/hidden"
refuses "not into a folder of installed apps" pack/pack.sh "$T/hidden/new/Never.app" --built "$T/programs"
[ ! -e "$T/a" ] && [ -z "$(ls -A "$T/APPLICATIONS")" ] && ok "and no folder was made for it" || no "a refused place was written to"
refuses "codesign refused .*no identity found" BLOOD="$T/blood" PACK_SIGN="Nobody's made-up certificate" PACK_TEAM=ABCDE12345 pack/pack.sh "$T/other.app"
refuses "which team is the certificate of" BLOOD="$T/blood" PACK_SIGN="Nobody's made-up certificate" pack/pack.sh "$T/other.app"
refuses "none is no team" BLOOD="$T/blood" PACK_SIGN="Nobody's made-up certificate" PACK_TEAM=none pack/pack.sh "$T/other.app"
refuses "built is for tests" PACK_SIGN="Nobody's made-up certificate" PACK_TEAM=ABCDE12345 pack/pack.sh "$T/other.app" --built "$T/programs"
refuses "built is for tests" "${feeds[@]}" pack/pack.sh "$T/other.app" --built "$T/programs"
# A release: each of these says no before anything is made.
release=(PACK_SIGN=0123456789ABCDEF0123456789ABCDEF01234567 PACK_TEAM=ABCDE12345 "${feeds[@]:0:3}")
refuses "release stands alone" "${release[@]}" pack/pack.sh "$T/release.app" --release --built "$T/programs"
refuses "is there already" "${release[@]}" pack/pack.sh "$T/good.app" --release
refuses "its own id" "${release[@]}" PACK_ID=dev.clawban.blood.other pack/pack.sh "$T/release.app" --release
refuses "its own rule for updates" "${release[@]}" "${feeds[3]}" pack/pack.sh "$T/release.app" --release
refuses "needs a certificate, by its SHA-1" "${release[@]}" PACK_SIGN=- pack/pack.sh "$T/release.app" --release
refuses "needs a certificate, by its SHA-1" "${release[@]}" PACK_SIGN="Nobody's made-up certificate" pack/pack.sh "$T/release.app" --release
refuses "needs the team" "${release[@]}" PACK_TEAM=none pack/pack.sh "$T/release.app" --release
for one in PACK_FEED PACK_BETA_FEED PACK_KEY; do refuses "where its updates come from" "${release[@]}" $one= pack/pack.sh "$T/release.app" --release; done
[ ! -e "$T/release.app" ] && ok "and no release was made" || no "a release was made"
if pack/check.sh "$T/good.app" --id "$id" --team none --release >"$T/found" 2>&1; then no "a release of nobody's passed"; elif grep -q usage "$T/found"; then ok "found: a release has to be of a team"; else no "$(cat "$T/found")"; fi
pack/check.sh "$T/good.app" --id "$id" --team ABCDE12345 --release >"$T/found"
for one in "its name is Clawban Blood instead of Clawban" "the links it takes is clawban-pack instead of clawban" "a release has to say where its updates come from"; do
    if grep -q "WRONG $one" "$T/found"; then ok "found: $one"; else no "$one isn't among: $(cat "$T/found")"; fi
done
# Without PACK_VERSION it counts the commits, and a shallow clone hasn't all of them. The whole one gets past that, to the programs it doesn't have.
mkdir -p "$T/whole/blood/pack" && cp pack/pack.sh "$T/whole/blood/pack/" && git init -q "$T/whole" && git -C "$T/whole" add -A || exit 1
for one in 1 2; do git -C "$T/whole" -c user.name=Mara -c user.email=mara@example.invalid -c commit.gpgsign=false commit -q --allow-empty -m "$one" || exit 1; done
git clone -q --depth 1 "file://$T/whole" "$T/shallow" || exit 1
refuses "this is a shallow clone" -u PACK_VERSION "$T/shallow/blood/pack/pack.sh" "$T/other.app" --built "$T/programs"
refuses "pack/sparkle.sh: No such file" -u PACK_VERSION "$T/whole/blood/pack/pack.sh" "$T/other.app" --built "$T/programs"
refuses "pack/sparkle.sh: No such file" "$T/shallow/blood/pack/pack.sh" "$T/other.app" --built "$T/programs"
# A wrong app never gets to the place of a good one, and nothing is left of it.
cp -R "$T/programs" "$T/newer" && clang -arch arm64 -mmacosx-version-min=26.0 "$T/one.c" -o "$T/newer/clawban-mcp"
was="$(codesign -dvvv "$T/good.app" 2>&1 | grep ^CDHash=)"
refuses "clawban-mcp doesn't run on macOS" PACK_BUILD=202612230001 pack/pack.sh "$T/good.app" --built "$T/newer"
refuses "the app isn't right" pack/pack.sh "$T/other.app" --built "$T/newer"
[ "$was" = "$(codesign -dvvv "$T/good.app" 2>&1 | grep ^CDHash=)" ] && [ ! -e "$T/other.app" ] && [ -z "$(find "$T" -maxdepth 1 -name '.pack.*')" ] && ok "the good app is still there, and nothing beside it" || no "a wrong app was left, or a good one is gone"
mkdir -p "$T/theirs.app/Contents"
refuses "isn't one of these" pack/pack.sh "$T/theirs.app" --built "$T/programs"
[ -d "$T/theirs.app/Contents" ] && [ ! -e "$T/real.app" ] && ok "and nothing of it was touched" || no "something was made or taken away"
exit $failed

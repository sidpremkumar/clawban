#!/bin/bash
# Packs five programs that do nothing, breaks the app in one way after the other, and sees that pack/check.py names each. It starts none of them.
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
T="$(mktemp -d /tmp/clawban-pack.XXXXXX)" && [ -n "$T" ] || exit 1
trap 'rm -rf "$T"' EXIT
failed=0 id=dev.clawban.blood.pack
ok() { echo "ok    $1"; }
no() { echo "FAIL  $1"; failed=1; }
mkdir "$T/programs"
echo 'int main(void) { return 0; }' >"$T/one.c"
for name in Clawban clawban-engine clawban-mcp-server clawban-mcp clawban-rex-hook; do clang -arch arm64 -mmacosx-version-min=15.0 "$T/one.c" -o "$T/programs/$name" || exit 1; done
export PACK_VERSION=0.1.7 PACK_BUILD=202612230000
if pack/pack.sh "$T/good.app" --built "$T/programs" >"$T/said" 2>&1; then ok "an app is packed: $(tail -1 "$T/said" | sed "s#$T/##")"; else no "the app isn't packed: $(cat "$T/said")"; exit 1; fi

# finds WORDS COMMAND..: after that command, in the folder of a copy, the check fails with these words. `seal` signs the copy again.
finds() {
    local words="$1"; shift
    rm -rf "$T/bad.app"; ditto "$T/good.app" "$T/bad.app"
    (cd "$T/bad.app/Contents" && "$@") >/dev/null 2>&1 || { no "$words: the app can't be broken so"; return; }
    if pack/check.py "$T/bad.app" --id "$id" --version 0.1.7 --build 202612230000 --team none >"$T/found"; then no "nobody saw: $words"
    elif grep -q "WRONG .*$words" "$T/found"; then ok "found: $words"; else no "$words isn't among: $(cat "$T/found")"; fi
}
seal() { codesign --force --options runtime --identifier "$id" --sign - "$@" .. ; }
gives() { echo "<plist version=\"1.0\"><dict><key>com.apple.security.$1</key><true/></dict></plist>" >"$T/right"; seal --entitlements "$T/right"; }
engine_gives() { echo '<plist version="1.0"><dict><key>com.apple.security.get-task-allow</key><true/></dict></plist>' >"$T/right"; codesign --force --options runtime --identifier "$id.clawban-engine" --entitlements "$T/right" --sign - MacOS/clawban-engine && seal; }
for right in get-task-allow cs.allow-dyld-environment-variables; do finds "Clawban has the entitlement com.apple.security.$right" gives "$right"; done
finds "clawban-engine has the entitlement com.apple.security.get-task-allow" engine_gives
loads() { echo '<plist version="1.0"><dict><key>com.apple.security.cs.disable-library-validation</key><true/></dict></plist>' >"$T/right"; codesign --force --options runtime --identifier "$id.$1" --entitlements "$T/right" --sign - "MacOS/$1" && seal; }
for name in clawban-engine clawban-mcp-server; do finds "$name has the entitlement com.apple.security.cs.disable-library-validation" loads "$name"; done
silent() { plutil -replace SUAllowsAutomaticUpdates -bool true Info.plist && seal; }
finds "SUAllowsAutomaticUpdates is True" silent
unsigned_feed() { plutil -remove SURequireSignedFeed Info.plist && seal; }
finds "SURequireSignedFeed is None" unsigned_feed
some_day() { plutil -remove SUSignedFeedFailureExpirationInterval Info.plist && seal; }
finds "SUSignedFeedFailureExpirationInterval is None" some_day
half() { plutil -insert SUFeedURL -string https://example.com/feed Info.plist && seal; }
finds "it has only some of SUFeedURL" half
fed() { for pair in SUFeedURL=https://example.com/a ClawbanBetaFeedURL=https://example.com/b SUPublicEDKey=made-up "ClawbanUpdateRequirement=$1"; do plutil -insert "${pair%%=*}" -string "${pair#*=}" Info.plist || return 1; done; seal; }
for other in "identifier com.example.other" "no requirement"; do finds "whether it meets its own ClawbanUpdateRequirement" fed "$other"; done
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
library() { echo 'int seven(void) { return 7; }' >"$T/two.c"; clang -arch arm64 -dynamiclib "$T/two.c" -install_name @rpath/two.dylib -o "$T/two.dylib" && echo 'int seven(void); int main(void) { return seven(); }' >"$T/three.c" && clang -arch arm64 -mmacosx-version-min=15.0 "$T/three.c" "$T/two.dylib" -o MacOS/clawban-mcp && codesign --force --options runtime --identifier "$id.clawban-mcp" --sign - MacOS/clawban-mcp && seal; }
finds "clawban-mcp needs @rpath/two.dylib" library
where() { echo "const char *at = \"$HOME/made-up\"; int main(void) { return !at; }" >"$T/four.c"; clang -arch arm64 -mmacosx-version-min=15.0 "$T/four.c" -o MacOS/clawban-mcp && codesign --force --options runtime --identifier "$id.clawban-mcp" --sign - MacOS/clawban-mcp && seal; }
finds "has the path of a home folder" where

# Only an app for development is let off: the same app under another id isn't.
if pack/check.py "$T/good.app" --id com.example.app --team none >"$T/found"; then no "another id was let off"
elif grep -q "WRONG Clawban has the entitlement com.apple.security.cs.disable-library-validation" "$T/found"; then ok "found: that entitlement under another id"; else no "$(cat "$T/found")"; fi
if pack/check.py "$T/good.app" --id "$id" --team ABCDE12345 >"$T/found"; then no "an app without a certificate passed for one of a team"
elif grep -q "WRONG who signed its programs is \['none'\] instead of \['ABCDE12345'\]" "$T/found"; then ok "found: an app without a certificate where a team is wanted"; else no "$(cat "$T/found")"; fi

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
mkdir "$T/APPLICATIONS" && ln -s "$T/APPLICATIONS" "$T/hidden"
refuses "not into a folder of installed apps" pack/pack.sh "$T/hidden/new/Never.app" --built "$T/programs"
[ ! -e "$T/a" ] && [ -z "$(ls -A "$T/APPLICATIONS")" ] && ok "and no folder was made for it" || no "a refused place was written to"
refuses "codesign refused .*no identity found" BLOOD="$T/blood" PACK_SIGN="Nobody's made-up certificate" PACK_TEAM=ABCDE12345 pack/pack.sh "$T/other.app"
refuses "which team is the certificate of" BLOOD="$T/blood" PACK_SIGN="Nobody's made-up certificate" pack/pack.sh "$T/other.app"
refuses "none is no team" BLOOD="$T/blood" PACK_SIGN="Nobody's made-up certificate" PACK_TEAM=none pack/pack.sh "$T/other.app"
refuses "built is for tests" PACK_SIGN="Nobody's made-up certificate" PACK_TEAM=ABCDE12345 pack/pack.sh "$T/other.app" --built "$T/programs"
refuses "built is for tests" "${feeds[@]}" pack/pack.sh "$T/other.app" --built "$T/programs"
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

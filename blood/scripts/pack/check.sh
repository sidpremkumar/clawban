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
    if pack/check.py "$T/bad.app" --id "$id" --version 0.1.7 --build 202612230000 >"$T/found"; then no "nobody saw: $words"
    elif grep -q "WRONG .*$words" "$T/found"; then ok "found: $words"; else no "$words isn't among: $(cat "$T/found")"; fi
}
seal() { codesign --force --options runtime --identifier "$id" --sign - "$@" .. ; }
gives() { echo "<plist version=\"1.0\"><dict><key>com.apple.security.$1</key><true/></dict></plist>" >"$T/right"; seal --entitlements "$T/right"; }
engine_gives() { echo '<plist version="1.0"><dict><key>com.apple.security.get-task-allow</key><true/></dict></plist>' >"$T/right"; codesign --force --options runtime --identifier "$id.clawban-engine" --entitlements "$T/right" --sign - MacOS/clawban-engine && seal; }
for right in get-task-allow cs.disable-library-validation cs.allow-dyld-environment-variables; do finds "Clawban has the entitlement com.apple.security.$right" gives "$right"; done
finds "clawban-engine has the entitlement" engine_gives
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

# refuses WORDS COMMAND..: the script makes nothing, and says why.
refuses() { local words="$1"; shift; if env "$@" >"$T/said" 2>&1; then no "it didn't refuse: $words"; elif grep -q -- "$words" "$T/said"; then ok "refused: $words"; else no "$words isn't in: $(cat "$T/said")"; fi; }
refuses "isn't one for development" PACK_ID=com.sidpremkumar.clawban pack/pack.sh "$T/real.app" --built "$T/programs"
refuses "isn't one for development" PACK_ID=dev.clawban.blood pack/pack.sh "$T/real.app" --built "$T/programs"
refuses "not into a folder of installed apps" pack/pack.sh /Applications/Never.app --built "$T/programs"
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
refuses "codesign refused .*no identity found" PACK_SIGN="Nobody's made-up certificate" pack/pack.sh "$T/other.app" --built "$T/programs"
mkdir -p "$T/theirs.app/Contents"
refuses "isn't one of these" pack/pack.sh "$T/theirs.app" --built "$T/programs"
[ -d "$T/theirs.app/Contents" ] && [ ! -e "$T/real.app" ] && ok "and nothing of it was touched" || no "something was made or taken away"
exit $failed

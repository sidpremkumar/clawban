#!/bin/bash
# Prove on this Mac that a Blood app can be bundled, signed and updated, with keys made for this run and deleted after it.
#
#   scripts/lab.sh             everything
#   scripts/lab.sh --no-rust   everything but the handover from the Rust app, which needs a debug build of rust/
#
# It works in build/lab, serves its feeds from 127.0.0.1, installs only into build/lab/Applications, and stops at any
# bundle that hasn't exactly the lab's id and link scheme (guard.sh).
#
# LAB_PAUSE=1        leave 0.1.1001 open until somebody updates it by hand
# LAB_SHOTS=<folder> save before.png and after.png there
# LAB_KEEP=1         leave build/lab, with its throwaway keys, to look at after a failure
# CARGO_TARGET_DIR   where the Rust app is built; rust/target without it
set -euo pipefail
cd "$(dirname "$0")/.."
HERE=$PWD REPO=$(git rev-parse --show-toplevel)
RUST=$REPO/rust
LAB=$HERE/build/lab
APP=$LAB/Applications/Clawban.app
WWW=$LAB/www LOG=$LAB/status.log DATA=$LAB/data
RUST_VERSION=0.1.1000 OLD=0.1.1001 NEW=0.1.1002 BAD=0.1.1003
WITH_RUST=1
case "${1:-}" in
  "") ;;
  --no-rust) WITH_RUST= ;;
  *) echo "usage: scripts/lab.sh [--no-rust]" >&2; exit 2 ;;
esac
export PATH="$HOME/.blood/bin:$PATH"
LSREGISTER=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
unset APPLE_SIGN_IDENTITY CLAWBAN_SHIPPED CLAWBAN_HOME CLAWBAN_RUNE_RELEASE

say() { printf '%s  %s\n' "$(date +%H:%M:%S)" "$*"; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }

. scripts/guard.sh
. "$RUST/scripts/lab-signing.sh"
. "$RUST/scripts/lab-data.sh"

[ "$(blood --version | awk '{print $2}')" = 0.0.19 ] || die "this needs Blood 0.0.19"
[ "$(df -g "$HERE" | awk 'NR == 2 {print $4}')" -ge 10 ] || die "less than 10 GB of disk is free"

CACHES=$HOME/Library/Caches/$LAB_ID
SERVER=
# The installed app, and one that an updater started from its cache.
pids() { pgrep -f "^($APP|$CACHES/.*)/Contents/MacOS/clawban" || true; }
gone() { # wait until no app runs
  local n=0
  while [ -n "$(pids)" ]; do
    n=$((n + 1))
    [ $n -lt 100 ] || return 1
    sleep 0.1
  done
}
stop_app() {
  local pid
  for pid in $(pids); do kill "$pid" 2>/dev/null || true; done
  gone || { for pid in $(pids); do kill -9 "$pid" 2>/dev/null || true; done; gone; }
}
forget() { # what macOS and Sparkle keep about the lab's app
  pkill -f "^$CACHES/" 2>/dev/null || true
  defaults delete "$LAB_ID" >/dev/null 2>&1 || true
  rm -rf "$CACHES" "$HOME/Library/HTTPStorages/$LAB_ID" "$HOME/Library/WebKit/$LAB_ID" \
    "$HOME/Library/Preferences/$LAB_ID.plist" "$HOME/Library/Saved Application State/$LAB_ID.savedState"
}
cleanup() {
  local status=$? app left
  set +e
  stop_app
  [ -z "$SERVER" ] || { kill "$SERVER"; wait "$SERVER"; } 2>/dev/null
  forget
  registered | while IFS= read -r app; do "$LSREGISTER" -u "$app" >/dev/null 2>&1; done
  left=$(registered; find "$HOME/Library" -maxdepth 3 -name "*$LAB_ID*" 2>/dev/null)
  if [ -n "${LAB_KEEP:-}" ]; then rm -rf "$APP"; else rm -rf "$HERE/build"; fi
  [ -z "$left" ] || { echo "error: left behind: $left" >&2; status=1; }
  if [ $status = 0 ]; then say "Cleaned up. Lab passed."; else say "Cleaned up. LAB FAILED."; fi
  exit $status
}
registered() { # the lab's apps that macOS knows of
  "$LSREGISTER" -dump | sed -n 's/^path: *\(.*\) (0x[0-9a-f]*)$/\1/p' | grep -F -e "$HERE/build/" -e "$CACHES/" -e "$RUST/target/bundle/"
}

# What must be the same afterwards: the user's keychains, and the Clawban that opens clawban:// links.
theirs() {
  local app
  security list-keychains -d user
  echo "lab certificates in the login keychain: $(security find-certificate -a -c "Clawban lab" login.keychain-db 2>/dev/null | grep -c '^keychain' || true)"
  app=$("$LAB/lab-tool" handler clawban)
  echo "clawban:// opens $app"
  [ "$app" = none ] || codesign -dvvv "$app" 2>&1 | grep '^CDHash='
}

rm -rf "$HERE/build"
trap cleanup EXIT
trap 'exit 130' INT TERM
mkdir -p "$LAB/Applications" "$LAB/bin" "$WWW"
forget
swiftc -O -o "$LAB/lab-tool" scripts/lab-tool.swift
theirs >"$LAB/before.txt"

say "The guard"
guard_test "$LAB/guard" || die "the guard is broken"

# --- Throwaway keys -------------------------------------------------------------------------------------------------
lab_signing_setup "$LAB/signing" OURS OTHER
SPARKLE=$("$RUST/scripts/sparkle.sh")
(umask 077 && for key in sparkle wrong; do head -c 32 /dev/urandom | base64 >"$LAB/$key.key"; done)
SPARKLE_KEY=$(swift "$RUST/scripts/ed25519.swift" public "$LAB/sparkle.key")

/usr/bin/python3 -I scripts/serve.py "$WWW" >"$LAB/port" 2>"$LAB/server.log" &
SERVER=$!
for _ in $(seq 50); do [ -s "$LAB/port" ] || sleep 0.1; done
SITE=http://127.0.0.1:$(cat "$LAB/port")

# --- Building, signing, zipping -------------------------------------------------------------------------------------
say "Building with $(blood --version)"
export MACOSX_DEPLOYMENT_TARGET=15.0
for program in .:clawban helpers/mcp:clawban-mcp helpers/hook:clawban-rex-hook; do
  (cd "${program%%:*}" && blood build -o "$LAB/bin/${program#*:}") >"$LAB/build.log" 2>&1 || { tail -40 "$LAB/build.log" >&2; die "build failed"; }
  xcrun vtool -show-build "$LAB/bin/${program#*:}" | grep -q 'minos 15.0' || die "${program#*:} isn't built for macOS 15"
done

bundle() { # <app> <version> <build>
  local plist=$1/Contents/Info.plist key value
  mkdir -p "$1/Contents/MacOS" "$1/Contents/Resources" "$1/Contents/Frameworks"
  cp "$LAB"/bin/* "$1/Contents/MacOS/"
  cp "$RUST/apps/mac/assets/AppIcon.icns" "$1/Contents/Resources/AppIcon.icns"
  ditto "$SPARKLE/Sparkle.framework" "$1/Contents/Frameworks/Sparkle.framework"
  plutil -create xml1 "$plist"
  while read -r key value; do plutil -insert "$key" -string "$value" "$plist"; done <<KEYS
CFBundleExecutable clawban
CFBundleIconFile AppIcon
CFBundleIdentifier $LAB_ID
CFBundleName Clawban
CFBundleDisplayName Clawban Lab
CFBundlePackageType APPL
CFBundleInfoDictionaryVersion 6.0
CFBundleShortVersionString $2
CFBundleVersion $3
LSMinimumSystemVersion 15.0
SUPublicEDKey $SPARKLE_KEY
SUFeedURL $SITE/appcast.xml
ClawbanUpdateRequirement identifier "$LAB_ID" and certificate leaf = H"$(lab_sha1 OURS)"
KEYS
  plutil -insert CFBundleURLTypes -json "[{\"CFBundleURLName\": \"$LAB_ID\", \"CFBundleURLSchemes\": [\"$LAB_SCHEME\"]}]" "$plist"
  plutil -insert NSHighResolutionCapable -bool YES "$plist"
  plutil -insert NSAppTransportSecurity -json '{"NSAllowsLocalNetworking": true}' "$plist"
  # The certificate is checked before an update is installed, and Sparkle's silent installs would go round that.
  plutil -insert SUEnableAutomaticChecks -bool NO "$plist"
  plutil -insert SUAllowsAutomaticUpdates -bool NO "$plist"
  # Not in the environment of `open`: Sparkle opens the app it installed without it.
  lab_data_use "$DATA" "$1"
  plutil -insert LSEnvironment.CLAWBAN_LAB_LOG -string "$LOG" "$plist"
}

seal() { # <certificate> <path> [codesign arguments]
  local certificate=$1 path=$2
  shift 2
  in_lab_home codesign --force --keychain "$LAB_KEYCHAIN" --timestamp=none --sign "$(lab_sha1 "$certificate")" "$@" "$path" 2>>"$LAB/codesign.log"
}
sign() { # <app> <certificate> [codesign arguments]: from the inside out
  local app=$1 certificate=$2 framework=$1/Contents/Frameworks/Sparkle.framework part
  shift 2
  guard "$app" || return 1
  if [ -d "$framework" ]; then
    for part in XPCServices/Installer.xpc XPCServices/Downloader.xpc Autoupdate Updater.app; do seal "$certificate" "$framework/Versions/B/$part" "$@"; done
    seal "$certificate" "$framework" "$@"
  fi
  for part in "$app"/Contents/MacOS/*; do
    [ "${part##*/}" = clawban ] || seal "$certificate" "$part" --identifier "$LAB_ID.${part##*/}" "$@"
  done
  seal "$certificate" "$app" "$@"
  codesign --verify --deep --strict "$app"
}
build() { # <name> <version> <build> <certificate> [Info.plist key and value]...: a signed app, and its zip on the server
  local app=$LAB/stage/$1/Clawban.app name=$1 certificate=$4
  bundle "$app" "$2" "$3"
  shift 4
  while [ $# -gt 0 ]; do
    if [ "$2" = "" ]; then plutil -remove "$1" "$app/Contents/Info.plist"; else plutil -replace "$1" -string "$2" "$app/Contents/Info.plist"; fi
    shift 2
  done
  # shellcheck disable=SC2086
  sign "$app" "$certificate" ${OPTIONS:-}
  ditto -c -k --keepParent "$app" "$WWW/$name.zip"
}

say "Bundling and signing"
! sign "$LAB/guard/bundle-2" OURS 2>/dev/null || die "signed a bundle with the real id"
[ ! -e "$LAB/guard/bundle-2/Contents/_CodeSignature" ] || die "signed a bundle with the real id"
build older $RUST_VERSION 202601010000 OURS
build old $OLD 202601010001 OURS
build new $NEW 202601010002 OURS
build other-certificate $BAD 202601010003 OTHER
build good $BAD 202601010003 OURS
build unchecked $OLD 202601010001 OURS ClawbanUpdateRequirement ""
build plain $OLD 202601010001 OURS ClawbanLabPlain YES
build signed-feed $OLD 202601010001 OURS SUFeedURL "$SITE/signed.xml"
plutil -insert SURequireSignedFeed -bool YES "$LAB/stage/signed-feed/Clawban.app/Contents/Info.plist"
plutil -insert SUVerifyUpdateBeforeExtraction -bool YES "$LAB/stage/signed-feed/Clawban.app/Contents/Info.plist"
sign "$LAB/stage/signed-feed/Clawban.app" OURS
cat >"$LAB/hardened.plist" <<'XML'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict><key>com.apple.security.cs.disable-library-validation</key><true/></dict></plist>
XML
OPTIONS="--options runtime" build hardened $OLD 202601010001 OURS
OPTIONS="--options runtime --entitlements $LAB/hardened.plist" build entitled $OLD 202601010001 OURS
OPTIONS="--options runtime --entitlements $LAB/hardened.plist" build entitled-new $NEW 202601010002 OURS

offer() { # <version> <build> <archive> [key] [folder on the server] [feed]: what the feed offers from now on
  local signature
  signature=$("$SPARKLE/bin/sign_update" --ed-key-file "$LAB/${4:-sparkle}.key" "$WWW/$3.zip")
  case "$signature" in *edSignature*length*) ;; *) die "sign_update said: $signature" ;; esac
  # An app built only for Apple Silicon must say so here: Sparkle doesn't look for itself.
  cat >"$LAB/feed.xml" <<XML
<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
  <channel>
    <title>Clawban Lab</title>
    <item>
      <title>Clawban $1</title>
      <sparkle:version>$2</sparkle:version>
      <sparkle:shortVersionString>$1</sparkle:shortVersionString>
      <sparkle:minimumSystemVersion>15.0</sparkle:minimumSystemVersion>
      <sparkle:hardwareRequirements>arm64</sparkle:hardwareRequirements>
      <description><![CDATA[<p>Lab build $1</p>]]></description>
      <enclosure url="$SITE/${5:-}$3.zip" type="application/octet-stream" $signature />
    </item>
  </channel>
</rss>
XML
  mv "$LAB/feed.xml" "$WWW/${6:-appcast.xml}"
}

# --- Running it -----------------------------------------------------------------------------------------------------
install() { # <name>: start again from this build
  stop_app
  rm -rf "$APP"
  forget
  cp -cR "$LAB/stage/$1/Clawban.app" "$APP"
}
launch() { # [arguments]
  : >"$LOG"
  guard "$APP" || die "not opening it"
  open -n -g "$APP" --args "$@"
}
expect() { # <pattern> [seconds]: wait until the app says so
  local n=0
  until grep -Eq "$1" "$LOG"; do
    n=$((n + 1))
    [ $n -lt $((${2:-60} * 10)) ] || { cat "$LOG" >&2; die "the app never said: $1"; }
    sleep 0.1
  done
  say "  app: $(grep -E "$1" "$LOG" | head -1)"
}
quit_app() { # as the Dock does
  local pid
  for pid in $(pids); do "$LAB/lab-tool" quit "$pid"; done
  gone || die "the app didn't quit"
}
shot() { [ -z "${LAB_SHOTS:-}" ] || "$LAB/lab-tool" shot "$(pids | head -1)" "$LAB_SHOTS/$1.png"; }
installed() { plutil -extract CFBundleShortVersionString raw "$APP/Contents/Info.plist" 2>/dev/null; }
fingerprint() { (cd "$1" && { find . -type f -print0 | sort -z | xargs -0 shasum; find . -type l -exec readlink {} + | sort; } | shasum); }
check_app() { # <version> <build it must be, file by file>
  [ "$(installed)" = "$1" ] || die "installed version is $(installed), not $1"
  codesign --verify --deep --strict "$APP" || die "the installed app's signature is broken"
  [ "$(fingerprint "$APP")" = "$(fingerprint "$LAB/stage/$2/Clawban.app")" ] || die "the installed app isn't the build '$2'"
}
check_data() { # the boards are all there, and the file is the same to the byte: lab_data_check takes other spacing for no change
  lab_data_check "$DATA" || die "the boards did not survive"
  [ "$(shasum <"$DATA/workspace.json")" = "$SEEDED" ] || die "the data file changed"
}

lab_data_seed "$DATA"
SEEDED=$(shasum <"$DATA/workspace.json")

say "1. $OLD updates to $NEW"
install old
offer $NEW 202601010002 new
if [ -n "${LAB_PAUSE:-}" ]; then
  launch
  expect "^$OLD blood Ready"
  sleep 1
  shot before
  say "  Paused. Choose Check for Updates in the app, then Install Update, then Install and Relaunch."
  expect "^$NEW blood window open" 1800
else
  launch
  expect "^$OLD blood Ready"
  sleep 1
  shot before
  quit_app
  launch --lab-update
  expect "^$OLD blood Update found: $NEW"
  expect "^$OLD blood Update ready to install"
  expect "^$NEW blood window open"
fi
expect "^$NEW blood Ready"
sleep 1
shot after
check_app $NEW new
check_data
say "  installed: $NEW, the same files as the build, validly signed; the data file is unchanged"

say "2. Links and helpers"
running=$(pids)
open -g "$LAB_SCHEME://card/42"
expect "^$NEW blood Link opened: card/42"
[ "$(pids)" = "$running" ] || die "the link started another copy"
quit_app
sleep 2 # Until macOS has noticed: before that it sends the link to the app that quit.
: >"$LOG"
[ "$("$LAB/lab-tool" handler "$LAB_SCHEME")" = "$APP" ] || die "another app has the lab's links"
open -g "$LAB_SCHEME://card/43"
expect "^$NEW blood Link opened: card/43"
say "  one reached the running app, one started it"
for helper in clawban-mcp clawban-rex-hook; do say "  $helper says: $(echo '{}' | "$APP/Contents/MacOS/$helper" | head -1)"; done

refuses() { # <what> <what the app says> [build]: the feed now offers something bad
  say "- $1"
  install "${3:-old}"
  launch --lab-update
  expect "^$OLD blood $2"
  sleep 1
  [ -n "$(pids)" ] || die "the app is gone"
  check_app $OLD "${3:-old}"
  # Again once it has quit, which is when Sparkle installs what it was told to install later.
  quit_app
  sleep 3
  check_app $OLD "${3:-old}"
  check_data
}
say "3. Refused updates. After each: the same files, a valid signature, also once the app has quit"
offer $BAD 202601010003 good
cp "$WWW/good.zip" "$LAB/good.zip"
/usr/bin/python3 -I - "$WWW/good.zip" <<'PY'
import sys
with open(sys.argv[1], "r+b") as f:
    f.seek(1_000_000)
    byte = f.read(1)[0]
    f.seek(1_000_000)
    f.write(bytes([byte ^ 1]))
PY
refuses "one byte of the zip changed" "Update refused"
mv "$LAB/good.zip" "$WWW/good.zip"
offer $BAD 202601010003 good wrong
refuses "signed with another Sparkle key" "Update refused"
offer $RUST_VERSION 202601010000 older
refuses "an older version" "Up to date"
offer $BAD 202601010003 older
refuses "an older version that the feed calls $BAD" "Update refused"
offer $BAD 202601010003 other-certificate
refuses "an app signed by another certificate, with the right Sparkle key" "Update refused: .*another certificate"
offer $BAD 202601010003 good sparkle "" signed.xml
refuses "a feed without a signature, where the app asks for one" "Update refused" signed-feed
"$SPARKLE/bin/sign_update" --ed-key-file "$LAB/wrong.key" "$WWW/signed.xml" >/dev/null
refuses "a feed signed with another key, where the app asks for one" "Update refused" signed-feed

say "4. The same updates with nothing wrong, so the refusals were about what was wrong"
offer $BAD 202601010003 good
install old
launch --lab-update
expect "^$BAD blood Ready"
check_app $BAD good
say "- and with a signed feed"
offer $BAD 202601010003 good sparkle "" signed.xml
"$SPARKLE/bin/sign_update" --ed-key-file "$LAB/sparkle.key" "$WWW/signed.xml" >/dev/null
install signed-feed
launch --lab-update
expect "^$BAD blood Ready"
check_app $BAD good
say "- Sparkle alone, without our check, takes the app signed by another certificate"
offer $BAD 202601010003 other-certificate
install unchecked
launch --lab-update
expect "^$BAD blood Ready"
check_app $BAD other-certificate

say "5. Stopping in the middle"
offer $NEW 202601010002 new sparkle slow/
for how in quit kill; do
  install old
  launch --lab-download
  expect "^$OLD blood Update found: $NEW"
  sleep 1.5
  ! grep -q "Update downloaded" "$LOG" || die "the download was over too soon to test this"
  if [ $how = quit ]; then quit_app; else kill -9 $(pids); gone; fi
  sleep 3
  check_app $OLD old
  launch
  expect "^$OLD blood Ready"
  check_data
  say "- $how during the download: still $OLD, and it opens"
done
offer $NEW 202601010002 new
install old
launch --lab-download
expect "^$OLD blood Update ready to install"
quit_app
for _ in $(seq 100); do [ "$(installed)" = $NEW ] || sleep 0.1; done
sleep 1
if [ "$(installed)" = $NEW ]; then check_app $NEW new; else check_app $OLD old; fi
[ -z "$(pids)" ] || die "it was opened again, though the user quit it"
launch
expect "blood Ready"
check_data
say "- quit when it was ready to install: $(installed) is installed whole, and it opens"

say "6. Hardened runtime"
install hardened
launch
expect "blood window open"
expect "blood (Ready|Update refused)"
hardened=$(grep -Ec "blood Ready" "$LOG" || true)
say "- without entitlements the Blood window opens; Sparkle $([ "$hardened" = 1 ] && echo loads || echo "does not load")"
offer $NEW 202601010002 entitled-new
install entitled
launch --lab-update
expect "^$NEW blood Ready"
check_app $NEW entitled-new
say "- with disable-library-validation it updates itself"

say "7. Sizes, start time, libraries"
install new
for _ in 1 2 3 4 5; do launch; expect "window open after"; sleep 0.5; stop_app; done
say "  Clawban.app: $(du -sk "$APP" | cut -f1) KB, of which Sparkle $(du -sk "$APP/Contents/Frameworks" | cut -f1) KB; zip: $(($(stat -f %z "$WWW/new.zip") / 1024)) KB"
for program in "$APP"/Contents/MacOS/*; do say "  ${program##*/}: $(($(stat -f %z "$program") / 1024)) KB, $(lipo -archs "$program")"; done
otool -L "$APP/Contents/MacOS/clawban" | sed '1d; s/ (.*//; s/^[[:space:]]*/            /'

if [ -n "$WITH_RUST" ]; then . scripts/handover.sh; else say "8. Skipped: the handover from the Rust app"; fi

stop_app
theirs >"$LAB/after.txt"
diff "$LAB/before.txt" "$LAB/after.txt" >&2 || die "the user's keychains or their Clawban changed"
say "The login keychain, clawban:// and the installed Clawban are as they were"

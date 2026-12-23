#!/bin/bash
# Prove Rune's updater end to end on this Mac, without a release: about a minute once Clawban is built.
#
#   scripts/update-lab.sh
#
# Builds the lab app (debug: Rune refuses a feed on http://127.0.0.1 in a release build), installs it in a throwaway
# Applications folder under target/update-lab, and serves it feeds from 127.0.0.1:
#   1. beta: version N finds N+1, installs it, relaunches as N+1
#   2. N+1 leaves beta while the full release is older: it stays, also after a relaunch, until the release passes it.
#      From then on it is an ordinary stable copy, so when that release is withdrawn it goes back with it
#   3. a tampered archive, a manifest signed by another key, an app signed by another team, and a sequence number
#      lower than one already seen are each refused, with the installed app left as it was
#   4. the handover: a Swift app with the last shipped UpdateController.swift and Sparkle updates into the Rune app, which
#      keeps its track and then updates itself
# After each of them the made-up boards in the lab's own data folder are still there and open in the running app.
# The lab's Swift app has no boards: how the real one's are taken over is tested in clawban-store (`takeover`).
#
# With APPLE_SIGN_IDENTITY set to an identity's name, every build is signed with it and checked by the policy that ships: an
# Apple Development certificate of our team. Which certificate that is: signing-identity.py, as in a release.
# Without it the builds are self-signed. macOS won't start a self-signed app that names a team, so then 1, 2 and 4 accept any
# valid signature, and the team check in 3 stops at "Update ready" for the right team.
#
# One throwaway key signs the manifests and Sparkle's feed, as in a release. It has the form of Sparkle's own key file.
#
# Every key and certificate but that Apple one is made here for this run and deleted at the end. Nothing goes into the
# login keychain.
# It refuses to run for any bundle id but a lab one, so it can't reach the installed Clawban or its preferences.
#
# LAB_SHOT=<command>  called as `<command> <name> <pid>` whenever there is something worth a screenshot
# LAB_KEEP=1          leave target/update-lab in place, with its throwaway keys, to look at after a failure
set -euo pipefail
cd "$(dirname "$0")/.."
LAB=$PWD/target/update-lab
APP=$LAB/Applications/Clawban.app
WWW=$LAB/www
LOG=$LAB/status.log
DATA=$LAB/data
SWIFT=0.1.900 OLD=0.1.1001 NEW=0.1.1002 BAD=0.1.1003
TEAM=LABTEAMAAA OTHER_TEAM=LABTEAMBBB
APPLE=${APPLE_SIGN_IDENTITY:-}
unset APPLE_SIGN_IDENTITY
if [ -n "$APPLE" ]; then
  APPLE=$(scripts/signing-identity.py find "$APPLE" "$(sed -n 's/^ *DEVELOPMENT_TEAM: *//p' ../project.yml | head -1)")
fi
LSREGISTER=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister

say() { printf '%s  %s\n' "$(date +%H:%M:%S)" "$*"; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }

unset CLAWBAN_SHIPPED CLAWBAN_HOME
read -r ID SCHEME <<<"$(scripts/bundle-mac.sh --identity)"
case "$ID" in
  com.sidpremkumar.clawban) die "the build has the real bundle id $ID; the lab would touch the installed Clawban" ;;
  *.runelab) ;;
  *) die "'$ID' is not a lab bundle id (….runelab)" ;;
esac
[ "$SCHEME" != clawban ] || die "the build has the real URL scheme; the lab would take over clawban:// links"

SERVER=
pids() { pgrep -f "^$APP/Contents/MacOS/clawban" || true; }
stop_app() {
  local pid n=0
  for pid in $(pids); do kill "$pid" 2>/dev/null || true; done
  while [ -n "$(pids)" ]; do
    n=$((n + 1))
    [ $n -lt 50 ] || { for pid in $(pids); do kill -9 "$pid" 2>/dev/null || true; done; }
    sleep 0.1
  done
}
cleanup() {
  local status=$?
  set +e
  stop_app
  [ -z "$SERVER" ] || { kill "$SERVER"; wait "$SERVER"; } 2>/dev/null
  # The installed app, and every copy the updater unpacked in its cache: macOS registers those too.
  "$LSREGISTER" -dump | sed -n 's/^path: *\(.*\) (0x[0-9a-f]*)$/\1/p' |
    grep -F -e "$LAB/" -e "$HOME/Library/Caches/$ID/" -e "$PWD/target/bundle/" |
    while IFS= read -r app; do "$LSREGISTER" -u "$app" >/dev/null 2>&1; done
  defaults delete "$ID" >/dev/null 2>&1
  rm -rf "$HOME/Library/Caches/$ID" "$HOME/Library/Saved Application State/$ID.savedState" "$HOME/Library/HTTPStorages/$ID"
  if [ -n "${LAB_KEEP:-}" ]; then rm -rf "$APP"; else rm -rf "$LAB"; fi
  if [ $status = 0 ]; then say "Cleaned up. Lab passed."; else say "Cleaned up. LAB FAILED."; fi
  exit $status
}
trap cleanup EXIT
trap 'exit 130' INT TERM

rm -rf "$LAB"
mkdir -p "$LAB/Applications" "$WWW"
defaults delete "$ID" >/dev/null 2>&1 || true
rm -rf "$HOME/Library/Caches/$ID"

# --- Throwaway identities -------------------------------------------------------------------------------------------
. scripts/lab-signing.sh
lab_signing_setup "$LAB/signing" $TEAM $OTHER_TEAM
. scripts/lab-data.sh

SIGNER=$(scripts/bundle-mac.sh --tool rune-update-sign)
(umask 077 && head -c 32 /dev/urandom | base64 >"$LAB/feed.key")
PUBLIC_KEY=$(swift scripts/ed25519.swift manifest-public "$LAB/feed.key")
"$SIGNER" keygen --out "$LAB/wrong.key" >/dev/null
SPARKLE=$(scripts/sparkle.sh)

# --- Builds ---------------------------------------------------------------------------------------------------------
PORT=$(/usr/bin/python3 -I -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
/usr/bin/python3 -I -m http.server --bind 127.0.0.1 --directory "$WWW" "$PORT" >"$LAB/server.log" 2>&1 &
SERVER=$!

if [ -n "$APPLE" ]; then
  cp /usr/bin/true "$LAB/probe"
  codesign --force --sign "$APPLE" "$LAB/probe" 2>/dev/null || die "can't sign with $APPLE"
  TEAM=$(codesign -dvv "$LAB/probe" 2>&1 | sed -n 's/^TeamIdentifier=//p')
  POLICY= SIGNED="the Apple identity of team $TEAM"
else
  POLICY=any SIGNED="a self-signed certificate that names no team"
fi

say "Building the lab app ($ID)"
VERSION=$OLD BUILD=202601010001 \
  CLAWBAN_UPDATE_KEY=$PUBLIC_KEY CLAWBAN_UPDATE_TEAM=$TEAM \
  CLAWBAN_BETA_FEED=http://127.0.0.1:$PORT/beta.json CLAWBAN_STABLE_FEED=http://127.0.0.1:$PORT/stable.json \
  CLAWBAN_UPDATE_REQUIREMENT=$POLICY SPARKLE_PUBLIC_KEY=$PUBLIC_KEY \
  scripts/bundle-mac.sh --debug >"$LAB/build.log" 2>&1 || { tail -40 "$LAB/build.log" >&2; die "build failed"; }

make_build() { # <version> <build number> <signer> <archive> [requirement]: the same binaries, another version and signature
  local app=$LAB/stage/$4/Clawban.app helper
  mkdir -p "$LAB/stage/$4"
  cp -cR target/bundle/Clawban.app "$app"
  plutil -replace CFBundleShortVersionString -string "$1" "$app/Contents/Info.plist"
  plutil -replace CFBundleVersion -string "$2" "$app/Contents/Info.plist"
  [ -z "${5:-}" ] || plutil -replace ClawbanUpdateRequirement -string "$5" "$app/Contents/Info.plist"
  lab_data_use "$DATA" "$app"
  for helper in clawban-mcp clawban-mcp-bridge clawban-rex-hook; do seal "$3" "$app/Contents/MacOS/$helper" --identifier "$ID.$helper"; done
  seal "$3" "$app"
  codesign --verify --deep --strict "$app"
  ditto -c -k --keepParent "$app" "$WWW/$4.zip"
}
seal() { # <signer> <path> [codesign arguments]: `ours`, or a team to sign as with its self-signed certificate
  local signer=$1 path=$2
  shift 2
  if [ "$signer" != ours ]; then
    in_lab_home codesign --force --keychain "$LAB_KEYCHAIN" --team-identifier "$signer" --sign "$(lab_sha1 "$signer")" "$@" "$path" 2>/dev/null
  elif [ -n "$APPLE" ]; then
    codesign --force --sign "$APPLE" "$@" "$path" 2>/dev/null
  else
    in_lab_home codesign --force --keychain "$LAB_KEYCHAIN" --sign "$(lab_sha1 $TEAM)" "$@" "$path" 2>/dev/null
  fi
}
make_swift_app() { # the app the handover starts from, built by the compiler alone
  local app=$LAB/stage/swift/Clawban.app framework part
  framework=$app/Contents/Frameworks/Sparkle.framework
  mkdir -p "$app/Contents/MacOS" "$app/Contents/Frameworks"
  ditto "$SPARKLE/Sparkle.framework" "$framework"
  swiftc -swift-version 5 -target arm64-apple-macosx15.0 -F "$SPARKLE" -framework Sparkle \
    -Xlinker -rpath -Xlinker @executable_path/../Frameworks -o "$app/Contents/MacOS/Clawban" \
    scripts/sparkle-host/main.swift scripts/sparkle-host/UpdateController.swift
  plutil -create xml1 "$app/Contents/Info.plist"
  plutil -insert NSAppTransportSecurity -json '{"NSAllowsArbitraryLoads": true}' "$app/Contents/Info.plist"
  plutil -insert SUEnableAutomaticChecks -bool YES "$app/Contents/Info.plist"
  plutil -insert SUAutomaticallyUpdate -bool YES "$app/Contents/Info.plist"
  while read -r key value; do plutil -insert "$key" -string "$value" "$app/Contents/Info.plist"; done <<KEYS
CFBundleExecutable Clawban
CFBundleIdentifier $ID
CFBundleName Clawban
CFBundlePackageType APPL
CFBundleShortVersionString $SWIFT
CFBundleVersion 202601010000
LSMinimumSystemVersion 15.0
SUPublicEDKey $PUBLIC_KEY
SUFeedURL http://127.0.0.1:$PORT/no-such-appcast.xml
ClawbanBetaFeedURL http://127.0.0.1:$PORT/appcast.xml
ClawbanUpdatesEnabled YES
KEYS
  for part in XPCServices/Installer.xpc XPCServices/Downloader.xpc Autoupdate Updater.app; do
    seal ours "$framework/Versions/B/$part"
  done
  seal ours "$framework"
  seal ours "$app"
  codesign --verify --deep --strict "$app"
}
PACKING=()
make_swift_app & PACKING+=($!)
make_build $OLD 202601010001 ours old & PACKING+=($!)
make_build $NEW 202601010002 ours new & PACKING+=($!)
make_build $BAD 202601010003 ours good & PACKING+=($!)
make_build $BAD 202601010003 $OTHER_TEAM other-team & PACKING+=($!)
if [ -z "$APPLE" ]; then
  make_build $OLD 202601010001 ours strict "identifier \"$ID\" and certificate leaf = H\"$(lab_sha1 $TEAM)\"" & PACKING+=($!)
  make_build $BAD 202601010003 $TEAM same-team & PACKING+=($!)
fi
for job in "${PACKING[@]}"; do wait "$job" || die "packing a build failed"; done
say "Signed $OLD, $NEW and $BAD with $SIGNED"
say "One throwaway key, $PUBLIC_KEY, signs the manifests and the Sparkle feed"

publish() { # <channel> <version> <sequence> <archive> [signing key]
  "$SIGNER" manifest --app clawban --artifact mac --channel "$1" --version "$2" --sequence "$3" \
    --target "darwin-aarch64=$WWW/$4.zip@http://127.0.0.1:$PORT/$4.zip" --key-file "$LAB/${5:-feed.key}" \
    -o "$WWW/$1.json.new" >/dev/null
  mv "$WWW/$1.json.new" "$WWW/$1.json"
}

# --- Running it -----------------------------------------------------------------------------------------------------
launch() { # [lab arguments]
  : >"$LOG"
  open -n -g "$APP" --args --lab-log "$LOG" "$@"
}
expect() { # <pattern>: wait until the app says so
  local n=0
  until grep -Eq "$1" "$LOG"; do
    n=$((n + 1))
    [ $n -lt 300 ] || { cat "$LOG" >&2; die "the app never said: $1"; }
    sleep 0.1
  done
  say "  app: $(grep -E "$1" "$LOG" | head -1)"
}
shot() { [ -z "${LAB_SHOT:-}" ] || "$LAB_SHOT" "$1" "$(pids | head -1)"; }
installed() { plutil -extract CFBundleShortVersionString raw "$APP/Contents/Info.plist"; }
fingerprint() { (cd "$APP" && find . -type f -print0 | sort -z | xargs -0 shasum | shasum); }
check_app() { # <version>
  [ "$(installed)" = "$1" ] || die "installed version is $(installed), not $1"
  codesign --verify --deep --strict "$APP" || die "the installed app's signature is broken"
  [ "$(plutil -extract CFBundleIdentifier raw "$APP/Contents/Info.plist")" = "$ID" ] || die "bundle id changed"
  # Unquoted: the updater's own process can run beside the app.
  lab_data_check "$DATA" $(pids) || die "the lab's boards did not survive"
}

say "1. Beta: $OLD to $NEW"
cp -cR "$LAB/stage/old/Clawban.app" "$APP"
lab_data_seed "$DATA"
publish stable $OLD 1 old
publish beta $NEW 10 new
defaults write "$ID" ClawbanBetaUpdates -bool YES
launch
expect "^$OLD beta Update ready: $NEW"
shot update-ready
check_app $OLD
stop_app
launch --lab-install
expect "^$NEW beta Up to date"
check_app $NEW
shot update-after
stop_app

say "2. Leaving beta: $NEW stays while the full release is $OLD"
launch --lab-track stable --lab-install
expect "^$NEW stable Up to date"
shot left-beta
sleep 1
check_app $NEW
stop_app
[ "$(defaults read "$ID" ClawbanBetaUpdates)" = 0 ] || die "the track was not saved"
say "- opened again"
launch --lab-install
expect "^$NEW stable Up to date"
check_app $NEW
stop_app
say "- the full release passes it: $BAD"
publish stable $BAD 2 good
launch --lab-install
expect "^$BAD stable Up to date"
check_app $BAD
stop_app
say "- $BAD is withdrawn: $OLD again, with a higher sequence"
publish stable $OLD 3 old
launch --lab-install
expect "^$OLD stable Up to date"
check_app $OLD
stop_app

say "3. Refused updates"
defaults write "$ID" ClawbanBetaUpdates -bool YES
refuses() { # <what>: the beta feed now offers something bad
  local before
  before=$(fingerprint)
  say "- $1"
  launch --lab-install
  expect "^$OLD beta Update refused"
  sleep 1
  check_app $OLD
  stop_app
  [ "$(fingerprint)" = "$before" ] || die "the installed app changed"
}
publish beta $BAD 11 good
cp "$WWW/good.zip" "$LAB/good.zip"
# One byte, same size: only the hash can tell.
/usr/bin/python3 -I - "$WWW/good.zip" <<'PY'
import sys
with open(sys.argv[1], "r+b") as f:
    f.seek(1_000_000)
    byte = f.read(1)[0]
    f.seek(1_000_000)
    f.write(bytes([byte ^ 1]))
PY
refuses "tampered archive"
mv "$LAB/good.zip" "$WWW/good.zip"
publish beta $BAD 12 good wrong.key
refuses "manifest signed with another key"
if [ -z "$APPLE" ]; then
  rm -rf "$APP"
  cp -cR "$LAB/stage/strict/Clawban.app" "$APP"
  say "- (now a copy that requires team $TEAM; first, an archive that has it)"
  publish beta $BAD 13 same-team
  launch
  expect "^$OLD beta Update ready: $BAD"
  stop_app
fi
publish beta $BAD 14 other-team
refuses "archive signed by another team"
if [ -z "$APPLE" ]; then
  rm -rf "$APP"
  cp -cR "$LAB/stage/old/Clawban.app" "$APP"
fi
publish beta $BAD 9 good
refuses "sequence 9 after 14"
# The same build with nothing wrong installs, so the refusals above were about what was wrong.
say "- nothing wrong"
publish beta $BAD 15 good
launch --lab-install
expect "^$BAD beta Up to date"
check_app $BAD
stop_app

say "4. Handover: Swift $SWIFT with Sparkle to Rune $OLD"
defaults delete "$ID"
rm -rf "$APP" "$HOME/Library/Caches/$ID"
cp -cR "$LAB/stage/swift/Clawban.app" "$APP"
lab_data_seed "$DATA"
defaults write "$ID" ClawbanBetaUpdates -bool YES
publish beta $OLD 20 old
echo "<ul><li>Lab</li></ul>" >"$LAB/notes.html"
../scripts/rune/appcast.sh $OLD 202601010001 "http://127.0.0.1:$PORT/old.zip" \
  "$("$SPARKLE/bin/sign_update" --ed-key-file "$LAB/feed.key" "$WWW/old.zip")" "$LAB/notes.html" >"$WWW/appcast.xml"
# Swift copies must still take an update that says it needs Apple Silicon, as every release does.
grep -Fq '<sparkle:hardwareRequirements>arm64</sparkle:hardwareRequirements>' "$WWW/appcast.xml" || die "the feed has no arm64 line"
say "  the feed asks for arm64; the Swift app has Sparkle $(plutil -extract CFBundleShortVersionString raw \
  "$APP/Contents/Frameworks/Sparkle.framework/Versions/B/Resources/Info.plist"), on $(uname -m)"
launch
expect "^$SWIFT swift beta started"
expect "^$SWIFT swift Update ready: $OLD"
wait_for_rune() {
  local n=0
  until [ "$(installed 2>/dev/null)" = $OLD ] && [ -n "$(pids)" ]; do
    n=$((n + 1))
    [ $n -lt 600 ] || die "Sparkle never opened the Rune app"
    sleep 0.1
  done
}
wait_for_rune
sleep 1
check_app $OLD
say "  Sparkle installed and opened the Rune app $(installed), which has the lab's boards open"
shot handover
stop_app
say "- which is still on beta, and updates itself to $NEW"
publish beta $NEW 21 new
launch --lab-install
expect "^$NEW beta Up to date"
check_app $NEW
say "  the lab's boards are unchanged and open in $NEW"
shot handover-updated

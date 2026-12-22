#!/bin/bash
# Prove Rune's updater end to end on this Mac, without a release: about a minute once Clawban is built.
#
#   scripts/update-lab.sh
#
# Builds the lab app (debug: Rune refuses a feed on http://127.0.0.1 in a release build), installs it in a throwaway
# Applications folder under target/update-lab, and serves it feeds from 127.0.0.1:
#   1. beta: version N finds N+1, installs it, relaunches as N+1
#   2. N+1 switches to stable and moves back to the older version there
#   3. a tampered archive, a manifest signed by another key, an app signed by another team, and a sequence number
#      lower than one already seen are each refused, with the installed app left as it was
#
# With APPLE_SIGN_IDENTITY set, every build is signed with it and checked by the policy that ships: an Apple Development
# certificate of that team. Without it the builds are self-signed. macOS won't start a self-signed app that names a team,
# so then 1 and 2 accept any valid signature, and the team check in 3 stops at "Update ready" for the right team.
#
# Every other key and certificate is made here for this run and deleted at the end. Nothing goes into the login keychain.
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
OLD=0.1.1001 NEW=0.1.1002 BAD=0.1.1003
TEAM=LABTEAMAAA OTHER_TEAM=LABTEAMBBB
APPLE=${APPLE_SIGN_IDENTITY:-}
unset APPLE_SIGN_IDENTITY
LSREGISTER=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister

say() { printf '%s  %s\n' "$(date +%H:%M:%S)" "$*"; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }

ID=$(sed -n 's/^id = "\(.*\)"$/\1/p' apps/mac/rune.toml)
SCHEME=$(sed -n 's/^schemes = \["\(.*\)"\]$/\1/p' apps/mac/rune.toml)
case "$ID" in
  com.sidpremkumar.clawban) die "apps/mac/rune.toml has the real bundle id $ID; the lab would touch the installed Clawban" ;;
  *.runelab) ;;
  *) die "'$ID' in apps/mac/rune.toml is not a lab bundle id (….runelab)" ;;
esac
[ "$SCHEME" != clawban ] || die "apps/mac/rune.toml has the real URL scheme; the lab would take over clawban:// links"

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
mkdir -p "$LAB/Applications" "$WWW" "$LAB/home/Library/Preferences" "$LAB/home/Library/Keychains"
defaults delete "$ID" >/dev/null 2>&1 || true
rm -rf "$HOME/Library/Caches/$ID"

# --- Throwaway identities -------------------------------------------------------------------------------------------
# codesign finds an identity only through the user's keychain search list. That list lives under $HOME, so these run
# with a HOME of their own and the real list never changes.
KEYCHAIN=$LAB/lab.keychain-db
in_lab_home() { HOME=$LAB/home "$@"; }
make_identity() { # <team>: a self-signed code signing certificate
  local dir=$LAB/$1
  mkdir -p "$dir"
  /usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -days 2 -keyout "$dir/key.pem" -out "$dir/cert.pem" \
    -config <(printf '%s\n' '[req]' 'distinguished_name=dn' 'x509_extensions=ext' 'prompt=no' '[dn]' "CN=Clawban lab $1" \
      "OU=$1" '[ext]' 'basicConstraints=critical,CA:false' 'keyUsage=critical,digitalSignature' \
      'extendedKeyUsage=critical,codeSigning') 2>/dev/null
  /usr/bin/openssl pkcs12 -export -inkey "$dir/key.pem" -in "$dir/cert.pem" -out "$dir/id.p12" -passout pass:lab
  in_lab_home security import "$dir/id.p12" -k "$KEYCHAIN" -P lab -T /usr/bin/codesign >/dev/null
}
sha1_of() { /usr/bin/openssl x509 -in "$LAB/$1/cert.pem" -noout -fingerprint -sha1 | sed 's/.*=//; s/://g'; }
in_lab_home security create-keychain -p lab "$KEYCHAIN"
in_lab_home security set-keychain-settings "$KEYCHAIN"
in_lab_home security unlock-keychain -p lab "$KEYCHAIN"
in_lab_home security list-keychains -d user -s "$KEYCHAIN"
make_identity $TEAM
make_identity $OTHER_TEAM
in_lab_home security set-key-partition-list -S apple-tool:,apple: -s -k lab "$KEYCHAIN" >/dev/null 2>&1

SIGNER=$(scripts/bundle-mac.sh --tool rune-update-sign)
PUBLIC_KEY=$("$SIGNER" keygen --out "$LAB/feed.key" | grep -Eo '[A-Za-z0-9+/]{43}=' | head -1)
"$SIGNER" keygen --out "$LAB/wrong.key" >/dev/null
[ -n "$PUBLIC_KEY" ] || die "rune-update-sign printed no public key"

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
  CLAWBAN_UPDATE_REQUIREMENT=$POLICY \
  scripts/bundle-mac.sh --debug >"$LAB/build.log" 2>&1 || { tail -40 "$LAB/build.log" >&2; die "build failed"; }

make_build() { # <version> <build number> <signer> <archive> [requirement]: the same binaries, another version and signature
  local app=$LAB/stage/$4/Clawban.app helper
  mkdir -p "$LAB/stage/$4"
  cp -cR target/bundle/Clawban.app "$app"
  plutil -replace CFBundleShortVersionString -string "$1" "$app/Contents/Info.plist"
  plutil -replace CFBundleVersion -string "$2" "$app/Contents/Info.plist"
  [ -z "${5:-}" ] || plutil -replace ClawbanUpdateRequirement -string "$5" "$app/Contents/Info.plist"
  for helper in clawban-mcp-bridge clawban-rex-hook; do seal "$3" "$app/Contents/MacOS/$helper" --identifier "$ID.$helper"; done
  seal "$3" "$app"
  codesign --verify --deep --strict "$app"
  ditto -c -k --keepParent "$app" "$WWW/$4.zip"
}
seal() { # <signer> <path> [codesign arguments]: `ours`, or a team to sign as with its self-signed certificate
  local signer=$1 path=$2
  shift 2
  if [ "$signer" != ours ]; then
    in_lab_home codesign --force --keychain "$KEYCHAIN" --team-identifier "$signer" --sign "$(sha1_of "$signer")" "$@" "$path" 2>/dev/null
  elif [ -n "$APPLE" ]; then
    codesign --force --sign "$APPLE" "$@" "$path" 2>/dev/null
  else
    in_lab_home codesign --force --keychain "$KEYCHAIN" --sign "$(sha1_of $TEAM)" "$@" "$path" 2>/dev/null
  fi
}
PACKING=()
make_build $OLD 202601010001 ours old & PACKING+=($!)
make_build $NEW 202601010002 ours new & PACKING+=($!)
make_build $BAD 202601010003 ours good & PACKING+=($!)
make_build $BAD 202601010003 $OTHER_TEAM other-team & PACKING+=($!)
if [ -z "$APPLE" ]; then
  make_build $OLD 202601010001 ours strict "identifier \"$ID\" and certificate leaf = H\"$(sha1_of $TEAM)\"" & PACKING+=($!)
  make_build $BAD 202601010003 $TEAM same-team & PACKING+=($!)
fi
for job in "${PACKING[@]}"; do wait "$job" || die "packing a build failed"; done
say "Signed $OLD, $NEW and $BAD with $SIGNED"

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
}

say "1. Beta: $OLD to $NEW"
cp -cR "$LAB/stage/old/Clawban.app" "$APP"
publish stable $OLD 1 old
publish beta $NEW 10 new
defaults write "$ID" ClawbanBetaUpdates -bool YES
launch
expect "^$OLD beta Update ready: $NEW"
shot update-ready
stop_app
check_app $OLD
launch --lab-install
expect "^$NEW beta Up to date"
check_app $NEW
shot update-after
stop_app

say "2. Switch to stable: $NEW back to $OLD"
launch --lab-track stable --lab-install
expect "^$OLD stable Up to date"
check_app $OLD
[ "$(defaults read "$ID" ClawbanBetaUpdates)" = 0 ] || die "the track was not saved"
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
  stop_app
  check_app $OLD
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
